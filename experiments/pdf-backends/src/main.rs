//! Isolated, process-level PDF raster comparison. Does not open a Reader profile.
#![forbid(unsafe_code)]

use serde_json::{Value, json};
use std::{error::Error, path::PathBuf, time::Instant};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[cfg(any(
    all(feature = "hayro", feature = "pdfium"),
    not(any(feature = "hayro", feature = "pdfium"))
))]
compile_error!("Build exactly one backend: --no-default-features --features hayro OR pdfium");

struct Options {
    input: PathBuf,
    output: PathBuf,
    width: u32,
    repeats: usize,
    #[cfg(feature = "pdfium")]
    dll: PathBuf,
}

fn dimensions(width: u32, source: (f64, f64)) -> Result<(u32, u32)> {
    if !(1..=8192).contains(&width)
        || !source.0.is_finite()
        || !source.1.is_finite()
        || source.0 <= 0.0
        || source.1 <= 0.0
    {
        return Err("Invalid page geometry".into());
    }
    let height = (f64::from(width) * source.1 / source.0).round();
    if !(1.0..=8192.0).contains(&height) || u64::from(width) * height as u64 > 16_777_216 {
        return Err("Raster exceeds Reader's 8192-axis / 16MP budget".into());
    }
    Ok((width, height as u32))
}

fn benchmark_page(
    options: &Options,
    index: usize,
    source: (f64, f64),
    mut render: impl FnMut(u32, u32) -> Result<Vec<u8>>,
) -> Result<Value> {
    let (width, height) = dimensions(options.width, source)?;
    let mut times = Vec::new();
    let mut first = None;
    for _ in 0..=options.repeats {
        let start = Instant::now();
        let rgba = render(width, height)?;
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        if rgba.len() != width as usize * height as usize * 4 {
            return Err("Backend violated the tightly packed RGBA contract".into());
        }
        if first.is_none() {
            first = Some(rgba);
        }
    }
    let pixels = first.ok_or("No render")?;
    let ink = pixels
        .chunks_exact(4)
        .filter(|p| p[0].min(p[1]).min(p[2]) < 220)
        .count();
    let opaque = pixels.chunks_exact(4).all(|p| p[3] == 255);
    let output = options.output.join(format!("page-{index:03}.png"));
    image::save_buffer_with_format(
        &output,
        &pixels,
        width,
        height,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )?;
    let mut warm = times[1..].to_vec();
    warm.sort_by(f64::total_cmp);
    Ok(
        json!({"page": index, "source_points": [source.0,source.1], "width": width,
        "height": height, "cold_ms":times[0], "warm_median_ms":warm[warm.len()/2],
        "all_ms":times, "ink_pixels":ink, "opaque_white_paper":opaque, "png":output}),
    )
}

#[cfg(feature = "hayro")]
fn run(options: &Options) -> Result<Value> {
    use hayro::vello_cpu::{
        Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit,
        color::palette::css::WHITE, peniko::ImageAlphaType,
    };
    use hayro::{
        RenderCache, RenderSettings,
        hayro_interpret::{InterpreterSettings, util::TransformExt},
        hayro_syntax::Pdf,
        kurbo::Affine,
    };
    let start = Instant::now();
    let pdf = Pdf::new(std::fs::read(&options.input)?)
        .map_err(|error| format!("Hayro load failed: {error:?}"))?;
    let open_ms = start.elapsed().as_secs_f64() * 1000.0;
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let settings = RenderSettings::default();
    let mut results = Vec::new();
    for (index, page) in pdf.pages().iter().take(8).enumerate() {
        let (sw, sh) = page.render_dimensions();
        results.push(benchmark_page(
            options,
            index,
            (sw as f64, sh as f64),
            |w, h| {
                let mut context = RenderContext::new(w as u16, h as u16);
                let transform =
                    Affine::scale_non_uniform(w as f64 / sw as f64, h as f64 / sh as f64)
                        * page.initial_transform(true).to_kurbo();
                hayro::render_into(
                    page,
                    &cache,
                    &interpreter,
                    &settings,
                    &mut context,
                    transform,
                );
                context.flush();
                let mut pixmap = Pixmap::new(w as u16, h as u16);
                context.render_with(
                    &mut pixmap,
                    &mut Resources::default(),
                    RasterizerSettings {
                        target_init: TargetInit::Clear(WHITE),
                        ..Default::default()
                    },
                );
                Ok(pixmap.take_rgba8(ImageAlphaType::Alpha))
            },
        )?);
    }
    Ok(
        json!({"backend":"hayro-0.9.0", "page_count":pdf.pages().len(), "open_ms":open_ms,"pages":results}),
    )
}

#[cfg(feature = "pdfium")]
fn run(options: &Options) -> Result<Value> {
    use pdfium_render::prelude::*;
    let start = Instant::now();
    let pdfium = Pdfium::new(Pdfium::bind_to_library(&options.dll)?);
    let pdf = pdfium.load_pdf_from_file(&options.input, None)?;
    let open_ms = start.elapsed().as_secs_f64() * 1000.0;
    let mut results = Vec::new();
    for index in 0..usize::try_from(pdf.pages().len())?.min(8) {
        let size = pdf.pages().page_size(index as i32)?;
        let source = (size.width().value as f64, size.height().value as f64);
        results.push(benchmark_page(options, index, source, |w, h| {
            let page = pdf.pages().get(index as i32)?;
            let bitmap = page
                .render_with_config(&PdfRenderConfig::new().set_target_size(w as i32, h as i32))?;
            if bitmap.width() != w as i32 || bitmap.height() != h as i32 {
                return Err("PDFium geometry mismatch".into());
            }
            Ok(bitmap.as_rgba_bytes())
        })?);
    }
    Ok(
        json!({"backend":"pdfium-8044", "page_count":pdf.pages().len(), "open_ms":open_ms,"pages":results}),
    )
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() < 4 {
        return Err(
            "Usage: gjoa-pdf-lab INPUT.pdf OUTPUT_DIR WIDTH WARM_REPEATS [PDFIUM_LIBRARY]".into(),
        );
    }
    let options = Options {
        input: PathBuf::from(&args[0]),
        output: PathBuf::from(&args[1]),
        width: args[2].to_str().ok_or("Invalid width")?.parse()?,
        repeats: args[3].to_str().ok_or("Invalid repeats")?.parse()?,
        #[cfg(feature = "pdfium")]
        dll: PathBuf::from(
            args.get(4)
                .ok_or("PDFium requires an absolute library path")?,
        ),
    };
    if !options.input.is_absolute()
        || !options.output.is_absolute()
        || !(1..=20).contains(&options.repeats)
        || std::fs::metadata(&options.input)?.len() > 512 * 1024 * 1024
    {
        return Err("Invalid input, output, repeat count or source budget".into());
    }
    #[cfg(feature = "pdfium")]
    if !options.dll.is_absolute() {
        return Err("PDFium requires an absolute library path".into());
    }
    std::fs::create_dir_all(&options.output)?;
    println!("{}", serde_json::to_string_pretty(&run(&options)?)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reader_geometry_limits_remain_in_force() {
        assert_eq!(dimensions(800, (600.0, 900.0)).unwrap(), (800, 1200));
        for (w, s) in [
            (0, (1.0, 1.0)),
            (8193, (1.0, 1.0)),
            (8192, (1.0, 1.0)),
            (800, (0.0, 1.0)),
            (800, (1.0, f64::NAN)),
            (800, (1.0, 1000.0)),
        ] {
            assert!(dimensions(w, s).is_err());
        }
    }
}
