use super::*;
use crate::{publication, reader::sources::Fb2FormatHandler};

fn fb2(body: &str, version: u32) -> (tempfile::TempDir, Publication, Manifest) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("proof.fb2");
    let xml = format!(
        r##"<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink"><description><title-info><book-title>Paragraph repair</book-title></title-info></description>{body}</FictionBook>"##
    );
    std::fs::write(&path, &xml).unwrap();
    let source = crate::library::store::hash_reader(xml.as_bytes()).unwrap();
    let mut manifest = publication::manifest(&source, &Fb2FormatHandler).unwrap();
    manifest.publisher_version = version;
    manifest.edition_id = publication::identity_manifest(&manifest);
    let model = publication::fb2::parse(&path, temp.path(), &mut manifest).unwrap();
    (temp, model, manifest)
}
fn paragraphs(model: &Publication) -> Vec<&str> {
    model
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph { start, end, .. } => Some(&model.text[*start..*end]),
            _ => None,
        })
        .collect()
}

#[test]
fn prose_rule_handles_case_quotes_and_all_sentence_endings_conservatively() {
    for (a, b) in [
        ("Накладная", "бороденка."),
        ("Ordinary prose,", "continued here."),
        ("Он сказал «накладная»", "«бороденка»."),
        ("Unfinished", "lowercase text"),
    ] {
        assert!(should_join(a, b, true), "{a:?} / {b:?}");
    }
    for (a, b) in [
        ("Finished.", "lowercase"),
        ("Finished!»", "lowercase"),
        ("Finished?", "lowercase"),
        ("Finished…", "lowercase"),
        ("Intro:", "lowercase"),
        ("Separate;", "lowercase"),
        ("unfinished", "Uppercase"),
        ("— Реплика", "продолжение"),
        ("Prose", "— реплика"),
        ("• list", "lowercase"),
        ("1. list", "lowercase"),
        ("漢字", "漢字"),
        ("unfinished", "123 text"),
        ("Ends -", "fragment"),
    ] {
        assert!(!should_join(a, b, true), "{a:?} / {b:?}");
    }
}

