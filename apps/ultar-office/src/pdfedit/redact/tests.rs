use super::*;
use crate::pdf::PdfDoc;
use crate::pdfedit::tests::{arc, classic, colour, STAMP};
use crate::pdfedit::{update, Change, Mark};

const FONT: &str = "/Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont \
                    /Helvetica >> >> >>";

fn page(contents: usize, more: &str) -> String {
    format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents {contents} 0 R {FONT} \
         {more} >>"
    )
}

fn stream(ops: &str) -> String {
    format!("<< /Length {} >>\nstream\n{ops}\nendstream", ops.len())
}

/// Two pages of text; the first has a form field and more drawn after its text.
fn secret(after: &str) -> Vec<u8> {
    let text = "BT /F1 20 Tf 20 150 Td (Name Geheimnis) Tj 0 -60 Td (Bleibt stehen) Tj ET";
    let one = format!("{text} {after}");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [7 0 R 8 0 R] /XFA (Feldwert) >> \
         /StructTreeRoot 10 0 R >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page(5, "/Annots [7 0 R]"),
        page(6, "/Annots [9 0 R]"),
        stream(&one),
        stream("BT /F1 20 Tf 20 150 Td (Seite zwei) Tj ET"),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (kennung) /V (Feldwert) /Rect [20 20 120 40] \
         /P 3 0 R >>"
            .to_owned(),
        "<< /FT /Tx /T (anderes) /V (bleibt) /Kids [9 0 R] >>".to_owned(),
        "<< /Type /Annot /Subtype /Widget /Parent 8 0 R /Rect [20 20 120 40] /P 4 0 R >>"
            .to_owned(),
        "<< /Type /StructTreeRoot /K << /S /P /ActualText (Name Geheimnis) >> >>".to_owned(),
    ];
    let objects: Vec<&str> = objects.iter().map(String::as_str).collect();
    classic(&objects)
}

/// Everything a program finds in the file: its bytes and those of every stream, unpacked.
fn everything(bytes: &[u8]) -> Vec<u8> {
    let mut all = bytes.to_vec();
    let pdf = Pdf::new(arc(bytes.to_vec())).expect("opens");
    for object in pdf.objects() {
        if let Object::Stream(s) = object {
            all.extend(s.decoded().expect("a stream is read").iter());
        }
    }
    all
}

fn holds(bytes: &[u8], text: &str) -> bool {
    raw::find(bytes, text.as_bytes()).is_some()
}

/// The box around the word `text` on `page`.
fn box_of(bytes: &[u8], page: usize, text: &str) -> [f32; 4] {
    let doc = PdfDoc::open(bytes.to_vec()).expect("opens");
    let words = doc.page_words(page);
    ink(words
        .iter()
        .find(|w| w.text == text)
        .expect("the word is there"))
}

#[test]
fn what_is_blacked_out_is_gone_from_the_file() {
    // a note was added before: an earlier revision of the file stands in it
    let note = Change::Mark {
        page: 0,
        mark: Mark::Note {
            at: (200.0, 180.0),
            text: "Notiz dazu".into(),
        },
    };
    let base = update(&arc(secret("")), &[note], STAMP).expect("a note");
    assert!(holds(&everything(&base), "Geheimnis"), "it is there before");
    let boxes = vec![box_of(&base, 0, "Geheimnis")];
    let blackout = [Blackout { page: 0, boxes }];
    let new = redact(&arc(base.clone()), &blackout).expect("written");
    let all = everything(&new);
    for word in [
        "Geheimnis",
        "Feldwert",
        "kennung",
        "Notiz dazu",
        "ActualText",
        "/XFA",
        "/Prev",
    ] {
        assert!(!holds(&all, word), "{word} is still in the file");
    }
    let doc = PdfDoc::open(new.clone()).expect("opens");
    assert_eq!(doc.page_text(0), "Name\n\nBleibt stehen\n");
    assert_eq!(
        doc.page_text(1),
        "Seite zwei\n",
        "the other page is as it was"
    );
    // the box is black, beside it the page looks as before
    let [x0, y0, x1, y1] = blackout[0].boxes[0].map(|v| v as u32);
    assert_eq!(colour(&new, 0, (x0 + x1) / 2, (y0 + y1) / 2), (0, 0, 0));
    assert_eq!(colour(&new, 0, 290, 190), (255, 255, 255));
    let fields = doc.marks().fields;
    assert_eq!(fields.len(), 1, "the field of the other page stays");
    // the file can be changed further like any other
    let again = update(&arc(new.clone()), &[], STAMP).expect("an update");
    assert!(again.starts_with(&new));
}

#[test]
fn a_box_drawn_over_text_is_no_blackout() {
    // what a program does that only paints: a black bar over the word, which can still be copied
    let [x0, y0, x1, y1] = box_of(&secret(""), 0, "Geheimnis");
    let bar = format!("0 g {} {} {} {} re f", x0 - 2.0, y0, x1 - x0 + 4.0, y1 - y0);
    let painted = secret(&bar);
    let blackout = [Blackout {
        page: 0,
        boxes: vec![[x0, y0, x1, y1]],
    }];
    assert!(
        !gone(&painted, &blackout),
        "it looks black, the word is there"
    );
    // when such a page is blacked elsewhere, the covered word is not taken along
    let other = Blackout {
        page: 0,
        boxes: vec![box_of(&painted, 0, "Bleibt")],
    };
    let new = redact(&arc(painted), &[other]).expect("written");
    let doc = PdfDoc::open(new).expect("opens");
    assert_eq!(doc.page_text(0), "Name\n\nstehen\n");
}

#[test]
fn a_signature_does_not_survive_and_a_wrong_page_is_refused() {
    let page_one = page(4, "/Annots [5 0 R]");
    let ops = stream("BT /F1 20 Tf 20 150 Td (Vertrag) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Perms << /DocMDP 6 0 R >> /AcroForm << /SigFlags 3 \
         /Fields [5 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R 7 0 R] /Count 2 >>",
        &page_one,
        &ops,
        "<< /Type /Annot /Subtype /Widget /FT /Sig /T (s) /V 6 0 R /Rect [0 0 0 0] /P 3 0 R >>",
        "<< /Type /Sig /Contents <30820001> /ByteRange [0 1 2 3] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>",
    ];
    let base = arc(classic(&objects));
    let bar = vec![[10.0, 10.0, 50.0, 50.0]];
    let on = |page: usize| {
        [Blackout {
            page,
            boxes: bar.clone(),
        }]
    };
    let new = redact(&base, &on(1)).expect("written");
    let all = everything(&new);
    for word in ["ByteRange", "/Perms", "SigFlags"] {
        assert!(!holds(&all, word), "{word} is still in the file");
    }
    assert!(holds(&all, "/Sig"), "the empty field stays on its page");
    assert_eq!(redact(&base, &on(2)), Err(EditError::Missing));
}
