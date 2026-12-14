//! Legacy reconstruction evidence schema. PDFium extraction is an opt-in experiment.
use crate::publication::Metadata;
use serde::{Deserialize, Serialize};
#[cfg(any(test, feature = "pdfium-experiments"))]
use std::path::Path;
pub const MAX_PAGES: usize = 3000;
pub const MAX_CHARS_PAGE: usize = 30_000;
pub const MAX_CHARS: usize = 6_000_000;
pub const MAX_OBJECTS: usize = 20_000;
pub const MAX_IMAGES_PAGE: usize = 128;
pub const MAX_IMAGE_BYTES: usize = 128 * 1024 * 1024;
static EXTRACTIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Diagnostic counter: persisted Reader opens must leave it unchanged.
pub fn extraction_count() -> usize {
    EXTRACTIONS.load(std::sync::atomic::Ordering::Relaxed)
}
// Parallel Rust tests share the PDFium worker and the process diagnostic above.
// Correlate the no-extraction acceptance test with source bytes, including staged
// copies, so another test's extraction cannot look like forbidden publication.
#[cfg(test)]
static TEST_SOURCE_EXTRACTIONS: std::sync::Mutex<std::collections::BTreeMap<String, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(test)]
fn test_source_fingerprint(path: &Path) -> Option<String> {
    crate::library::store::hash_reader(std::fs::File::open(path).ok()?).ok()
}

#[cfg(test)]
pub(crate) fn extraction_count_for_source(path: &Path) -> usize {
    let key = test_source_fingerprint(path).expect("test PDF source must be readable");
    *TEST_SOURCE_EXTRACTIONS
        .lock()
        .unwrap()
        .get(&key)
        .unwrap_or(&0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfChar {
    pub index: usize,
    pub text: String,
    /// Left, top, right, bottom, in unrotated PDF points, Y down.
    pub bounds: [f32; 4],
    pub baseline: f32,
    pub size: f32,
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    pub angle: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfImage {
    pub object: usize,
    pub bounds: [f32; 4],
    pub background: bool,
    pub asset: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfPageEvidence {
    pub index: usize,
    pub width: f32,
    pub height: f32,
    pub rotated: bool,
    pub chars: Vec<PdfChar>,
    pub images: Vec<PdfImage>,
    pub rules: Vec<[f32; 4]>,
    pub complex_objects: usize,
    pub text_objects: usize,
    pub bookmarks: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfEvidence {
    pub metadata: Metadata,
    pub pages: Vec<PdfPageEvidence>,
    pub extraction_ms: f64,
    pub image_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfFastBlock {
    pub text: String,
    pub bounds: [f32; 4],
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Serialize, Deserialize)]
pub struct PdfFastEvidence {
    pub pages: PdfEvidence,
    pub blocks: Vec<Vec<PdfFastBlock>>,
    pub native_text: Vec<String>,
}

#[cfg(feature = "pdfium-experiments")]
#[path = "legacy_extraction.rs"]
mod runtime;
#[cfg(feature = "pdfium-experiments")]
pub use runtime::{extract, extract_fast, sample};
