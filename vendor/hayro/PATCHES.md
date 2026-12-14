# Page-image replacement hook

Base: published hayro 0.9.0, MIT OR Apache-2.0. `provenance.json` records the
checksum-verified crates.io archive, its upstream commit and every original file
hash. Original licenses are retained. Only `src/lib.rs` is modified.

`RenderSettings::page_image_replacement` defaults to `None`, preserving the
upstream rendering path. When configured, its predicate can identify a
raster image painted on the root page and replace it with an opaque RGB rectangle
at the same pixel-space transform and paint-order position. Earlier paint remains
occluded by the opaque replacement. The predicate receives
the raster image, drawing properties and pixel-space target rectangle. The app
owns full-white/full-page/opaque verification and source-decode budgets.

The hook is disabled on nested devices (including masks, patterns and Type3
glyphs), after content clipping, and after nontrivial
transparency groups. Unmatched images and all later drawing use the original
renderer. It does not filter a finished page bitmap or mutate PDF objects/bytes.

The application uses this hook for a white raster paper layer underneath masked
foreground imagery. It preserves all foreground colors, including dark text when
the user explicitly selects dark paper. It is not a scan recoloring mechanism.

Regression commands:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --locked reader::pdf::tests
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
```

Tests cover eligible paper, foreground colors, Original restoration, nonwhite and
nearly-white images, masks, clipping, opacity, smaller images, preserved occlusion
of preceding content and full-page white Type3 glyph images. Private books and
reference renderings stay outside the checkout.
Remove this source patch only after validating an equivalent upstream API.
