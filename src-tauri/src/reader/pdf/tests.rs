use super::*;
#[test]
fn crop_rotation_color_and_file_lifetime() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("geometry.pdf");
    let objects=[
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /CropBox [10 20 190 280] /Rotate 90 /Resources << >> /Contents 5 0 R >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] /Resources << >> /Contents 5 0 R >>".into(),
            {let stream="1 0 0 rg 30 40 60 60 re f\n";format!("<< /Length {} >>\nstream\n{stream}endstream",stream.len())},
        ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = vec![0];
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in &offsets[1..] {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        )
        .as_bytes(),
    );
    std::fs::write(&path, pdf).unwrap();
    let doc = PdfSourceDocument::open(&path).unwrap();
    assert_eq!(doc.page_count(), 2);
    let first = doc.page_info(0).unwrap();
    assert_eq!((first.width, first.height), (260, 180));
    let second = doc.page_info(1).unwrap();
    assert_eq!((second.width, second.height), (400, 200));
    let raster = doc
        .render_page(
            0,
            RenderRequest {
                width: 520,
                height: 360,
            },
        )
        .unwrap();
    assert_eq!(raster.rgba.len(), 520 * 360 * 4);
    assert!(
        raster
            .rgba
            .chunks_exact(4)
            .any(|p| p[0] > 240 && p[1] < 10 && p[2] < 10 && p[3] == 255)
    );
    assert!(
        doc.render_page(
            2,
            RenderRequest {
                width: 100,
                height: 100
            }
        )
        .is_err()
    );
    drop(doc);
    std::fs::rename(&path, temp.path().join("closed.pdf")).unwrap();
}

