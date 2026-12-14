//! Hayro owns PDF parsing and rasterization on one worker. Only IDs and RGBA cross threads.
use super::{
    document::{Document, PageAppearance, PageInfo, RenderRequest, RenderedPage, Result},
    format::{DocumentFormatHandler, FormatId, ProbeResult},
};
use hayro::{
    RenderCache, RenderSettings,
    hayro_interpret::{InterpreterSettings, util::TransformExt},
    hayro_syntax::Pdf,
    kurbo::Affine,
    vello_cpu::{
        Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit,
        color::{AlphaColor, Srgb, palette::css::WHITE},
        peniko::ImageAlphaType,
    },
};
use std::{
    collections::HashMap,
    io::Read,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        mpsc::{self, Sender},
    },
};

pub mod extraction;
mod paper;
#[cfg(feature = "pdfium-experiments")]
pub mod pdfium_worker;
#[cfg(feature = "pdfium-experiments")]
pub mod semantics;
#[cfg(feature = "pdfium-experiments")]
pub use pdfium_worker::{
    extract_evidence, extract_fast_evidence, extract_semantics, inspect_evidence,
    inspect_fast_evidence, sample_evidence,
};

pub const PDF: FormatId = FormatId("pdf");
pub struct PdfFormatHandler;
impl DocumentFormatHandler for PdfFormatHandler {
    fn format_id(&self) -> FormatId {
        PDF
    }
    fn filter_name(&self) -> &'static str {
        "PDF books"
    }
    fn supported_extensions(&self) -> &'static [&'static str] {
        &["pdf"]
    }
    fn probe(&self, header: &[u8]) -> ProbeResult {
        if header.starts_with(b"%PDF-") {
            ProbeResult::Supported
        } else {
            ProbeResult::NotMine
        }
    }
    fn open(&self, path: &Path) -> Result<Arc<dyn Document>> {
        Ok(Arc::new(PdfSourceDocument::open(path)?))
    }
}

enum Command {
    Open(PathBuf, Sender<Result<(u64, Vec<PageInfo>)>>),
    Render(
        u64,
        usize,
        RenderRequest,
        PageAppearance,
        Sender<Result<RenderedPage>>,
    ),
    Close(u64, Sender<()>),
}
struct StoredPdf {
    pdf: Pdf,
    monochrome: HashMap<usize, bool>,
}

