# Native boundary and isolated validation

GjøaReader is a separate Tauri application. Its configured application identifier
selects its own production data directory; startup never probes another reader's
profile and never imports or migrates a sibling application's Library.

The only data-root override is the **process environment** variable
READER_TEST_DATA_DIR. It must be an absolute path. JavaScript cannot set it.
Use a newly created temporary directory for native smoke runs. The override covers
Library, preferences, UI state, legacy progress, annotations, the shared font cache
and the window-state plugin together. Without it, Tauri's app_data_dir() supplies
the application-specific root. Ordinary unit tests create their own temporary
stores and do not start Tauri or open the production Library.

## Reader, renderer and publication

The registered Document abstraction owns paged format behavior. Fixed formats and
persisted generated editions implement that same contract. Frontend hosts know
pages, geometry and accepted view identity; they must not branch on source format.
Source parsing and typesetting happen during publication, never when opening a
saved generated page. Source and edition hashes, versioned profiles/codecs,
bounded checked paths, transactional Library installation and compensation remain
native responsibilities.

Literata and the canonical RustyBuzz/fontdue layout/render path remain bundled.
Only text fragments missing from Literata use cosmic-text 0.19.0 with installed
system fonts, HarfRust shaping and Swash rasterization. Discovery is lazy and
shared per publishing thread; it does not run for Literata-only text. This fallback
shapes a single unwrapped fragment, never replaces the application's paragraph
composer, and preserves UTF-8 cluster ranges, styles, baseline-relative placement
and bounded alpha/color raster assets. No DirectWrite fallback provider is used.

Generated publisher version 28 identifies the changed fallback implementation.
Earlier editions remain readable and are never republished on open. System font
availability can change a newly imported book's fallback appearance and metrics;
resolved masks/color glyphs and their fingerprint are saved with the edition, so
reopening it does not discover or require those system fonts. Unsupported clusters
still use the existing last-resort boxes and import warnings. A completely absent
system font collection is handled the same way.

Publisher 29 adds an immutable `publishingProfile` to generated manifests: form
factor, page width/height, and Literata text size. Native preferences validate the
same bounds as the first-launch dialog. A synchronous publishing operation takes
one snapshot; existing composers access its em-normalized geometry through a
thread-local RAII scope, restored on nesting/unwind and isolated between threads.
There are no preference reads or async work inside that scope. Text and all other
typographic metrics retain their proportions; rendering uniformly maps the saved
19-unit em coordinates to the selected size. Logical layout extents are rounded
up for storage; public page geometry uses the exact selected dimensions.

The saved profile participates in edition identity independently of the bundled
font fingerprint. Opening/rendering uses the manifest snapshot, never current
preferences. Profiled pages keep existing codecs/font storage, source offsets,
footnote allocation, bounded RGBA, progress and annotation contracts. Publisher
1–28 manifests without a profile keep their original 800 × 1120 interpretation.
Fixed-layout/image editions do not acquire a text publishing profile. Duplicate
imports reuse existing Library items; choosing a default is not a republish command.
Phone composition disables floating/gallery image policies and centers images;
the frozen fallback composer also uses the selected geometry and disables floats.

Publisher 30 adds conservative prose repair to FB2/EPUB imports. Format parsers
approve only adjacent ordinary paragraph siblings in one container; a common
semantic pass requires a lowercase continuation and a preceding letter/comma
without sentence-ending punctuation. Dialogue/list markers, verse/quotes, tables,
explicit breaks, chapter/container boundaries, note containers and right-hand
anchors are excluded. Notes themselves are never rewritten. Other source adapters
do not opt in to this heuristic.

Publisher 31 also permits a dash-led paragraph on the left when it contains
a completed sentence followed by a new unfinished sentence. A dialogue marker
on the right still blocks a join. Existing editions keep their saved layout.

The pass replaces only the separating ASCII newline with one space, merges spans
and remaps semantic block indices. Text byte length, UTF-8 offsets, note references,
link targets and emphasis are preserved. Repairs are recorded by UTF-8 offsets in
the hashed paragraph-repairs.json asset without user-facing import warnings.
Repair notices stored in publisher-30 manifests remain diagnostic metadata;
both fresh and cached imports omit them from user-facing warnings. Other import
warnings remain visible, and immutable manifests are not rewritten. Saved
editions through publisher 29 remain readable and are never modified or reissued
on open; the new publisher identity applies only to newly produced editions.

The render command accepts a document identity, page index, bounded dimensions
and a page appearance. Pixels cross IPC as binary RGBA, not JSON arrays or PNGs.
Native render requests are serialized, while the frontend checks abort/generation
before and after native work. A completed obsolete raster must not replace the
current view or authorize a progress save. Single/Facing and Continuous own their
compositions; Continuous keeps only the previous/current/next page window.

PDF parsing and rasterization use Hayro 0.9.0 on one worker, with owned source
bytes and no native PDF handles crossing threads. Source reads are capped at
512 MiB and page counts/geometry and output RGBA retain their existing limits.
Per-operation panic recovery keeps a failed interpretation from killing the
worker; it does not provide process isolation or bound every internal allocation.
Crop/rotation and requested output dimensions are applied before straight-alpha
RGBA delivery. Standard font substitutes/CMaps are embedded by Hayro.

PDF appearance uses the existing generic page-appearance capability and setting.
An interpreter audit permits paper/ink remapping only for opaque black/white
vector/text pages without images, Type3 glyph programs, patterns, soft masks or complex blending. A
final grayscale raster check guards that classification. This includes explicit
white painted backgrounds and supports dark paper with contrasting ink. Other
pages receive only a light underlay; for dark colors they retain original white
paper and ink. Images/scans and colored artwork are never pixel-filtered. Original
always restores source colors; sources, page geometry and edition IDs are unchanged.

