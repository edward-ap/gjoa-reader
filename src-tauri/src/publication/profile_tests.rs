use super::{profile::*, *};
use crate::{
    library::Library,
    reader::{document::RenderRequest, registry::FormatRegistry},
};
use std::io::Write;

fn phone(size: u32) -> PublishingProfile {
    PublishingProfile {
        form_factor: FormFactor::Phone,
        width: 360,
        height: 720,
        font_size: size,
    }
}
fn xml() -> String {
    use base64::Engine;
    let mut png = std::io::Cursor::new(vec![]);
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        200,
        300,
        image::Rgb([180, 40, 90]),
    ))
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let image = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
    let text = "A saved book has stable pages, readable letters and illustrations placed between paragraphs. ";
    format!(
        r##"<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink"><description><title-info><book-title>Publishing choices</book-title></title-info></description><body><section><title><p>Chapter one</p></title><p>First reference<a l:href="#n" type="note">[1]</a> with its note.</p><image l:href="#pic"/>{}</section></body><body name="notes"><section id="n"><title><p>1</p></title><p>A short note begins beside its reference.</p></section></body><binary id="pic" content-type="image/png">{image}</binary></FictionBook>"##,
        (0..18)
            .map(|_| format!("<p>{}</p>", text.repeat(3)))
            .collect::<String>()
    )
}

#[test]
fn profile_validation_scope_restoration_and_thread_isolation() {
    assert!(PublishingProfile::default().validate().is_ok());
    for invalid in [
        PublishingProfile {
            width: 1,
            ..phone(19)
        },
        phone(0),
        phone(31),
        PublishingProfile {
            width: 800,
            ..phone(19)
        },
    ] {
        assert!(invalid.validate().is_err());
    }
    let outer = current();
    with(phone(25), || {
        assert_eq!(current(), phone(25));
        std::thread::spawn(|| assert_eq!(current(), PublishingProfile::default()))
            .join()
            .unwrap();
        let _ = std::panic::catch_unwind(|| {
            with(PublishingProfile::default(), || panic!("restore on unwind"))
        });
        assert_eq!(current(), phone(25));
    });
    assert_eq!(current(), outer);
}

#[test]
fn phone_profiles_repaginate_center_images_keep_notes_and_reopen_without_current_preferences() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("proof.fb2");
    let xml = xml();
    std::fs::write(&input, &xml).unwrap();
    let source = crate::library::store::hash_reader(xml.as_bytes()).unwrap();
    let registry = FormatRegistry::default();
    let handler = registry.detect(&input).unwrap();
    let profiles = [
        PublishingProfile::default(),
        phone(19),
        phone(30),
        PublishingProfile {
            form_factor: FormFactor::Tablet,
            width: 640,
            height: 896,
            font_size: 22,
        },
        PublishingProfile {
            form_factor: FormFactor::Custom,
            width: 460,
            height: 760,
            font_size: 24,
        },
    ];
    let mut ids = std::collections::HashSet::new();
    let mut counts = vec![];
    for profile in profiles {
        let prepared =
            prepare_named_with_profile(&source, handler, &input, temp.path(), "proof.fb2", profile)
                .unwrap();
        let manifest = &prepared.manifest;
        let root = prepared.directory.as_ref().unwrap().path();
        assert_eq!(manifest.publishing_profile, Some(profile));
        assert!(ids.insert(manifest.edition_id.clone()));
        assert_eq!(manifest.edition_id, identity_manifest(manifest));
        let doc = open_payload(root, manifest).unwrap();
        counts.push(doc.page_count());
        let request = RenderRequest {
            width: profile.width,
            height: profile.height,
        };
        let before = doc.render_page(0, request).unwrap().rgba;
        let after = with(phone(14), || {
            open_payload(root, manifest)
                .unwrap()
                .render_page(0, request)
                .unwrap()
                .rgba
        });
        assert_eq!(before, after, "opening must use saved choices");
        let model: model::Publication =
            serde_json::from_slice(&std::fs::read(root.join("publication.json")).unwrap()).unwrap();
        let reference = &model.note_references[0];
        let note_start = match &model.notes[0].blocks[1] {
            model::Block::Paragraph { start, .. } => *start,
            _ => panic!("note paragraph"),
        };
        let mut ref_page = None;
        let mut note_page = None;
        let mut images = 0;
        for (index, file) in manifest.page_files.iter().enumerate() {
            assert_eq!(
                (
                    doc.page_info(index).unwrap().width,
                    doc.page_info(index).unwrap().height
                ),
                (profile.width, profile.height)
            );
            let page = storage::read_layout(root, file, manifest.storage_version).unwrap();
            for item in &page.items {
                if let typography::Item::GlyphRun { glyphs, .. } = item {
                    if glyphs
                        .iter()
                        .any(|g| g.3 < reference.end && g.4 > reference.start)
                    {
                        ref_page.get_or_insert(index);
                    }
                    if glyphs.iter().any(|g| g.3 <= note_start && g.4 > note_start) {
                        note_page.get_or_insert(index);
                    }
                }
                if let typography::Item::Image { bounds, .. } = item {
                    images += 1;
                    if profile.form_factor == FormFactor::Phone {
                        assert!(
                            (bounds[0] + bounds[2] / 2. - profile.layout_width() / 2.).abs() < 1.
                        );
                        assert!(!page.items.iter().any(|other|matches!(other,typography::Item::GlyphRun{bounds:b,..} if b[1]+b[3]>bounds[1]+0.5 && b[1]<bounds[1]+bounds[3]-0.5)),"phone text must not wrap beside an image");
                    }
                }
            }
        }
        assert_eq!(images, 1);
        assert!(ref_page.is_some());
        assert_eq!(ref_page, note_page);
    }
    assert!(counts[1] > counts[0], "narrow pages must recompose text");
    assert!(
        counts[2] > counts[1],
        "larger text must reduce page capacity"
    );
}

