use super::*;
use crate::pdf::PdfDoc;

/// A PDF from object bodies (numbered from 1) with a classic cross-reference table.
pub(crate) fn classic(objects: &[&str]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let at = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f\r\n", objects.len() + 1);
    for o in offsets {
        x.push_str(&format!("{o:010} 00000 n\r\n"));
    }
    out.extend_from_slice(x.as_bytes());
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R /ID [<0011> <0011>] >>\nstartxref\n{at}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(trailer.as_bytes());
    out
}

/// The same with a cross-reference stream (uncompressed) as the last object.
fn streamed(objects: &[&str]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let at = out.len();
    offsets.push(at);
    let n = objects.len() + 2;
    let mut data = vec![0u8, 0, 0, 0, 0, 0xFF, 0xFF];
    for o in offsets {
        data.push(1);
        data.extend_from_slice(&(o as u32).to_be_bytes());
        data.extend_from_slice(&[0, 0]);
    }
    out.extend_from_slice(
        format!(
            "{} 0 obj\n<< /Type /XRef /Size {n} /Root 1 0 R /W [1 4 2] /Length {} >>\nstream\n",
            n - 1,
            data.len()
        )
        .as_bytes(),
    );
    out.extend_from_slice(&data);
    out.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
    out
}

const BAR: &str = "<< /Length 22 >>\nstream\n0 g 20 150 160 20 re f\nendstream";

/// One page of 200×200 points with a black bar (and `extra` entries on the page).
pub(super) fn page_doc(extra: &str) -> Vec<&'static str> {
    let page =
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R {extra} >>");
    vec![
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        Box::leak(page.into_boxed_str()),
        BAR,
    ]
}

pub(super) fn arc(b: Vec<u8>) -> Arc<Vec<u8>> {
    Arc::new(b)
}

pub(super) const STAMP: &str = "D:20261210120000Z";

/// The colour at a point of the page in the reader's coordinates (y up), rendered at 1:1.
pub(super) fn colour(bytes: &[u8], page: usize, x: u32, y: u32) -> (u8, u8, u8) {
    let doc = PdfDoc::open(bytes.to_vec()).expect("opens");
    let img = doc.render_at(page, 1.0).expect("renders");
    let (px, py) = (x, img.h - y);
    let i = ((py * img.w + px) * 4) as usize;
    (img.rgba[i], img.rgba[i + 1], img.rgba[i + 2])
}

fn yellow(c: (u8, u8, u8)) -> bool {
    c.0 > 200 && c.1 > 150 && c.2 < 170
}

fn highlight(page: usize, b: [f32; 4]) -> Change {
    Change::Mark {
        page,
        mark: Mark::Highlight(vec![b]),
    }
}

#[test]
fn a_highlight_is_appended_and_drawn_and_cut_off_again() {
    let base = classic(&page_doc(""));
    let before = colour(&base, 0, 60, 60);
    assert_eq!(before, (255, 255, 255));
    let out = update(
        &arc(base.clone()),
        &[highlight(0, [40.0, 50.0, 120.0, 70.0])],
        STAMP,
    )
    .expect("written");
    assert!(out.starts_with(&base), "the old revision stays as it was");
    assert!(
        yellow(colour(&out, 0, 60, 60)),
        "{:?}",
        colour(&out, 0, 60, 60)
    );
    assert_eq!(colour(&out, 0, 10, 10), (255, 255, 255));
    // the text under a highlight stays dark (the bar at y 150..170)
    let over = update(
        &arc(base.clone()),
        &[highlight(0, [20.0, 150.0, 180.0, 170.0])],
        STAMP,
    )
    .expect("written");
    let c = colour(&over, 0, 100, 160);
    assert!(c.0 < 90 && c.1 < 90, "{c:?}");
    // undo: the file at its old length is the old file
    assert_eq!(&out[..base.len()], &base[..]);
}