A pinned local Hayro patch exposes an opt-in page-image replacement predicate.
The application replaces only an opaque, fully white raster image (RGB or luma)
covering the visible page under an axis-aligned transform. Verification decodes
all source pixels without downsampling, capped at 8192 per axis / 16MP; masks,
non-normal blending, content clips, and nested devices
are excluded. A solid rectangle replaces the image at the same transform and
paint-order position. Other text, image, mask and artwork layers are unchanged,
including their ink colors on dark paper. Original disables this hook entirely.
See vendor/hayro/PATCHES.md and provenance.json; Cargo never edits registry files.

Historical PDFium extraction and reconstruction are behind the opt-in
`pdfium-experiments` Cargo feature. They remain disabled in the product UI and
normal desktop builds neither compile PDFium nor embed/load its DLL. Backend-free
evidence schemas and older saved generated PDF editions remain readable.

Native handles and source lifetimes stay behind the Rust worker/document boundary.
The local viewport extension only presents owned bitmap results. It does not know
books, file formats, Tauri, Library persistence or publication.

## Imports, state and annotations

Upload chunks stay binary and bounded to 1 MiB, with a 512 MiB source limit.
The upload ID filters native stage events. Cancellation can race a committed
publication, so the application drains native work and refreshes Library after the
job settles. No automatic book deletion, broad garbage collection or startup
edition migration is introduced by the UI migration.

Preferences and UI geometry are separate atomic stores. Library progress is
item-based; legacy external-path progress stays separate. Only a fully accepted
view can update progress. Window state is restored while hidden and shown after
frontend composition.

Annotations live in a separate SQLite store, never in immutable edition payloads.
The native validator accepts **DenseUI.Painter version 1**, logical page dimensions,
bounded object/point counts and color/style ranges. Optional solid/dashed style is
backward compatible. The application supplies book identity and serializes saves
across book replacement; the Painter extension only edits the generic model.
Failed reads must not authorize overwriting corrupt annotations.

## Default tests and the external compatibility corpus

No private books, personal settings or historical diagnostic artifacts are shipped.
Default cargo test --locked runs self-contained parser, publication, codec,
rendering, Library transaction and state tests. Fixtures are generated in temporary
directories. Native image-edition rollback uses a synthetic CBZ; generated-edition
rollback uses synthetic FB2, so neither requires a real book.

Thirteen retained corpus regressions are explicitly marked ignored. They are visible
in the test listing; they are **not claimed passed** by the default suite. An
operator may supply their own compatible, read-only fixture corpus:

~~~powershell
$env:GJOA_TEST_CORPUS_DIR = 'D:\reader-test-corpus'
cargo test --locked -- --ignored
Remove-Item Env:GJOA_TEST_CORPUS_DIR
~~~

The corpus root must be absolute and exist; explicitly running these tests without
it fails with a diagnostic rather than silently passing. These historical tests
expect a particular known compatibility collection (DjVu, FB2/CBR, RTF, PDF/EPUB
and CBZ) with their asserted page counts/content. They are separate from the
public, clean-checkout synthetic checks. Do not point this variable at the user's
Library database or application data folder.

The pinned FB2 XSD remains under docs/specifications/fb2 with its upstream notices.
Font, PDFium and decoder notices travel with the required assets; UI bundle fonts
are independent from immutable publication font profiles.

Native smoke validation must use a fresh READER_TEST_DATA_DIR and synthetic books,
and run sequentially because WebView2 profiles/processes are shared resources.
Finish Rust commands that relink the executable before launching a smoke run.
Programmatic WebView tests do not certify physical input, IME, macOS or all DPI
configurations. Platform and external-corpus limitations must be reported explicitly.

## Standalone profile selection

System-font fallback has an explicit opt-in check, separate from the private
external corpus. With CJK, Arabic, Devanagari and color emoji fonts installed, run
`cargo test --locked installed_system_fonts_publication_smoke --lib -- --ignored`
from src-tauri. Set an external absolute GJOA_EVIDENCE_DIR to save a synthetic
render and its font-resolution report. Default tests use a controlled font
database built from existing bundled fixtures, including the empty-font case.

After relinking the standalone executable, run
`node scripts/native-formats-smoke.mjs --release --font-fallback ABSOLUTE_EXTERNAL_DIRECTORY`
to exercise synthetic FB2/EPUB fallback imports through the actual Windows app.
This opt-in requires the same system font coverage, checks persisted resolution
reports, renders all four supported smoke formats and restarts an isolated
profile. It does not validate macOS/Linux runtime behavior.

After all native relinks finish, `node scripts/native-smoke.mjs --release <external-evidence-directory>` tests the optimized executable. Without `--release` it selects debug. The script launches only the executable under this checkout's target directory, verifies the embedded Tauri URL, creates a fresh absolute data and WebView2 profile, then closes/restarts the same profile and compares the exact saved Painter v1 document. It does not run an installer, sign, publish or migrate another application's data. Release and debug results are recorded separately.

## Executable identity

The final Tauri application is `GjøaReader.exe` in both target/debug and target/release.
`mainBinaryName` controls this supported build output; the Cargo package/library
remain `reader`. Native smoke accepts only this exact final executable and the
local.gjoa.reader application identifier. No launcher falls back to a predecessor
binary, and the display/binary rename does not change application data paths.