#[test]
fn library_keeps_existing_editions_and_applies_profile_to_new_epub_imports() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("one.epub");
    let write_epub = |path: &Path, title: &str| {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in [
            ("mimetype", "application/epub+zip".into()),
            (
                "META-INF/container.xml",
                r#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#
                    .into(),
            ),
            (
                "book.opf",
                format!(
                    r#"<package><metadata><title>{title}</title></metadata><manifest><item id="c" href="c.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#
                ),
            ),
            (
                "c.xhtml",
                format!(
                    "<html><body><p>{}</p></body></html>",
                    "Stable imported pages. ".repeat(200)
                ),
            ),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    };
    write_epub(&path, "One");
    let mut library = Library::new(&temp.path().join("library")).unwrap();
    library.publishing_profile = phone(24);
    let one = library.import_path(&path, None).unwrap();
    let manifest_path = library
        .root
        .join(crate::library::edition::manifest_relative(&one.item.edition_id).unwrap());
    let bytes = std::fs::read(&manifest_path).unwrap();
    let manifest: crate::library::edition::Manifest = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(manifest.publishing_profile, Some(phone(24)));
    library.publishing_profile = PublishingProfile::default();
    let duplicate = library.import_path(&path, None).unwrap();
    assert!(duplicate.duplicate);
    assert_eq!(duplicate.item.edition_id, one.item.edition_id);
    assert_eq!(bytes, std::fs::read(manifest_path).unwrap());
    let second = temp.path().join("two.epub");
    write_epub(&second, "Two");
    let two = library.import_path(&second, None).unwrap();
    let manifest: crate::library::edition::Manifest = serde_json::from_slice(
        &std::fs::read(
            library
                .root
                .join(crate::library::edition::manifest_relative(&two.item.edition_id).unwrap()),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        manifest.publishing_profile,
        Some(PublishingProfile::default())
    );
}

#[test]
fn narrow_legacy_table_composition_keeps_long_note_continuations_inside_the_page() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("table-notes.fb2");
    let xml = xml()
        .replace(
            "<image l:href=\"#pic\"/>",
            "<table><tr><td><p>Left cell</p></td><td><p>Right cell</p></td></tr></table>",
        )
        .replace(
            "A short note begins beside its reference.",
            &"A long footnote continues across pages. ".repeat(90),
        );
    std::fs::write(&input, &xml).unwrap();
    let registry = FormatRegistry::default();
    let source = crate::library::store::hash_reader(xml.as_bytes()).unwrap();
    let prepared = prepare_named_with_profile(
        &source,
        registry.detect(&input).unwrap(),
        &input,
        temp.path(),
        "table-notes.fb2",
        phone(30),
    )
    .unwrap();
    let manifest = &prepared.manifest;
    let root = prepared.directory.as_ref().unwrap().path();
    let model: model::Publication =
        serde_json::from_slice(&std::fs::read(root.join("publication.json")).unwrap()).unwrap();
    let reference = &model.note_references[0];
    let note_start = match &model.notes[0].blocks[1] {
        model::Block::Paragraph { start, .. } => *start,
        _ => panic!("note"),
    };
    let mut ref_page = None;
    let mut note_page = None;
    let mut note_pages = 0;
    let doc = open_payload(root, manifest).unwrap();
    for (index, file) in manifest.page_files.iter().enumerate() {
        let page = storage::read_layout(root, file, manifest.storage_version).unwrap();
        let mut has_note = false;
        for item in &page.items {
            if let typography::Item::GlyphRun { glyphs, bounds, .. } = item {
                assert!(bounds[0] >= -1. && bounds[0] + bounds[2] <= phone(30).layout_width() + 1.);
                assert!(
                    bounds[1] >= -1. && bounds[1] + bounds[3] <= phone(30).layout_height() + 1.
                );
                if glyphs
                    .iter()
                    .any(|g| g.3 < reference.end && g.4 > reference.start)
                {
                    ref_page.get_or_insert(index);
                }
                if glyphs.iter().any(|g| g.3 <= note_start && g.4 > note_start) {
                    note_page.get_or_insert(index);
                }
                has_note |= glyphs.iter().any(|g| g.3 >= note_start);
            }
        }
        if has_note {
            note_pages += 1;
        }
        doc.render_page(
            index,
            RenderRequest {
                width: 360,
                height: 720,
            },
        )
        .unwrap();
    }
    assert!(ref_page.is_some());
    assert_eq!(ref_page, note_page);
    assert!(note_pages > 1);
}