// A malformed PDF must fail its operation, rather than killing the shared worker.
// This is not process isolation or a bound on all allocations inside the interpreter.
fn guarded<T>(operation: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(operation))
        .unwrap_or_else(|_| Err("PDF processing failed inside Hayro".into()))
}
fn engine() -> Result<&'static Sender<Command>> {
    static ENGINE: OnceLock<Result<Sender<Command>>> = OnceLock::new();
    ENGINE
        .get_or_init(|| {
            let (sender, receiver) = mpsc::channel();
            std::thread::Builder::new()
                .name("reader-hayro".into())
                .spawn(move || {
                    let mut documents = HashMap::<u64, StoredPdf>::new();
                    let mut next = 1u64;
                    while let Ok(command) = receiver.recv() {
                        match command {
                            Command::Open(path, reply) => {
                                let result = guarded(|| {
                                    let limit = crate::library::store::MAX_SOURCE_BYTES;
                                    let mut bytes = Vec::new();
                                    std::fs::File::open(path)
                                        .map_err(|e| e.to_string())?
                                        .take(limit + 1)
                                        .read_to_end(&mut bytes)
                                        .map_err(|e| e.to_string())?;
                                    if bytes.len() as u64 > limit {
                                        return Err("PDF exceeds 512 MiB".into());
                                    }
                                    let pdf = Pdf::new(bytes).map_err(|e| {
                                        format!(
                                            "Cannot open PDF (password entry is unsupported): {e:?}"
                                        )
                                    })?;
                                    if pdf.pages().is_empty() || pdf.pages().len() > 20_000 {
                                        return Err("Invalid PDF page count".into());
                                    }
                                    let mut pages = Vec::with_capacity(pdf.pages().len());
                                    for page in pdf.pages().iter() {
                                        let crop = page.intersected_crop_box();
                                        let (width, height) = page.render_dimensions();
                                        if crop.width() <= 0.
                                            || crop.height() <= 0.
                                            || !width.is_finite()
                                            || !height.is_finite()
                                            || !(1. ..=100_000.).contains(&width)
                                            || !(1. ..=100_000.).contains(&height)
                                        {
                                            return Err("Invalid PDF page geometry".into());
                                        }
                                        pages.push(PageInfo {
                                            width: width.round() as u32,
                                            height: height.round() as u32,
                                            dpi: Some(72),
                                        });
                                    }
                                    let id = next;
                                    next =
                                        next.checked_add(1).ok_or("PDF handle limit exceeded")?;
                                    documents.insert(
                                        id,
                                        StoredPdf {
                                            pdf,
                                            monochrome: HashMap::new(),
                                        },
                                    );
                                    Ok((id, pages))
                                });
                                let _ = reply.send(result);
                            }
                            Command::Render(id, index, request, appearance, reply) => {
                                let result = guarded(|| {
                                    render(
                                        documents.get_mut(&id).ok_or("PDF is closed")?,
                                        index,
                                        request,
                                        appearance,
                                    )
                                });
                                let _ = reply.send(result);
                            }
                            Command::Close(id, reply) => {
                                documents.remove(&id);
                                let _ = reply.send(());
                            }
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
            Ok(sender)
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn render(
    document: &mut StoredPdf,
    index: usize,
    request: RenderRequest,
    appearance: PageAppearance,
) -> Result<RenderedPage> {
    let length = request.byte_len()?;
    let page = document
        .pdf
        .pages()
        .get(index)
        .ok_or("Page index out of range")?;
    let (sw, sh) = page.render_dimensions();
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let monochrome = appearance != PageAppearance::Original
        && *document
            .monochrome
            .entry(index)
            .or_insert_with(|| paper::is_monochrome(page, &interpreter));
    let (paper, ink) = appearance.palette();
    let dark_paper = PageAppearance::Custom(paper).palette().1 == [255; 3];
    // Complex pages keep source ink. Use a light underlay, or retain white for
    // dark settings. A verified white raster paper layer is replaced separately.
    let underlay = if monochrome || appearance == PageAppearance::Original || dark_paper {
        WHITE
    } else {
        AlphaColor::<Srgb>::from_rgb8(paper[0], paper[1], paper[2])
    };
    let mut context = RenderContext::new(request.width as u16, request.height as u16);
    let transform = Affine::scale_non_uniform(
        request.width as f64 / sw as f64,
        request.height as f64 / sh as f64,
    ) * page.initial_transform(true).to_kurbo();
    hayro::render_into(
        page,
        &cache,
        &interpreter,
        &RenderSettings {
            page_image_replacement: (appearance != PageAppearance::Original).then_some(
                hayro::PageImageReplacement {
                    rgb: paper,
                    predicate: paper::is_white_page_image,
                },
            ),
            ..Default::default()
        },
        &mut context,
        transform,
    );
    context.flush();
    let mut pixmap = Pixmap::new(request.width as u16, request.height as u16);
    context.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(underlay),
            ..Default::default()
        },
    );
    let mut rgba = pixmap.take_rgba8(ImageAlphaType::Alpha);
    if rgba.len() != length {
        return Err("PDF raster geometry mismatch".into());
    }
    // The interpreter audit excludes images/patterns/masks. This final check also
    // protects against color glyphs or an unrecognized interpreter drawing path.
    if monochrome
        && rgba
            .chunks_exact(4)
            .all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255)
    {
        paper::recolor(&mut rgba, paper, ink);
    }
    Ok(RenderedPage {
        width: request.width,
        height: request.height,
        rgba,
    })
}

pub struct PdfSourceDocument {
    id: u64,
    pages: Vec<PageInfo>,
    sender: Sender<Command>,
}
impl PdfSourceDocument {
    pub fn open(path: &Path) -> Result<Self> {
        let sender = engine()?.clone();
        let (reply, result) = mpsc::channel();
        sender
            .send(Command::Open(path.into(), reply))
            .map_err(|e| e.to_string())?;
        let (id, pages) = result.recv().map_err(|e| e.to_string())??;
        Ok(Self { id, pages, sender })
    }
}
impl Drop for PdfSourceDocument {
    fn drop(&mut self) {
        let (reply, result) = mpsc::channel();
        if self.sender.send(Command::Close(self.id, reply)).is_ok() {
            let _ = result.recv();
        }
    }
}
impl Document for PdfSourceDocument {
    fn format_id(&self) -> FormatId {
        PDF
    }
    fn page_count(&self) -> usize {
        self.pages.len()
    }
    fn page_info(&self, index: usize) -> Result<PageInfo> {
        self.pages
            .get(index)
            .cloned()
            .ok_or_else(|| "Page index out of range".into())
    }
    fn supports_page_appearance(&self) -> bool {
        true
    }
    fn render_page(&self, index: usize, request: RenderRequest) -> Result<RenderedPage> {
        self.render_with_appearance(index, request, PageAppearance::Original)
    }
    fn render_with_appearance(
        &self,
        index: usize,
        request: RenderRequest,
        appearance: PageAppearance,
    ) -> Result<RenderedPage> {
        request.byte_len()?;
        self.page_info(index)?;
        let (reply, result) = mpsc::channel();
        self.sender
            .send(Command::Render(self.id, index, request, appearance, reply))
            .map_err(|e| e.to_string())?;
        result.recv().map_err(|e| e.to_string())?
    }
}

#[cfg(test)]
#[path = "pdf/tests.rs"]
mod tests;