#[test]
fn fb2_repairs_chains_preserving_utf8_offsets_emphasis_notes_and_later_chapters() {
    let body = r##"<body><section><title><p>Chapter one</p></title><p>Накладная <emphasis>рыжая</emphasis></p><p>бороденка<a l:href="#n" type="note">[1]</a>, и ещё</p><p>хвост.</p></section><section><title><p>Chapter two</p></title><p>Another paragraph.</p></section></body><body name="notes"><section id="n"><title><p>1</p></title><p>Note without ending</p><p>lowercase note.</p></section></body>"##;
    let (_, old, old_manifest) = fb2(body, 29);
    let (temp, model, manifest) = fb2(body, 30);
    assert_eq!(model.text.len(), old.text.len());
    assert_eq!(model.blocks.len(), old.blocks.len() - 2);
    assert!(paragraphs(&model).contains(&"Накладная рыжая бороденка[1], и ещё хвост."));
    assert_eq!(
        serde_json::to_value(&model.note_references).unwrap(),
        serde_json::to_value(&old.note_references).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&model.notes).unwrap(),
        serde_json::to_value(&old.notes).unwrap()
    );
    let spans = |p: &Publication| {
        p.blocks
            .iter()
            .flat_map(|b| match b {
                Block::Paragraph { spans, .. } => spans.clone(),
                _ => vec![],
            })
            .filter(|s| s.style.italic || s.link.is_some())
            .map(|s| serde_json::to_value(s).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(spans(&model), spans(&old));
    for s in &model.structure {
        assert!(matches!(
            &model.blocks[s.block],
            Block::Paragraph {
                style: ParagraphKind::Heading,
                ..
            }
        ));
    }
    assert_ne!(manifest.edition_id, old_manifest.edition_id);
    assert_eq!(
        manifest.import_warnings,
        ["Rejoined 2 likely split prose paragraphs."]
    );
    let repairs: serde_json::Value =
        serde_json::from_slice(&std::fs::read(temp.path().join("paragraph-repairs.json")).unwrap())
            .unwrap();
    assert_eq!(repairs.as_array().unwrap().len(), 2);
    for r in repairs.as_array().unwrap() {
        let i = r["leftEnd"].as_u64().unwrap() as usize;
        assert_eq!(old.text.as_bytes()[i], b'\n');
        assert_eq!(model.text.as_bytes()[i], b' ');
    }
}

#[test]
fn fb2_preserves_sections_blank_lines_ids_poetry_quotes_tables_and_dialogue() {
    let body = r##"<body><section><p>Section ends unfinished</p></section><section><p>lowercase new section</p><empty-line/><p>another paragraph</p><p id="anchor">anchored paragraph</p><p>— Реплика без конца</p><p>продолжение отдельно.</p><poem><stanza><v>verse without ending</v><v>lowercase verse</v></stanza></poem><cite><p>quoted text</p><p>lowercase quote</p></cite><table><tr><td>cell without ending</td><td>lowercase cell</td></tr></table></section></body>"##;
    let (_, old, _) = fb2(body, 29);
    let (_, model, manifest) = fb2(body, 30);
    assert_eq!(
        serde_json::to_value(model).unwrap(),
        serde_json::to_value(old).unwrap()
    );
    assert!(
        !manifest
            .assets
            .iter()
            .any(|a| a.path == "paragraph-repairs.json")
    );
    assert!(manifest.import_warnings.is_empty());
}

#[test]
fn epub_repairs_sibling_prose_but_keeps_lists_notes_br_and_container_boundaries() {
    use std::io::Write;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("proof.epub");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (name, text) in [
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#,
        ),
        (
            "book.opf",
            r#"<package><metadata><title>Repair proof</title></metadata><manifest><item id="c" href="c.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#,
        ),
        (
            "c.xhtml",
            r#"<html><body><h1>Chapter</h1><p>Ordinary <em>unfinished</em></p><p>continuation.</p><div><p>Separate container</p></div><div><p>lowercase container.</p></div><ul><li>list without ending</li><li>lowercase list</li></ul><aside><div><p>note without ending</p><p>lowercase note.</p></div></aside><section role="doc-endnotes"><p>endnote without ending</p><p>lowercase endnote.</p></section><p>Explicit break<br/>lowercase line.</p><p>Other prose.</p><p id="anchor">Anchored prose</p><p id="keep">lowercase anchored.</p></body></html>"#,
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let registry = crate::reader::registry::FormatRegistry::default();
    let source = crate::library::store::hash_reader(std::fs::File::open(&path).unwrap()).unwrap();
    let mut manifest = publication::manifest(&source, registry.detect(&path).unwrap()).unwrap();
    publication::epub::publish(&path, temp.path(), &mut manifest).unwrap();
    let model: Publication =
        serde_json::from_slice(&std::fs::read(temp.path().join("publication.json")).unwrap())
            .unwrap();
    let paragraphs = paragraphs(&model);
    assert!(paragraphs.contains(&"Ordinary unfinished continuation."));
    for text in [
        "Separate container",
        "lowercase container.",
        "note without ending",
        "lowercase note.",
        "endnote without ending",
        "lowercase endnote.",
        "Explicit break",
        "lowercase line.",
        "Anchored prose",
        "lowercase anchored.",
    ] {
        assert!(paragraphs.contains(&text), "{text}");
    }
    assert_eq!(
        manifest.import_warnings,
        ["Rejoined 1 likely split prose paragraphs."]
    );
}

#[test]
#[ignore = "user-authorized single FB2: set GJOA_PROSE_PROOF_SOURCE and GJOA_PROSE_PROOF_OUTPUT"]
fn external_prose_proof() {
    let path =
        std::path::PathBuf::from(std::env::var_os("GJOA_PROSE_PROOF_SOURCE").expect("source"));
    let output =
        std::path::PathBuf::from(std::env::var_os("GJOA_PROSE_PROOF_OUTPUT").expect("output"));
    assert!(output.is_absolute());
    assert!(
        !output.starts_with(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
        )
    );
    std::fs::create_dir_all(&output).unwrap();
    let source = crate::library::store::hash_reader(std::fs::File::open(&path).unwrap()).unwrap();
    let mut manifest = publication::manifest(&source, &Fb2FormatHandler).unwrap();
    publication::fb2::publish(&path, &output, &mut manifest).unwrap();
    manifest.page_count = manifest.pages.len();
    manifest.edition_id = publication::identity_manifest(&manifest);
    std::fs::write(
        output.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let model: Publication =
        serde_json::from_slice(&std::fs::read(output.join("publication.json")).unwrap()).unwrap();
    assert!(
        paragraphs(&model)
            .iter()
            .any(|p| p.contains("накладная бороденка."))
    );
    assert!(!paragraphs(&model).contains(&"бороденка."));
    assert!(
        paragraphs(&model)
            .iter()
            .any(|p| p.contains("подобное высказывание меня бы озадачило."))
    );
    assert!(
        !paragraphs(&model)
            .iter()
            .any(|p| p.starts_with("озадачило."))
    );
    let target = model.text.find("меня бы озадачило.").unwrap() + "меня бы ".len();
    let mut target_page = None;
    for (index, file) in manifest.page_files.iter().enumerate() {
        let page: publication::typography::PageLayout =
            serde_json::from_slice(&std::fs::read(output.join(&file.path)).unwrap()).unwrap();
        if page.items.iter().any(|item|matches!(item,publication::typography::Item::GlyphRun {source_start,source_end,..} if *source_start<=target && *source_end>target)) {target_page=Some(index);break;}
    }
    let index = target_page.expect("target word rendered");
    let doc = publication::open_payload(&output, &manifest).unwrap();
    let page = doc.page_info(index).unwrap();
    let raster = doc
        .render_page(
            index,
            crate::reader::document::RenderRequest {
                width: page.width,
                height: page.height,
            },
        )
        .unwrap();
    image::RgbaImage::from_raw(raster.width, raster.height, raster.rgba)
        .unwrap()
        .save(output.join("dialogue-continuation-proof.png"))
        .unwrap();
    eprintln!("target page={}", index + 1);
    eprintln!(
        "prose proof: pages={}, warnings={:?}",
        manifest.page_count, manifest.import_warnings
    );
}

#[test]
fn cached_repair_notices_are_silent_but_real_import_warnings_remain() {
    let (temp, _, _) = fb2(
        "<body><section><p>Unfinished prose</p><p>continues here.</p></section></body>",
        30,
    );
    let mut library = crate::library::Library::new(&temp.path().join("library")).unwrap();
    let result = library
        .import_path(&temp.path().join("proof.fb2"), None)
        .unwrap();
    assert!(
        result.warnings.is_empty(),
        "fresh import must not present repair notices"
    );
    assert!(library.import_warnings(result.item.id).unwrap().is_empty());
    let path = library
        .root
        .join(crate::library::edition::manifest_relative(&result.item.edition_id).unwrap());
    let mut manifest: Manifest = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest.import_warnings = vec![
        "Rejoined 5 likely split prose paragraphs.".into(),
        "Duplicate image ID cover.jpg".into(),
    ];
    let saved = serde_json::to_vec_pretty(&manifest).unwrap();
    std::fs::write(&path, &saved).unwrap();
    assert_eq!(
        library.import_warnings(result.item.id).unwrap(),
        ["Duplicate image ID cover.jpg"]
    );
    let duplicate = library
        .import_path(&temp.path().join("proof.fb2"), None)
        .unwrap();
    assert!(duplicate.duplicate);
    assert_eq!(duplicate.warnings, ["Duplicate image ID cover.jpg"]);
    assert_eq!(
        std::fs::read(path).unwrap(),
        saved,
        "reading warnings must not rewrite an immutable edition"
    );
}

#[test]
fn fb2_repairs_unfinished_later_sentence_after_dialogue_marker() {
    let body = "<body><section><p>– Всё равно не понимаю.</p><p>– Дживс сказал, всё упирается в психологию. Было время, когда подобное высказывание меня бы</p><p>озадачило. Но потом я привык.</p><p>– Другая реплика</p><p>отдельный фрагмент.</p></section></body>";
    let (_, old, _) = fb2(body, 30);
    let (_, model, manifest) = fb2(body, 31);
    assert!(paragraphs(&old).contains(&"озадачило. Но потом я привык."));
    assert_eq!(model.text.len(), old.text.len());
    assert_eq!(
        paragraphs(&model),
        [
            "– Всё равно не понимаю.",
            "– Дживс сказал, всё упирается в психологию. Было время, когда подобное высказывание меня бы озадачило. Но потом я привык.",
            "– Другая реплика",
            "отдельный фрагмент.",
        ]
    );
    assert_eq!(
        manifest.import_warnings,
        ["Rejoined 1 likely split prose paragraphs."]
    );
    for marker in ['-', '–', '—'] {
        let left = format!("{marker} Finished. The rest would");
        assert!(should_join(&left, "continue here.", true));
        assert!(!should_join(&left, "— another speaker.", true));
        assert!(!should_join(&left, "A new paragraph.", true));
        assert!(!should_join(&format!("{left}."), "continue here.", true));
        assert!(!should_join(
            &format!("{marker} Item. An entry"),
            "continues.",
            true
        ));
    }
}
