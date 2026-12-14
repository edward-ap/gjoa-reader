use super::*;
use crate::publication::{self, model, system_fallback, typography};
use crate::reader::{document::RenderRequest, registry::FormatRegistry};

fn controlled_engine() -> Engine {
    // Test inputs are bundled, licensed fonts. Never depend on fonts installed on CI.
    let mut db = cosmic_text::fontdb::Database::new();
    for font in typography::CURRENT_FONTS.iter() {
        db.load_font_data(font.to_vec());
    }
    for index in [4, 6] {
        db.load_font_data(typography::V3_FONTS[index].to_vec());
    }
    db.set_serif_family("Literata");
    Engine::new(FontSystem::new_with_locale_and_db("en-US".into(), db))
}

impl SystemFontFallbackProvider for Engine {
    fn resolve_and_render(
        &mut self,
        request: FallbackRequest<'_>,
    ) -> Result<FallbackResult, String> {
        self.render(request)
    }
}

#[test]
fn literata_does_not_initialize_system_fonts() {
    ENGINE.with(|engine| *engine.borrow_mut() = None);
    let faces = typography::CURRENT_FONTS
        .iter()
        .map(|f| rustybuzz::Face::from_slice(f, 0).unwrap())
        .collect::<Vec<_>>();
    let mut resolver = publication::font_resolver::FontResolver::new(&faces);
    resolver
        .resolve(
            "Русский текст, Latin, 0123",
            0,
            model::Style::default(),
            19.,
        )
        .unwrap();
    ENGINE.with(|engine| assert!(engine.borrow().is_none()));
    assert_eq!(resolver.report.system_calls, 0);
}

#[test]
fn fallback_shapes_clusters_styles_and_renders_baseline_relative_masks() {
    let mut engine = controlled_engine();
    let text = "A東京 e\u{301} 😀";
    for style in [
        model::Style::default(),
        model::Style {
            bold: true,
            ..Default::default()
        },
        model::Style {
            italic: true,
            ..Default::default()
        },
        model::Style {
            bold: true,
            italic: true,
            ..Default::default()
        },
    ] {
        let rendered = engine
            .render(FallbackRequest {
                text,
                size: 19.,
                style,
            })
            .unwrap();
        assert!(rendered.advance > 0. && rendered.advance < 300.);
        assert!(rendered.glyphs.iter().all(|g| !g.missing));
        let boundaries = text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .chain(std::iter::once(text.len()))
            .collect::<Vec<_>>();
        for glyph in &rendered.glyphs {
            assert!(boundaries.contains(&glyph.start) && boundaries.contains(&glyph.end));
            assert_eq!(
                glyph.mask.len(),
                glyph.width as usize * glyph.height as usize
            );
        }
        let japanese = rendered
            .glyphs
            .iter()
            .filter(|g| text[g.start..g.end].contains(['東', '京']))
            .collect::<Vec<_>>();
        assert_eq!(japanese.len(), 2);
        assert!(japanese.iter().all(|g| g.family.contains("Noto")
            && g.y < 0.
            && g.y >= -25.
            && g.x >= 0.
            && g.mask.iter().any(|&p| p > 0)));
        assert!(japanese[0].x < japanese[1].x);
        // A combining sequence must not be split into independent source clusters.
        assert!(
            rendered
                .glyphs
                .iter()
                .any(|g| &text[g.start..g.end] == "e\u{301}")
        );
    }
}

#[test]
fn empty_database_and_missing_combining_cluster_reach_last_resort() {
    let mut empty = Engine::new(FontSystem::new_with_locale_and_db(
        "en-US".into(),
        cosmic_text::fontdb::Database::new(),
    ));
    let result = empty
        .render(FallbackRequest {
            text: "東京",
            size: 19.,
            style: Default::default(),
        })
        .unwrap_err();
    assert!(result.contains("No system fonts"));
    let faces = typography::CURRENT_FONTS
        .iter()
        .map(|f| rustybuzz::Face::from_slice(f, 0).unwrap())
        .collect::<Vec<_>>();
    let mut resolver =
        publication::font_resolver::FontResolver::with_provider(&faces, Box::new(empty));
    resolver
        .resolve("\u{10fffd}\u{301}", 0, Default::default(), 19.)
        .unwrap();
    assert_eq!(resolver.report.last_resort_clusters, 1);
    assert_eq!(resolver.report.entries.len(), 1);
    assert_eq!(
        (
            resolver.report.entries[0].start,
            resolver.report.entries[0].end
        ),
        (0, 6)
    );
}

#[test]
fn raster_contract_preserves_color_alpha_and_enforces_limits() {
    let mut image = SwashImage::new();
    image.placement.width = 1;
    image.placement.height = 1;
    image.content = SwashContent::Color;
    image.data = vec![200, 50, 25, 128];
    let (mask, rgba) = pixels(image.clone()).unwrap();
    assert_eq!(mask, [128]);
    assert_eq!(rgba.unwrap(), [200, 50, 25, 128]);
    image.placement.width = 513;
    assert!(pixels(image.clone()).is_err());
    image.placement.width = 1;
    image.data.pop();
    assert!(pixels(image).is_err());
    for (text, size) in [("text", f32::NAN), ("text", 97.), ("one\ntwo", 19.)] {
        assert!(
            validate(&FallbackRequest {
                text,
                size,
                style: Default::default()
            })
            .is_err()
        );
    }
    assert!(
        validate(&FallbackRequest {
            text: &"x".repeat(2049),
            size: 19.,
            style: Default::default()
        })
        .is_err()
    );
}