fn write_pdf(path: &Path, objects: &[String]) {
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = vec![0];
    for (i, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in &offsets[1..] {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        )
        .as_bytes(),
    );
    std::fs::write(path, bytes).unwrap();
}
fn stream(content: &str) -> String {
    format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len() + 1
    )
}
fn paper_fixture(path: &Path) {
    let text = "0 0 0 rg BT /F1 18 Tf 30 250 Td (Readable PDF) Tj ET 20 20 30 30 re f";
    let contents = [
        text.to_owned(),
        format!("1 1 1 rg 0 0 200 300 re f {text}"),
        "q 200 0 0 300 0 0 cm /Im1 Do Q".into(),
        format!("{text} 1 0 0 rg 100 100 40 40 re f"),
    ];
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R 6 0 R] /Count 4 >>".into(),
    ];
    for index in 0..4 {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 7 0 R >> /XObject << /Im1 12 0 R >> >> /Contents {} 0 R >>",8+index));
    }
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    objects.extend(contents.iter().map(|s| stream(s)));
    // A deliberately grayscale raster: pixel color inspection alone must never classify a scan as paper.
    objects.push("<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length 13 >>\nstream\nFFFFFF000000>\nendstream".into());
    write_pdf(path, &objects);
}
#[test]
fn paper_modes_preserve_geometry_and_images_and_handle_explicit_white_backgrounds() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("paper.pdf");
    paper_fixture(&path);
    let source = std::fs::read(&path).unwrap();
    let doc = PdfSourceDocument::open(&path).unwrap();
    assert!(doc.supports_page_appearance());
    let request = RenderRequest {
        width: 400,
        height: 600,
    };
    for index in [0, 1] {
        let original = doc.render_page(index, request).unwrap();
        assert_eq!(&original.rgba[..4], &[255; 4]);
        assert!(original.rgba.chunks_exact(4).any(|p| p[..3] == [0; 3]));
        for appearance in [
            PageAppearance::Sepia,
            PageAppearance::Night,
            PageAppearance::Custom([180, 220, 240]),
            PageAppearance::Custom([8, 16, 24]),
        ] {
            let page = doc
                .render_with_appearance(index, request, appearance)
                .unwrap();
            let (paper, ink) = appearance.palette();
            assert_eq!(&page.rgba[..3], paper.as_slice());
            assert!(page.rgba.chunks_exact(4).any(|p| p[..3] == ink));
            assert!(page.rgba.chunks_exact(4).all(|p| p[3] == 255));
            assert_eq!((page.width, page.height), (400, 600));
        }
        assert_eq!(original.rgba, doc.render_page(index, request).unwrap().rgba);
    }
    let scan = doc.render_page(2, request).unwrap().rgba;
    for appearance in [
        PageAppearance::Sepia,
        PageAppearance::Night,
        PageAppearance::Custom([8, 16, 24]),
    ] {
        assert_eq!(
            scan,
            doc.render_with_appearance(2, request, appearance)
                .unwrap()
                .rgba
        );
    }
    let color = doc.render_page(3, request).unwrap().rgba;
    let sepia = doc
        .render_with_appearance(3, request, PageAppearance::Sepia)
        .unwrap()
        .rgba;
    assert_eq!(&sepia[..3], PageAppearance::Sepia.palette().0.as_slice());
    assert_eq!(
        color
            .chunks_exact(4)
            .filter(|p| p[..3] == [255, 0, 0])
            .count(),
        sepia
            .chunks_exact(4)
            .filter(|p| p[..3] == [255, 0, 0])
            .count()
    );
    assert_eq!(
        color,
        doc.render_with_appearance(3, request, PageAppearance::Night)
            .unwrap()
            .rgba
    );
    assert_eq!(source, std::fs::read(&path).unwrap());
    // No file handles or later path reads are needed after the owned PDF bytes are loaded.
    std::fs::rename(&path, root.path().join("moved.pdf")).unwrap();
    assert_eq!(color, doc.render_page(3, request).unwrap().rgba);
}
#[test]
fn invalid_pdf_does_not_break_next_open_and_raster_limits_are_enforced() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("broken.pdf");
    std::fs::write(&path, b"%PDF-broken").unwrap();
    assert!(PdfSourceDocument::open(&path).is_err());
    paper_fixture(&path);
    let doc = PdfSourceDocument::open(&path).unwrap();
    for request in [
        RenderRequest {
            width: 8193,
            height: 1,
        },
        RenderRequest {
            width: 8192,
            height: 8192,
        },
        RenderRequest {
            width: 0,
            height: 1,
        },
    ] {
        assert!(doc.render_page(0, request).is_err());
    }
    assert_eq!(
        doc.render_page(
            0,
            RenderRequest {
                width: 200,
                height: 300
            }
        )
        .unwrap()
        .rgba
        .len(),
        200 * 300 * 4
    );
}
#[cfg(feature = "pdfium-experiments")]
#[test]
fn page_geometry_matches_the_previous_pdfium_backend() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("geometry.pdf");
    let boxes = [
        "/MediaBox [0 0 200 300] /CropBox [10 20 190 280] /Rotate 90",
        "/MediaBox [-10 -20 400.4 600.8] /CropBox [1 2 300.5 500.5] /Rotate 270",
        "/MediaBox [0 0 200 300] /UserUnit 2",
        "/MediaBox [0 0 200 300] /CropBox [-20 -20 250 350]",
        "/MediaBox [0 0 200 300] /Rotate 180",
    ];
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R 6 0 R 7 0 R] /Count 5 >>".into(),
    ];
    for b in boxes {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R {b} /Resources << >> >>"
        ));
    }
    write_pdf(&path, &objects);
    let new = PdfSourceDocument::open(&path).unwrap();
    let old = pdfium_worker::PdfSourceDocument::open(&path).unwrap();
    for index in 0..5 {
        let a = new.page_info(index).unwrap();
        let b = old.page_info(index).unwrap();
        assert_eq!(
            (a.width, a.height, a.dpi),
            (b.width, b.height, b.dpi),
            "page {index}"
        );
    }
}

#[test]
fn type3_glyph_images_are_not_treated_as_recolorable_text() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("type3.pdf");
    for (pixels, size, origin) in [
        ("FFFFFF000000>", 30, "30 200"),
        ("FFFFFFFFFFFF>", 300, "0 0"),
    ] {
        write_pdf(&path,&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 4 0 R >> >> /Contents 6 0 R >>".into(),
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A 5 0 R >> /Encoding << /Type /Encoding /Differences [65 /A] >> /FirstChar 65 /LastChar 65 /Widths [1000] /Resources << /XObject << /Im1 7 0 R >> >> >>".into(),
        stream("1000 0 d0 q 1000 0 0 1000 0 0 cm /Im1 Do Q"),
        stream(&format!("BT /F1 {size} Tf {origin} Td (A) Tj ET")),
        format!("<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length 13 >>\nstream\n{pixels}\nendstream"),
    ]);
        let doc = PdfSourceDocument::open(&path).unwrap();
        let request = RenderRequest {
            width: 400,
            height: 600,
        };
        let original = doc.render_page(0, request).unwrap().rgba;
        if size == 30 {
            assert!(original.chunks_exact(4).any(|p| p[..3] == [0; 3]));
        }
        let night = doc
            .render_with_appearance(0, request, PageAppearance::Night)
            .unwrap()
            .rgba;
        assert!(
            original == night,
            "Type3 raster glyphs must retain their source colors"
        );
    }
}