#[test]
fn notes_ink_and_a_second_update_chain_up() {
    let base = classic(&page_doc(""));
    let note = Change::Mark {
        page: 0,
        mark: Mark::Note {
            at: (150.0, 120.0),
            text: "سلام (Notiz)".into(),
        },
    };
    let first = update(&arc(base), &[note], STAMP).expect("first");
    let ink = Change::Mark {
        page: 0,
        mark: Mark::Ink {
            strokes: vec![
                vec![(30.0, 40.0), (90.0, 40.0), (90.0, 90.0)],
                vec![(10.0, 10.0)],
            ],
            width: 3.0,
        },
    };
    let second = update(&arc(first.clone()), &[ink], STAMP).expect("second");
    let text = String::from_utf8_lossy(&second[first.len()..]).into_owned();
    assert!(text.contains("/Prev "), "{text}");
    let doc = PdfDoc::open(second.clone()).expect("opens");
    let marks = doc.marks();
    assert_eq!(marks.notes.len(), 1);
    assert_eq!(marks.notes[0].text, "سلام (Notiz)");
    let r = marks.notes[0].rect;
    assert!(
        (r[0] - 150.0).abs() < 0.01 && (r[3] - 120.0).abs() < 0.01,
        "{r:?}"
    );
    let pen = colour(&second, 0, 60, 40);
    assert!(pen.2 > pen.0 + 40, "ink is blue: {pen:?}");
    assert_eq!(colour(&second, 0, 60, 60), (255, 255, 255));
    assert_ne!(
        colour(&second, 0, 160, 110),
        (255, 255, 255),
        "the note's icon"
    );
}

#[test]
fn a_file_with_a_cross_reference_stream_gets_one_too() {
    let base = streamed(&page_doc(""));
    assert!(PdfDoc::open(base.clone()).is_ok());
    let out = update(
        &arc(base.clone()),
        &[highlight(0, [40.0, 50.0, 120.0, 70.0])],
        STAMP,
    )
    .expect("written");
    let tail = String::from_utf8_lossy(&out[base.len()..]).into_owned();
    assert!(
        tail.contains("/Type /XRef") && !tail.contains("\ntrailer"),
        "{tail}"
    );
    assert!(yellow(colour(&out, 0, 60, 60)));
}

#[test]
fn a_turned_page_gets_the_highlight_where_the_reader_showed_it() {
    let base = classic(&page_doc("/Rotate 90 /Annots [] "));
    let doc = PdfDoc::open(base.clone()).expect("opens");
    assert_eq!(doc.page_size(0), (200.0, 200.0));
    let out =
        update(&arc(base), &[highlight(0, [10.0, 10.0, 60.0, 40.0])], STAMP).expect("written");
    assert!(
        yellow(colour(&out, 0, 30, 20)),
        "{:?}",
        colour(&out, 0, 30, 20)
    );
    assert_eq!(colour(&out, 0, 100, 100), (255, 255, 255));
    assert_eq!(
        colour(&out, 0, 160, 100),
        (0, 0, 0),
        "the bar turned with the page"
    );
}

/// A form: a text field (object 5) and a check box (6) with its two looks (7, 8), and a
/// text field whose value lives in its parent (9, widget 10).
fn form_doc() -> Vec<u8> {
    let mut objects = page_doc("/Annots [5 0 R 6 0 R 10 0 R]");
    objects[0] = "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 6 0 R 9 0 R] >> >>";
    objects.extend([
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (alt) /Rect [20 20 120 40] /P 3 0 R /F 4 >>",
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (ok) /V /Off /AS /Off /Rect [140 20 160 40] /P 3 0 R /AP << /N << /Ja 7 0 R /Off 8 0 R >> >> >>",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length 15 >>\nstream\n0 g 0 0 20 20 re f\nendstream",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length 0 >>\nstream\n\nendstream",
        "<< /FT /Tx /T (city) /Ff 4096 /V <FEFF0645> /Kids [10 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /Parent 9 0 R /Rect [20 60 120 100] /P 3 0 R >>",
    ]);
    classic(&objects)
}

