use super::*;

/// Behind a table the writer ends the body with an empty paragraph (Word wants one).
fn strip_trailing_empty(mut d: Document) -> Document {
    while matches!(d.blocks.last(), Some(Block::Para(p)) if p.text().is_empty()) {
        d.blocks.pop();
    }
    d
}

/// `Auto` direction resolves at write time (a right-to-left paragraph is stored as
/// `<w:bidi/>`), so the round trip cannot tell `Auto` from the resolved direction.
fn resolved(mut d: Document) -> Document {
    for b in &mut d.blocks {
        if let Block::Para(p) = b {
            p.dir = if p.rtl() { Dir::Rtl } else { Dir::Ltr };
        }
    }
    d
}

#[test]
fn docx_hin_und_zurueck() {
    let md = "# Angebot\n\nSehr geehrte **Damen** und *Herren*,\n\n## Positionen\n- Beratung\n- Umsetzung\n1. Start\n2. Ende\n\n> Zitat & <Test>\n\nمرحبا بكم في KM Code Craft\n\n| Pos | Preis |\n|---|---|\n| A | 10 |\n";
    let d = Document::from_markdown(md);
    let bytes = write(&d).unwrap();
    let back = read(&bytes).unwrap();
    assert_eq!(resolved(strip_trailing_empty(back)), resolved(d));
    assert!(
        String::from_utf8_lossy(&read_zip_entry(&bytes, "word/document.xml").unwrap())
            .contains("<w:bidi/>")
    );
}

/// Every save put one more empty paragraph at the end, which was there when the document was opened
/// again. Behind a table there is one, and it stays one.
#[test]
fn a_document_does_not_grow_with_every_save() {
    let table = "| A | B |\n|---|---|\n| 1 | 2 |\n";
    for (text, behind) in [("one\n\ntwo\n", 0), (table, 1)] {
        let mut d = Document::from_markdown(text);
        let blocks = d.blocks.len() + behind;
        for _ in 0..3 {
            d = read(&write(&d).unwrap()).unwrap();
            assert_eq!(d.blocks.len(), blocks, "{text}");
        }
    }
}

#[test]
fn run_and_para_formatting_round_trips() {
    let mut d = Document::default();
    let mut run = Run::plain("سلام");
    run.bold = true;
    run.strike = true;
    run.size_pt = Some(18.0);
    run.color = Some("1F2937".into());
    run.highlight = Some("FFF000".into());
    let mut p = Para::new(Style::Normal, "");
    p.runs = vec![run];
    p.dir = Dir::Rtl;
    p.line_spacing = Some(1.5);
    p.indent_pt = Some(36.0);
    d.blocks.push(Block::Para(p));

    let bytes = write(&d).unwrap();
    let back = read(&bytes).unwrap();
    assert_eq!(back.blocks.len(), 1);
    let Some(Block::Para(q)) = back.blocks.first() else {
        panic!("expected a paragraph");
    };
    assert_eq!(q.dir, Dir::Rtl);
    assert!(q.rtl());
    assert_eq!(q.line_spacing, Some(1.5));
    assert_eq!(q.indent_pt, Some(36.0));
    let r = &q.runs[0];
    assert!(r.strike);
    assert_eq!(r.size_pt, Some(18.0));
    assert_eq!(r.color.as_deref(), Some("1F2937"));
    assert_eq!(r.highlight.as_deref(), Some("FFF000"));
}

#[test]
fn pictures_round_trip() {
    let png: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0, 0, 0, 0];
    let mut d = Document::default();
    d.blocks
        .push(Block::Para(Para::new(Style::Normal, "A picture")));
    d.blocks.push(Block::Picture(Picture {
        bytes: png.clone(),
        name: "image1.png".into(),
        width_pt: Some(100.0),
        height_pt: Some(50.0),
    }));
    let bytes = write(&d).unwrap();
    let back = read(&bytes).unwrap();
    assert_eq!(back.blocks.len(), 2);
    let pic = back.blocks.iter().find_map(|b| match b {
        Block::Picture(p) => Some(p),
        _ => None,
    });
    let pic = pic.expect("picture round-trips");
    assert_eq!(pic.bytes, png);
    assert_eq!(pic.name, "image1.png");
    assert!((pic.width_pt.unwrap() - 100.0).abs() < 0.1);
    assert!((pic.height_pt.unwrap() - 50.0).abs() < 0.1);
}

/// A document with one paragraph and these pictures (name, bytes).
fn with_pictures(pictures: &[(&str, &[u8])]) -> Document {
    let mut d = Document::default();
    d.blocks.push(Block::Para(Para::new(Style::Normal, "x")));
    for (name, bytes) in pictures {
        d.blocks.push(Block::Picture(Picture {
            bytes: bytes.to_vec(),
            name: (*name).into(),
            width_pt: Some(10.0),
            height_pt: Some(10.0),
        }));
    }
    d
}

fn pictures(d: &Document) -> Vec<(String, Vec<u8>)> {
    let pictures = d.blocks.iter().filter_map(|b| match b {
        Block::Picture(p) => Some((p.name.clone(), p.bytes.clone())),
        _ => None,
    });
    pictures.collect()
}