fn publish(
    provider: Box<dyn SystemFontFallbackProvider>,
    text: &str,
) -> (tempfile::TempDir, crate::library::edition::Manifest) {
    let root = tempfile::tempdir().unwrap();
    let input = root.path().join("synthetic.fb2");
    std::fs::write(&input, b"<FictionBook/>").unwrap();
    let registry = FormatRegistry::default();
    let mut manifest =
        publication::manifest(&"a".repeat(64), registry.detect(&input).unwrap()).unwrap();
    let mut model = model::Publication {
        notes: vec![],
        note_references: vec![],
        schema_version: 1,
        text: String::new(),
        blocks: vec![],
        metadata: Default::default(),
        structure: vec![],
    };
    model
        .append_paragraph(
            vec![(text.into(), Default::default(), None)],
            model::ParagraphKind::Body,
            None,
            None,
        )
        .unwrap();
    manifest.assets.push(
        publication::write_file(
            root.path(),
            "publication.json",
            &serde_json::to_vec(&model).unwrap(),
        )
        .unwrap(),
    );
    typography::publish_with_provider(&model, root.path(), &mut manifest, provider).unwrap();
    manifest.page_count = manifest.pages.len();
    (root, manifest)
}

#[test]
fn cosmic_glyphs_persist_and_reopen_without_fonts_or_provider() {
    let (root, mut manifest) = publish(
        Box::new(controlled_engine()),
        "Русский Latin 東京 😀 e\u{301}",
    );
    assert_eq!(
        manifest.publisher_version,
        publication::CURRENT_PUBLISHER_VERSION
    );
    assert!(manifest.fallback_fingerprint.is_some());
    assert!(manifest.import_warnings.is_empty());
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.path().join("font-resolution.json")).unwrap())
            .unwrap();
    assert!(report["canonical_glyphs"].as_u64().unwrap() > 0);
    assert!(report["system_runs"].as_u64().unwrap() > 0);
    assert_eq!(report["last_resort_clusters"], 0);
    let request = RenderRequest {
        width: 800,
        height: 1120,
    };
    let before = publication::open_payload(root.path(), &manifest)
        .unwrap()
        .render_page(0, request)
        .unwrap()
        .rgba;
    let library = tempfile::tempdir().unwrap();
    std::fs::create_dir(library.path().join("fonts")).unwrap();
    publication::storage::compact(root.path(), &mut manifest, library.path(), &mut vec![]).unwrap();
    system_fallback::FORBID.with(|v| v.set(true));
    let after = publication::open_payload_with_fonts(root.path(), &manifest, Some(library.path()))
        .unwrap()
        .render_page(0, request)
        .unwrap()
        .rgba;
    system_fallback::FORBID.with(|v| v.set(false));
    assert_eq!(before, after);
    // Version 27 uses the same persisted raster format; opening must not republish it.
    manifest.publisher_version = 27;
    manifest.publishing_profile = None;
    manifest.edition_id = publication::identity_manifest(&manifest);
    assert_eq!(
        publication::open_payload_with_fonts(root.path(), &manifest, Some(library.path()))
            .unwrap()
            .render_page(0, request)
            .unwrap()
            .rgba,
        before
    );
}

#[test]
#[ignore = "Explicit opt-in: requires installed CJK, Arabic, Devanagari and color emoji fonts"]
fn installed_system_fonts_publication_smoke() {
    let text = "Русский Latin 東京 العربية नमस्ते 😀 👩\u{200d}💻";
    let (root, manifest) = publish(system_fallback::provider(), text);
    assert!(
        manifest.import_warnings.is_empty(),
        "{:?}",
        manifest.import_warnings
    );
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.path().join("font-resolution.json")).unwrap())
            .unwrap();
    assert!(report["system_runs"].as_u64().unwrap() >= 4);
    let entries = report["entries"].as_array().unwrap();
    assert!(entries.iter().all(|e| e["tier"] == "system"));
    // Inspect actual RTL positions/source clusters and color emoji through the same engine.
    let mut provider = CosmicSystemFallback;
    let arabic = provider
        .resolve_and_render(FallbackRequest {
            text: "العربية",
            size: 19.,
            style: Default::default(),
        })
        .unwrap();
    assert!(arabic.glyphs.iter().all(|g| !g.missing));
    // cosmic-text can retain logical glyph order; visual order is determined by x.
    let mut visual = arabic.glyphs.iter().collect::<Vec<_>>();
    visual.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert!(visual.windows(2).any(|g| g[0].start > g[1].start));
    let emoji = provider
        .resolve_and_render(FallbackRequest {
            text: "😀",
            size: 19.,
            style: Default::default(),
        })
        .unwrap();
    assert!(emoji.glyphs.iter().any(|g| g.rgba.is_some()));
    if let Some(directory) = std::env::var_os("GJOA_EVIDENCE_DIR") {
        let directory = std::path::PathBuf::from(directory);
        let checkout = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .canonicalize()
            .unwrap();
        assert!(directory.is_absolute());
        std::fs::create_dir_all(&directory).unwrap();
        assert!(!directory.canonicalize().unwrap().starts_with(checkout));
        let page = publication::open_payload(root.path(), &manifest)
            .unwrap()
            .render_page(
                0,
                RenderRequest {
                    width: 1600,
                    height: 2240,
                },
            )
            .unwrap();
        image::save_buffer(
            directory.join("cosmic-system-fonts.png"),
            &page.rgba,
            page.width,
            page.height,
            image::ColorType::Rgba8,
        )
        .unwrap();
        std::fs::write(
            directory.join("font-resolution.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
}