#[test]
fn form_fields_are_read_and_filled() {
    let base = form_doc();
    let marks = PdfDoc::open(base.clone()).expect("opens").marks();
    assert_eq!(marks.fields.len(), 3, "{marks:?}");
    let text = &marks.fields[0];
    assert_eq!(
        (text.kind, text.value.as_str(), text.name.as_str()),
        (FieldKind::Text, "alt", "name")
    );
    assert_eq!(text.size, (100.0, 20.0));
    let check = &marks.fields[1];
    assert_eq!((check.kind, check.on), (FieldKind::Check, false));
    let city = &marks.fields[2];
    assert!(city.multiline);
    assert_eq!(city.value, "م");
    let look = b"0 g 2 2 30 10 re f".to_vec();
    let changes = [
        Change::Text {
            field: text.id,
            value: "Anas – أنس".into(),
            look: look.clone(),
        },
        Change::Check {
            field: check.id,
            on: true,
        },
        Change::Text {
            field: city.id,
            value: "Berlin".into(),
            look,
        },
    ];
    let out = update(&arc(base), &changes, STAMP).expect("written");
    let after = PdfDoc::open(out.clone()).expect("opens").marks();
    assert_eq!(after.fields[0].value, "Anas – أنس");
    assert!(after.fields[1].on);
    assert_eq!(after.fields[2].value, "Berlin");
    assert_eq!(
        colour(&out, 0, 30, 28),
        (0, 0, 0),
        "the look of the text field"
    );
    assert_eq!(colour(&out, 0, 150, 30), (0, 0, 0), "the ticked box");
    let cleared = update(
        &arc(out),
        &[Change::Check {
            field: check.id,
            on: false,
        }],
        STAMP,
    )
    .expect("written");
    assert!(!PdfDoc::open(cleared).expect("opens").marks().fields[1].on);
}

#[test]
fn encrypted_and_broken_files_are_refused() {
    let locked = include_bytes!("../../../ultar-pdf/tests/fixtures/locked.pdf").to_vec();
    assert_eq!(update(&arc(locked), &[], STAMP), Err(EditError::Encrypted));
    assert_eq!(
        update(&arc(b"kein pdf".to_vec()), &[], STAMP),
        Err(EditError::Unreadable)
    );
    let base = classic(&page_doc(""));
    assert_eq!(
        update(&arc(base.clone()), &[highlight(3, [0.0; 4])], STAMP),
        Err(EditError::Missing)
    );
    // a trailer that counts to the end of the numbers: the next free one would be 0
    let endless = String::from_utf8_lossy(&base).replace("/Size 5", "/Size 4294967295");
    let (endless, place) = (arc(endless.into_bytes()), [20.0, 150.0, 180.0, 170.0]);
    let refused = Err(EditError::Unreadable);
    assert_eq!(update(&endless, &[highlight(0, place)], STAMP), refused);
    let boxes = vec![place];
    assert_eq!(redact(&endless, &[Blackout { page: 0, boxes }]), refused);
}

#[test]
fn a_signature_update_covers_all_but_its_contents_in_both_kinds_of_file() {
    let who = sign::Signing {
        name: "Anas Kara",
        stamp: STAMP,
    };
    for base in [classic(&page_doc("")), streamed(&page_doc(""))] {
        let base = arc(base);
        let prepared = sign::prepare(&base, 0, &who).expect("prepared");
        let bytes = prepared.bytes().to_vec();
        assert!(
            bytes.starts_with(&base),
            "earlier revisions stay as they were"
        );
        let digest = prepared.digest();
        let cms = vec![0x30, 0x03, 0x02, 0x01, 0x07];
        let signed = prepared.finish(&cms).expect("fits");
        assert_eq!(
            signed.len(),
            bytes.len(),
            "the room is filled, nothing moves"
        );
        let found = sign::signatures(&signed);
        assert_eq!(found.len(), 1);
        let (range, got) = &found[0];
        assert_eq!(got, &cms, "the signature read back without the zeros");
        assert_eq!(sign::covered_digest(&signed, *range), Some(digest));
        assert_eq!(range[2] + range[3], signed.len());
        assert_eq!(signed[range[1]], b'<');
        assert_eq!(signed[range[2] - 1], b'>');
        // the document still opens, the field is invisible and not offered for filling
        let doc = PdfDoc::open(signed.clone()).expect("opens");
        assert_eq!(doc.pages(), 1);
        let text = String::from_utf8_lossy(&signed[base.len()..]).into_owned();
        assert!(text.contains("/SubFilter /ETSI.CAdES.detached"), "{text}");
        assert!(text.contains("/SigFlags 3"));
        assert!(text.contains("/FT /Sig"));
        // a changed byte inside the covered part changes the digest
        let mut bad = signed.clone();
        bad[20] ^= 1;
        assert_ne!(sign::covered_digest(&bad, *range), Some(digest));
    }
}