/// Two pictures of the same name (put in after another one was taken out, or one logo shown
/// twice), and names a package cannot carry: the file is written, and every picture is back.
#[test]
fn pictures_never_share_a_name() {
    let d = with_pictures(&[
        ("image2.png", b"one"),
        ("image2.png", b"two"),
        ("IMAGE2.PNG", b"three"),
        ("mein bild & <x>.jpg", b"four"),
        ("\u{0635}\u{0648}\u{0631}\u{0629}.gif", b"five"),
        ("", b"six"),
        ("../../x.png", b"seven"),
        ("image2.png", b"one"),
    ]);
    let bytes = write(&d).unwrap();
    let back = pictures(&read(&bytes).unwrap());
    let carried: Vec<_> = back.iter().map(|(_, bytes)| bytes.as_slice()).collect();
    let wanted: [&[u8]; 8] = [
        b"one", b"two", b"three", b"four", b"five", b"six", b"seven", b"one",
    ];
    assert_eq!(carried, wanted);
    assert_eq!(back[0].0, "image2.png");
    // the picture shown twice is in the file once
    let package = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let parts = package.file_names().flatten();
    assert_eq!(parts.filter(|n| n.contains("media/")).count(), 7);
    // and a second save changes nothing any more
    assert_eq!(pictures(&read(&write(&d).unwrap()).unwrap()), back);
}

/// The package says of every picture what it is: Word refuses a drawing announced as a PNG.
#[test]
fn a_picture_is_announced_as_what_it_is() {
    let d = with_pictures(&[
        ("a.wmf", b"1"),
        ("b.EMF", b"2"),
        ("c.jpeg", b"3"),
        ("d.png", b"4"),
        ("e.tiff", b"5"),
    ]);
    let types = read_zip_entry(&write(&d).unwrap(), "[Content_Types].xml").unwrap();
    let types = String::from_utf8(types).unwrap();
    for (name, mime) in [
        ("a.wmf", "image/x-wmf"),
        ("b.EMF", "image/x-emf"),
        ("c.jpeg", "image/jpeg"),
        ("d.png", "image/png"),
        ("e.tiff", "image/tiff"),
    ] {
        let said = format!(r#"PartName="/word/media/{name}" ContentType="{mime}""#);
        assert!(types.contains(&said), "{name}: {types}");
    }
}

/// A document whose body is `body`, as another program may have written it.
fn foreign(body: &str) -> Vec<u8> {
    let xml = format!(
        r#"<w:document xmlns:w="w" xmlns:m="m" xmlns:a="a"><w:body>{body}</w:body></w:document>"#
    );
    zip_write(&[("word/document.xml", xml.as_bytes())]).unwrap()
}

#[test]
fn hyphens_kept_as_elements_are_letters_of_the_text() {
    let run = "<w:t>E</w:t><w:noBreakHyphen/><w:t>Mail, Zu</w:t><w:softHyphen/><w:t>cker</w:t>";
    let d = read(&foreign(&format!("<w:p><w:r>{run}</w:r></w:p>"))).unwrap();
    let text: Vec<_> = d.paras().map(Para::text).collect();
    assert_eq!(text, ["E\u{2011}Mail, Zu\u{ad}cker"]);
}

/// Every part the model has no place for is named; what Word writes without a meaning is not.
#[test]
fn each_part_that_gets_lost_has_its_own_name() {
    let run = |props: &str| format!("<w:p><w:r><w:rPr>{props}</w:rPr><w:t>x</w:t></w:r></w:p>");
    for (body, lost) in [
        ("<w:p><m:oMath><m:r/></m:oMath></w:p>".to_owned(), "math"),
        (run(r#"<w:vertAlign w:val="superscript"/>"#), "raised"),
        (run(r#"<w:rFonts w:ascii="Amiri"/>"#), "fonts"),
        (run("<w:vanish/>"), "hidden_text"),
        (run(r#"<w:bdr w:val="single"/>"#), "borders"),
        ("<w:p><w:r><w:sym/></w:r></w:p>".to_owned(), "symbols"),
        (
            r#"<w:p><a:srcRect l="2500"/></w:p>"#.to_owned(),
            "picture_crop",
        ),
        ("<w:sdt><w:p/></w:sdt>".to_owned(), "fields"),
    ] {
        assert_eq!(lossy_features(&foreign(&body)), [lost], "{body}");
        assert!(FEATURES.contains(&lost));
    }
    for body in [
        run(r#"<w:vertAlign w:val="baseline"/><w:vanish w:val="0"/>"#),
        run(r#"<w:rFonts w:hint="eastAsia"/>"#),
        run(r#"<w:rFonts w:ascii="Calibri"/>"#),
        r#"<w:p><a:srcRect/><a:srcRect l="0" r="0%"/></w:p>"#.to_owned(),
    ] {
        assert_eq!(lossy_features(&foreign(&body)), [""; 0], "{body}");
    }
}
