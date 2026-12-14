//! System fonts are discovered and rendered only while publishing. No OS text renderer.
use super::system_fallback::{
    FallbackRequest, FallbackResult, NativeGlyph, SystemFontFallbackProvider,
};
use cosmic_text::{
    Align, Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent,
    SwashImage, Weight, Wrap,
};
use std::cell::RefCell;
use unicode_segmentation::UnicodeSegmentation;

const SCALE: f32 = 3.;
const MAX_GLYPH_AXIS: u32 = 512;
const MAX_RUN_RASTER_BYTES: usize = 8 * 1024 * 1024;

// Discover installed fonts lazily, once per publishing thread, including when separate
// resolvers are used for body text, notes and running headers. Literata-only books do
// not scan the system font directories. Neither this state nor font files are persisted.
thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

pub struct CosmicSystemFallback;
impl SystemFontFallbackProvider for CosmicSystemFallback {
    fn resolve_and_render(
        &mut self,
        request: FallbackRequest<'_>,
    ) -> Result<FallbackResult, String> {
        validate(&request)?;
        ENGINE.with(|engine| {
            engine
                .borrow_mut()
                .get_or_insert_with(|| Engine::new(FontSystem::new()))
                .render(request)
        })
    }
}

fn validate(request: &FallbackRequest<'_>) -> Result<(), String> {
    if request.text.len() > super::font_resolver::MAX_RUN_BYTES
        || request.text.encode_utf16().count() > 1024
        || !request.size.is_finite()
        || !(1. ..=96.).contains(&request.size)
        || request.text.contains(['\r', '\n'])
    {
        return Err("Invalid system fallback run / resource limit".into());
    }
    Ok(())
}

struct Engine {
    fonts: FontSystem,
    raster: SwashCache,
}
impl Engine {
    fn new(fonts: FontSystem) -> Self {
        Self {
            fonts,
            raster: SwashCache::new(),
        }
    }

    fn render(&mut self, request: FallbackRequest<'_>) -> Result<FallbackResult, String> {
        validate(&request)?;
        // cosmic-text panics when shaping against an empty database. Propagate an
        // ordinary unavailable result so FontResolver can persist last-resort boxes.
        if self.fonts.db().faces().next().is_none() {
            return Err("No system fonts available".into());
        }
        let attrs = Attrs::new()
            .family(Family::Serif)
            .weight(if request.style.bold {
                Weight::BOLD
            } else {
                Weight::NORMAL
            })
            .style(if request.style.italic {
                Style::Italic
            } else {
                Style::Normal
            });
        let mut buffer = Buffer::new(
            &mut self.fonts,
            Metrics::new(request.size, request.size * 1.4),
        );
        // This buffer shapes one fallback fragment, never a book paragraph. Our own
        // composer remains responsible for wrapping, justification and pagination.
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, None);
        buffer.set_text(request.text, &attrs, Shaping::Advanced, Some(Align::Left));
        buffer.shape_until_scroll(&mut self.fonts, false);
        let clusters: Vec<_> = request
            .text
            .grapheme_indices(true)
            .map(|(start, text)| (start, start + text.len()))
            .collect();
        let mut result = FallbackResult {
            advance: 0.,
            glyphs: vec![],
        };
        let mut raster_bytes = 0usize;
        for run in buffer.layout_runs() {
            if run.line_i != 0 || !run.line_w.is_finite() || !(0. ..=65536.).contains(&run.line_w) {
                return Err("Invalid system fallback line geometry".into());
            }
            result.advance = run.line_w;
            for glyph in run.glyphs {
                if result.glyphs.len() >= 4096
                    || glyph.start >= glyph.end
                    || request.text.get(glyph.start..glyph.end).is_none()
                    || !glyph.x.is_finite()
                    || !glyph.y.is_finite()
                    || !glyph.w.is_finite()
                    || glyph.x.abs() > 65536.
                    || glyph.y.abs() > 65536.
                    || glyph.w.abs() > 65536.
                {
                    return Err("Invalid system fallback glyph / resource limit".into());
                }
                // A missing combining mark must replace its entire grapheme, while
                // keeping neighbouring shaped glyphs and the original UTF-8 ranges.
                let start = clusters
                    .iter()
                    .find(|&&(a, b)| a <= glyph.start && glyph.start < b)
                    .map(|&(a, _)| a)
                    .ok_or("Invalid fallback cluster start")?;
                let end = clusters
                    .iter()
                    .find(|&&(a, b)| a < glyph.end && glyph.end <= b)
                    .map(|&(_, b)| b)
                    .ok_or("Invalid fallback cluster end")?;
                let physical = glyph.physical((0., 0.), SCALE);
                // FontResolver caches complete runs under a byte budget. Avoid a second,
                // unbounded per-position bitmap cache inside SwashCache.
                let image = self
                    .raster
                    .get_image_uncached(&mut self.fonts, physical.cache_key);
                let blank = request.text[start..end]
                    .chars()
                    .all(|c| c.is_whitespace() || super::font_resolver::invisible(c));
                let mut native = NativeGlyph {
                    start,
                    end,
                    x: physical.x as f32 / SCALE,
                    y: physical.y as f32 / SCALE,
                    advance: glyph.w,
                    width: 0,
                    height: 0,
                    mask: vec![],
                    rgba: None,
                    family: self
                        .fonts
                        .db()
                        .face(glyph.font_id)
                        .map(|face| {
                            format!(
                                "{} / {} / {}",
                                face.families.first().map_or("", |f| f.0.as_str()),
                                face.post_script_name,
                                face.index
                            )
                        })
                        .unwrap_or_default(),
                    glyph_id: glyph.glyph_id,
                    missing: glyph.glyph_id == 0 || (image.is_none() && !blank),
                };
                if let Some(image) = image {
                    native.x += image.placement.left as f32 / SCALE;
                    native.y -= image.placement.top as f32 / SCALE;
                    native.width = image.placement.width;
                    native.height = image.placement.height;
                    (native.mask, native.rgba) = pixels(image)?;
                }
                raster_bytes = raster_bytes
                    .checked_add(native.mask.len())
                    .and_then(|n| n.checked_add(native.rgba.as_ref().map_or(0, Vec::len)))
                    .filter(|&n| n <= MAX_RUN_RASTER_BYTES)
                    .ok_or("System fallback run raster budget exceeded")?;
                result.glyphs.push(native);
            }
        }
        Ok(result)
    }
}

/// Swash's alpha masks and straight RGBA images match persisted fallback PNGs.
fn pixels(image: SwashImage) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    let width = image.placement.width;
    let height = image.placement.height;
    if width > MAX_GLYPH_AXIS || height > MAX_GLYPH_AXIS {
        return Err("System fallback glyph raster budget exceeded".into());
    }
    let count = width as usize * height as usize;
    match image.content {
        SwashContent::Mask if image.data.len() == count => Ok((image.data, None)),
        SwashContent::Color if image.data.len() == count * 4 => {
            let mask = image.data.chunks_exact(4).map(|p| p[3]).collect();
            Ok((mask, Some(image.data)))
        }
        // The rasterizer requests grayscale AA, never platform-dependent LCD masks.
        _ => Err("Unsupported or invalid system fallback raster".into()),
    }
}

#[cfg(test)]
#[path = "cosmic_fallback_tests.rs"]
mod tests;