#[test]
fn a_second_signature_joins_the_form_and_too_large_a_signature_is_refused() {
    let who = sign::Signing {
        name: "Ä Person",
        stamp: STAMP,
    };
    let base = arc(classic(&page_doc("")));
    let first = sign::prepare(&base, 0, &who)
        .unwrap()
        .finish(&[0x30, 0x00])
        .unwrap();
    let second = sign::prepare(&arc(first.clone()), 0, &who).unwrap();
    let big = vec![0u8; sign::SIG_SPACE + 1];
    assert!(second.clone().finish(&big).is_none());
    let signed = second.finish(&[0x30, 0x01, 0x05]).unwrap();
    let all = sign::signatures(&signed);
    assert_eq!(all.len(), 2, "both signatures stay");
    let tail = String::from_utf8_lossy(&signed[first.len()..]).into_owned();
    // the form object of the first signature is extended, not replaced by a new one
    let fields = tail.find("/Fields").expect("the form again");
    assert!(tail[fields..].matches(" 0 R").count() >= 2, "{tail}");
    assert!(PdfDoc::open(signed).is_ok());
    assert_eq!(
        sign::prepare(&base, 3, &who).unwrap_err(),
        EditError::Missing
    );
}

/// A radio group (object 9, buttons 5 and 6), a list (10) and a combo box whose options
/// keep a value of their own (11).
fn choice_doc() -> Vec<u8> {
    let mut objects = page_doc("/Annots [5 0 R 6 0 R 10 0 R 11 0 R]");
    objects[0] = "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [9 0 R 10 0 R 11 0 R] >> >>";
    objects.extend([
        "<< /Type /Annot /Subtype /Widget /Parent 9 0 R /AS /Off /Rect [20 20 40 40] /P 3 0 R /AP << /N << /m 7 0 R /Off 8 0 R >> >> >>",
        "<< /Type /Annot /Subtype /Widget /Parent 9 0 R /AS /w /Rect [60 20 80 40] /P 3 0 R /AP << /N << /w 7 0 R /Off 8 0 R >> >> >>",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length 15 >>\nstream\n0 g 0 0 20 20 re f\nendstream",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length 0 >>\nstream\n\nendstream",
        "<< /FT /Btn /Ff 49152 /T (kind) /V /w /Kids [5 0 R 6 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (city) /Opt [(Aleppo) (Homs)] /V (Homs) /I [1] /Rect [20 60 120 80] /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (land) /Opt [[(sy) (Syria)] [(de) <FEFF0644>]] /Rect [20 90 120 110] /P 3 0 R >>",
    ]);
    classic(&objects)
}

