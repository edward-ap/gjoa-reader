# PDF backend experiment

Standalone comparison of Hayro 0.9.0 (Rust PDF interpreter/rasterizer) with the
Reader's bundled PDFium 8044. This crate does not change the application's
dependencies, format registry, document editions, or user profile.

## Why not just lopdf?

The common endpoint is a tightly packed, straight-alpha RGBA page. The current
DjVu adapter calls `djvu-rs`'s `render_with`, which already decodes and composites
the page. The application's generated-publication renderer paints its own much
smaller layout vocabulary: positioned glyphs, images and rules.

`lopdf` exposes PDF objects and content operations (`operator` plus `operands`),
not a fully resolved page ready for that layout renderer. A PDF interpreter must
resolve text encodings, font programs and metrics, transformation and graphics
state, paths, clipping, masks, patterns and transparency. Extracted Unicode text
is not an adequate substitute for the PDF's glyph painting instructions.

Hayro supplies that missing interpreter and a rasterizer. Reusing the Reader's
RGBA delivery and viewport is straightforward; building our own PDF interpreter
on top of lopdf would be a separate, substantial project.

Sources: [lopdf Operation](https://docs.rs/lopdf/latest/lopdf/content/struct.Operation.html),
[Hayro](https://github.com/LaurenzV/hayro).

## Reproduce

Run from this directory. Rust dependencies are locked. The fixture and comparison
scripts need Python with `reportlab`, `pypdf` and `Pillow` installed. Keep binaries,
fixtures and diagnostic output outside the checkout. The commands below use a
new evidence directory; choose another directory for a separate run.

```powershell
$evidence = 'C:\Temp\gjoa-pdf-lab-reproduction'
New-Item -ItemType Directory -Force $evidence
python fixtures.py "$evidence\fixtures"

cargo build --release --locked
Copy-Item target\release\gjoa-pdf-lab.exe "$evidence\hayro.exe"
cargo build --release --locked --no-default-features --features pdfium
Copy-Item target\release\gjoa-pdf-lab.exe "$evidence\pdfium.exe"

python compare.py --hayro "$evidence\hayro.exe" `
  --pdfium "$evidence\pdfium.exe" `
  --pdfium-library (Resolve-Path ..\..\src-tauri\assets\pdfium\bin\pdfium.dll) `
  --input "$evidence\fixtures\synthetic-rendering.pdf" `
  --output "$evidence\comparison"
```

The CLI can also run either backend directly:

```text
gjoa-pdf-lab INPUT.pdf OUTPUT_DIR WIDTH WARM_REPEATS [PDFIUM_LIBRARY]
```

Paths must be absolute. The lab renders at most the first eight pages, caps source
size at 512 MiB, and applies the Reader's 8192-pixel axis and 16,777,216-pixel
output limits. These output limits do not bound all interpreter allocations.
The comparison script gives each process a 60-second timeout.

Each page has one initial render and three warm renders by default. The document
and Hayro cache persist across pages, so an initial page render is not a fresh
process or an empty document cache. PNG encoding is excluded from timings. JSON
records open times, all render samples, geometry, ink and alpha checks, binary
sizes and hashes. RGB mean absolute error is diagnostic, not a visual equivalence
threshold. Paired thumbnails require visual inspection.

## Observed on Windows, 2026-11-13

Six synthetic pages exercised embedded Cyrillic fonts, standard unembedded fonts,
paths, clipping, shading, multiply blending, JPEG scans, image alpha masks, saved
form appearances, and rotation with a crop box. Both backends produced the same
output dimensions at widths 800 and 1600; all pages contained ink and opaque
paper. All six paired thumbnails were inspected, including the rotated crop.
There were small font, antialiasing and image filtering differences.

| Measurement | Hayro | PDFium baseline |
| --- | --- | --- |
| Warm median render range, width 800 | 1.31–15.84 ms/page | 2.14–20.68 ms/page |
| Warm median render range, width 1600 | 3.99–20.42 ms/page | 6.90–41.40 ms/page |
| Standalone release binary | 6,889,472 bytes | 1,579,520 bytes + 7,370,752-byte DLL |

These are three warm samples per page on a tiny synthetic corpus, not a general
performance result, app size prediction, or production compatibility sign-off.
No private books, production profiles, memory benchmarks or native macOS runs
were involved. Encrypted files, malformed PDFs, large books, JBIG2/JPX and unusual
font/color configurations still need a representative opt-in corpus.

Validation passed for both backend builds: geometry unit test, rustfmt and Clippy
with warnings denied. `cargo check --locked --target aarch64-apple-darwin` passed
for the default Hayro build. This checks compilation, not macOS linking or runtime
behavior, and does not check the Tauri application.

## Visual C++ runtime is a separate question

PE inspection of this checkout's PDFium DLL found imports from KERNEL32, ADVAPI32,
GDI32 and USER32 only, with no VCRUNTIME or MSVCP import. The existing Reader
release executable imports MSVCP140 directly. Removing this PDFium DLL alone
therefore does not explain or eliminate the Reader's redistributable requirement;
the origin of the executable's MSVCP140 dependency has not been traced here.

Even the default Rust-only Hayro lab imports VCRUNTIME140 on the MSVC target.
Building the lab with a static CRT removed both VCRUNTIME and MSVCP imports:

```powershell
cargo rustc --release --locked --no-default-features --features hayro -- -C target-feature=+crt-static
```

That lab executable is 7,060,480 bytes. This is not a fix for the full application's
native dependency/link configuration.

## macOS work beyond PDF

* The initial PDF adapter embedded a Windows `pdfium.dll`. Production now uses
  Hayro; the historical PDFium extraction worker is excluded behind the explicit
  `pdfium-experiments` feature. Native macOS packaging/runtime still need testing.
* The initial audit found DirectWrite fallback on Windows and `Unavailable`
  elsewhere. The subsequent cosmic-text integration replaces that provider with
  Rust shaping/rasterization over installed system fonts. Windows publication and
  saved-page reopening were tested; macOS runtime font discovery/coverage still
  needs validation. Persisted editions and font identities remain authoritative.
* UnRAR's C++ and SQLite's C code are native dependencies, but are not inherently
  Windows-only. Eliminating every non-Rust dependency is a different goal from
  supporting macOS.
* The application still needs an actual Apple Silicon build, packaging and native
  runtime tests, including WebView behavior and font coverage.

A production Hayro adapter must also respect the Reader's `Document: Send + Sync`
boundary, worker isolation, cancellation/resource policy, exact raster geometry
and immutable source/edition contracts. This single-threaded standalone lab does
not establish those integration properties.