fn image_paper_fixture(path: &Path, background: &str, pixels: &str, extra: &str) {
    let content = format!(
        "{background} q 40 0 0 30 80 150 cm /Art Do Q 0 0 0 rg BT /F1 18 Tf 30 250 Td (Keep text) Tj ET"
    );
    write_pdf(path,&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 4 0 R >> /XObject << /Bg 6 0 R /Art 7 0 R >> /ExtGState << /Half << /ca 0.5 /CA 0.5 >> >> >> /Contents 5 0 R >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        stream(&content),
        format!("<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} {extra} >>\nstream\n{pixels}\nendstream",pixels.len()),
        "<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length 13 >>\nstream\n231F20FF0000>\nendstream".into(),
        "<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length 5 >>\nstream\n8080>\nendstream".into(),
    ]);
}
#[test]
fn white_page_image_changes_only_the_paper_for_light_and_dark_colors() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("image-paper.pdf");
    image_paper_fixture(&path, "q 200 0 0 300 0 0 cm /Bg Do Q", "FFFFFFFFFFFF>", "");
    let bytes = std::fs::read(&path).unwrap();
    let doc = PdfSourceDocument::open(&path).unwrap();
    let request = RenderRequest {
        width: 400,
        height: 600,
    };
    let original = doc.render_page(0, request).unwrap().rgba;
    let colors = [[35, 31, 32], [255, 0, 0], [0, 0, 0]];
    for color in colors {
        assert!(original.chunks_exact(4).filter(|p| p[..3] == color).count() > 10);
    }
    for paper in [[203, 220, 195], [24, 32, 56]] {
        let actual = doc
            .render_with_appearance(0, request, PageAppearance::Custom(paper))
            .unwrap()
            .rgba;
        assert_eq!(&actual[..3], paper.as_slice());
        for color in colors {
            assert_eq!(
                original.chunks_exact(4).filter(|p| p[..3] == color).count(),
                actual.chunks_exact(4).filter(|p| p[..3] == color).count(),
                "foreground color {color:?}"
            );
        }
        assert!(actual.chunks_exact(4).all(|p| p[3] == 255));
    }
    assert!(original == doc.render_page(0, request).unwrap().rgba);
    assert_eq!(bytes, std::fs::read(path).unwrap());
}
#[test]
fn ordinary_near_white_masked_clipped_and_overlaid_images_are_preserved() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("keep-images.pdf");
    let cases = [
        ("q 200 0 0 300 0 0 cm /Bg Do Q", "FEFEFEFFFFFF>", ""),
        ("q 200 0 0 300 0 0 cm /Bg Do Q", "FFFFFF000000>", ""),
        ("q 100 0 0 150 0 0 cm /Bg Do Q", "FFFFFFFFFFFF>", ""),
        (
            "q 0 0 100 150 re W n 200 0 0 300 0 0 cm /Bg Do Q",
            "FFFFFFFFFFFF>",
            "",
        ),
        (
            "q /Half gs 200 0 0 300 0 0 cm /Bg Do Q",
            "FFFFFFFFFFFF>",
            "",
        ),
        (
            "q 200 0 0 300 0 0 cm /Bg Do Q",
            "FFFFFFFFFFFF>",
            "/SMask 8 0 R",
        ),
    ];
    for (index, (content, pixels, extra)) in cases.iter().enumerate() {
        image_paper_fixture(&path, content, pixels, extra);
        let doc = PdfSourceDocument::open(&path).unwrap();
        let request = RenderRequest {
            width: 400,
            height: 600,
        };
        let original = doc.render_page(0, request).unwrap().rgba;
        let actual = doc
            .render_with_appearance(0, request, PageAppearance::Custom([24, 32, 56]))
            .unwrap()
            .rgba;
        assert!(
            original == actual,
            "ineligible image case {index} was modified"
        );
    }
}

#[test]
fn white_page_image_keeps_earlier_paint_occluded() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("occlusion.pdf");
    image_paper_fixture(
        &path,
        "0 1 0 rg 0 0 200 300 re f q 200 0 0 300 0 0 cm /Bg Do Q",
        "FFFFFFFFFFFF>",
        "",
    );
    let doc = PdfSourceDocument::open(&path).unwrap();
    let request = RenderRequest {
        width: 400,
        height: 600,
    };
    let paper = [203, 220, 195];
    let actual = doc
        .render_with_appearance(0, request, PageAppearance::Custom(paper))
        .unwrap()
        .rgba;
    assert_eq!(&actual[..3], paper.as_slice());
    assert!(
        !actual.chunks_exact(4).any(|p| p[..3] == [0, 255, 0]),
        "Earlier paint was exposed by replacing the paper"
    );
    assert!(
        actual.chunks_exact(4).any(|p| p[..3] == [255, 0, 0]),
        "Later artwork was lost"
    );
}