#[test]
fn a_radio_group_keeps_one_button_and_a_list_one_of_its_options() {
    use FieldKind::{Choice, Radio};
    let base = choice_doc();
    let marks = PdfDoc::open(base.clone()).expect("opens").marks();
    let kinds: Vec<FieldKind> = marks.fields.iter().map(|f| f.kind).collect();
    assert_eq!(kinds, [Radio, Radio, Choice, Choice]);
    assert_eq!(marks.other_fields, 0);
    assert_eq!((marks.fields[0].on, marks.fields[1].on), (false, true));
    assert_eq!(marks.fields[2].value, "Homs");
    let shown: Vec<&str> = marks.fields[3]
        .options
        .iter()
        .map(|o| o.shown.as_str())
        .collect();
    assert_eq!(shown, ["Syria", "ل"]);
    let field = marks.fields[0].id;
    let changes = [
        Change::Radio { field },
        Change::Text {
            field: marks.fields[2].id,
            value: "Aleppo".into(),
            look: b"0 g 2 2 30 10 re f".to_vec(),
        },
    ];
    let start = base.len();
    let out = update(&arc(base), &changes, STAMP).expect("written");
    let after = PdfDoc::open(out.clone()).expect("opens").marks();
    assert_eq!((after.fields[0].on, after.fields[1].on), (true, false));
    assert_eq!(after.fields[2].value, "Aleppo");
    assert_eq!(colour(&out, 0, 30, 30), (0, 0, 0), "the chosen button");
    assert_ne!(colour(&out, 0, 70, 30), (0, 0, 0), "the other is cleared");
    let added = String::from_utf8_lossy(&out[start..]).into_owned();
    assert!(added.contains("/V /m"), "the group's value: {added}");
    assert!(!added.contains("/I [1]"), "no old index beside a new value");
}

#[test]
fn a_note_and_a_highlight_are_taken_off_the_page_again() {
    // `/Annots` is an object of its own here, as most programs write it
    let mut objects = page_doc("/Annots 5 0 R");
    objects.extend([
        "[6 0 R 7 0 R 8 0 R]",
        "<< /Type /Annot /Subtype /Text /Contents (old) /Rect [20 20 40 40] /Popup 7 0 R >>",
        "<< /Type /Annot /Subtype /Popup /Rect [50 20 90 40] /Parent 6 0 R >>",
        "<< /Type /Annot /Subtype /Text /F 128 /Contents (locked) /Rect [20 60 40 80] >>",
    ]);
    let base = arc(classic(&objects));
    let marks = PdfDoc::open(base.to_vec()).expect("opens").marks();
    assert_eq!(marks.notes[1].id, None, "a locked note stays");
    let id = marks.notes[0].id.expect("an object");
    let mark = highlight(0, [20.0, 100.0, 80.0, 112.0]);
    let marked = update(&base, &[mark], STAMP).expect("written");
    let seen = PdfDoc::open(marked.clone()).expect("opens").marks();
    assert_eq!((seen.notes.len(), seen.highlights.len()), (2, 1));
    let over = seen.highlights[0].id.expect("an object");
    let gone = [id, over].map(|id| Change::Remove { page: 0, id });
    let out = update(&arc(marked), &gone, STAMP).expect("written");
    let left = PdfDoc::open(out.clone()).expect("opens").marks();
    assert_eq!((left.notes.len(), left.highlights.len()), (1, 0));
    assert_eq!(left.notes[0].text, "locked");
    let list = String::from_utf8_lossy(&out).into_owned();
    let last = list.rfind("5 0 obj").expect("the list");
    assert!(
        list[last..].starts_with("5 0 obj\n[ 8 0 R ]"),
        "with its pop-up"
    );
    let again = update(&arc(out), &[Change::Remove { page: 0, id }], STAMP);
    assert_eq!(again.err(), Some(EditError::Missing));
}

#[test]
fn a_signature_joins_a_form_whose_field_list_is_an_object_of_its_own() {
    let mut objects = page_doc("/Annots 6 0 R");
    objects[0] = "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields 5 0 R >> >>";
    objects.extend(["[ ]", "[]"]);
    let who = sign::Signing {
        name: "Person",
        stamp: STAMP,
    };
    let base = arc(classic(&objects));
    let signed = sign::prepare(&base, 0, &who)
        .expect("prepared")
        .finish(&[0x30, 0x00])
        .expect("written");
    let tail = String::from_utf8_lossy(&signed[base.len()..]).into_owned();
    for list in ["\n5 0 obj\n[ ", "\n6 0 obj\n[ "] {
        let at = tail.find(list).expect("the list again") + list.len();
        assert!(
            tail[at..].starts_with(|c: char| c.is_ascii_digit()),
            "{tail}"
        );
    }
    assert!(PdfDoc::open(signed).is_ok());
}
