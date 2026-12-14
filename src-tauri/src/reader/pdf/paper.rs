//! Conservative paper replacement: raster images and complex/color artwork are never filtered.
use hayro::{
    hayro_interpret::{
        BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageData,
        ImageDrawProps, InterpreterCache, InterpreterSettings, Paint, RasterImage, SoftMask,
        font::{Glyph, GlyphRun},
        interpret_page,
        util::TransformExt,
    },
    hayro_syntax::page::Page,
    kurbo::{BezPath, Rect},
};

struct Audit(bool);
impl Audit {
    fn paint(&mut self, props: DrawProps<'_>, mode: &DrawMode) {
        if matches!(mode, DrawMode::Invisible) {
            return;
        }
        self.0 &= props.soft_mask.is_none() && props.blend_mode == BlendMode::Normal;
        self.0 &= match props.paint {
            Paint::Color(color) => {
                let [r, g, b, a] = color.to_rgba().to_rgba8();
                r == g && g == b && (r == 0 || r == 255) && a == 255
            }
            Paint::Pattern(_) => false,
        };
    }
}
impl<'a> Device<'a> for Audit {
    fn draw_path(&mut self, _: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        self.paint(props, mode);
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        // Type3 character programs can contain images/patterns of their own; the
        // outer interpreter reports them as glyphs rather than drawing operations.
        self.0 &= run
            .glyphs()
            .iter()
            .all(|glyph| !matches!(&**glyph, Glyph::Type3(_)));
        self.paint(props, mode);
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.0 = false;
    }
    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend: BlendMode,
    ) {
        self.0 &= opacity == 1. && mask.is_none() && blend == BlendMode::Normal;
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

pub(super) fn is_monochrome<'a>(page: &'a Page<'a>, settings: &InterpreterSettings) -> bool {
    let cache = InterpreterCache::new();
    let (width, height) = page.render_dimensions();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0., 0., width as f64, height as f64),
        &cache,
        page.xref(),
        settings.clone(),
    );
    let mut audit = Audit(true);
    interpret_page(page, &mut context, &mut audit);
    audit.0
}

pub(super) fn recolor(rgba: &mut [u8], paper: [u8; 3], ink: [u8; 3]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let white = u32::from(pixel[0]);
        for c in 0..3 {
            pixel[c] = ((white * u32::from(paper[c]) + (255 - white) * u32::from(ink[c]) + 127)
                / 255) as u8;
        }
    }
}

/// Validate the full-resolution image, never a thumbnail that could hide marks.
/// Hayro calls this only for unclipped root-page image operations.
pub(super) fn is_white_page_image(
    image: &RasterImage<'_>,
    props: &ImageDrawProps<'_>,
    target: Rect,
) -> bool {
    if props.soft_mask.is_some() || props.blend_mode != BlendMode::Normal {
        return false;
    }
    let (width, height) = (image.width(), image.height());
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 16_777_216
    {
        return false;
    }
    let [a, b, c, d, e, f] = props.transform.as_coeffs();
    if ![a, b, c, d, e, f].iter().all(|n| n.is_finite())
        || !((b.abs() < 1e-8 && c.abs() < 1e-8) || (a.abs() < 1e-8 && d.abs() < 1e-8))
    {
        return false;
    }
    let bounds =
        props
            .transform
            .transform_rect_bbox(Rect::new(0., 0., width as f64, height as f64));
    if !bounds.inflate(1. / 256., 1. / 256.).contains_rect(target) {
        return false;
    }
    let mut white = false;
    image.with_rgba(
        |pixels, alpha| {
            white = alpha.is_none()
                && match pixels {
                    ImageData::Rgb(rgb) => {
                        rgb.width == width
                            && rgb.height == height
                            && rgb.data.len() == width as usize * height as usize * 3
                            && rgb.data.iter().all(|&n| n == 255)
                    }
                    ImageData::Luma(luma) => {
                        luma.width == width
                            && luma.height == height
                            && luma.data.len() == width as usize * height as usize
                            && luma.data.iter().all(|&n| n == 255)
                    }
                };
        },
        None,
    );
    white
}
