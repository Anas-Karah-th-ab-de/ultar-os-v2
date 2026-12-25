//! Target `pdf`: PDF files (`apps/ultar-office`, `pdf` and `pdfedit`) – from mail, downloads,
//! scans.
//!
//! The input is what is done with the file, and the file: its objects, divided by 0xFF and numbered
//! from 1 in their order (the first is the catalog, the last says the title), with a table that
//! fits them – the fuzzer changes an object without losing the others – or its bytes as they are.
//! It is read as the PDF app and the search read it (words, outline, form, signatures), a note and
//! the text of a field are written into it, or a part of its first page is blacked out.

use std::sync::Arc;
use ultar_office::pdf::PdfDoc;
use ultar_office::pdfedit::{redact, sign, update, Blackout, Change, Mark};

/// Divides the objects.
const OBJECT: u8 = 0xFF;
/// The first byte: the bytes are the file (else its objects); above that what is done with it.
const FILE: u8 = 1;
/// Pages looked at.
const PAGES: usize = 2;
const STAMP: &str = "D:20261210120000Z";

/// The file with these objects.
fn document(objects: &[u8]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut table = String::from("0000000000 65535 f\r\n");
    let mut size = 1;
    for object in objects.split(|b| *b == OBJECT) {
        table += &format!("{:010} 00000 n\r\n", out.len());
        out.extend(format!("{size} 0 obj\n").bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
        size += 1;
    }
    let (at, last) = (out.len(), size - 1);
    out.extend(format!("xref\n0 {size}\n{table}").bytes());
    let names = format!("/Size {size} /Root 1 0 R /Info {last} 0 R /ID [<0011> <0011>]");
    out.extend(format!("trailer\n<< {names} >>\nstartxref\n{at}\n%%EOF\n").bytes());
    out
}

fn look(file: Vec<u8>) {
    let _ = sign::signatures(&file);
    let Ok(doc) = PdfDoc::open(file) else {
        return;
    };
    let _ = (doc.outline(), doc.marks(), doc.info());
    for page in 0..doc.pages().min(PAGES) {
        let _ = (doc.page_size(page), doc.page_text(page));
        let _ = (doc.page_words(page), doc.seen_lines(page));
    }
}

fn change(file: Vec<u8>) {
    let file = Arc::new(file);
    let mark = Mark::Note {
        at: (150.0, 120.0),
        text: "x".into(),
    };
    let mut changes = vec![Change::Mark { page: 0, mark }];
    if let Ok(doc) = PdfDoc::open(file.to_vec()) {
        let field = |f: &ultar_office::pdfedit::FormField| Change::Text {
            field: f.id,
            value: "ab".into(),
            look: b"BT ET".to_vec(),
        };
        changes.extend(doc.marks().fields.iter().take(3).map(field));
    }
    for one in changes {
        if let Ok(changed) = update(&file, &[one], STAMP) {
            let _ = PdfDoc::open(changed).map(|doc| doc.marks());
        }
    }
}

fn black(file: Vec<u8>) {
    let boxes = vec![[80.0, 140.0, 200.0, 175.0], [80.0, 80.0, 160.0, 115.0]];
    if let Ok(blacked) = redact(&Arc::new(file), &[Blackout { page: 0, boxes }]) {
        assert!(PdfDoc::open(blacked).is_ok(), "cannot read what it wrote");
    }
}

/// One file.
pub fn run(data: &[u8]) {
    let Some((how, rest)) = data.split_first() else {
        return;
    };
    let file = match how & FILE {
        0 => document(rest),
        _ => rest.to_vec(),
    };
    match (how >> 1) % 3 {
        0 => look(file),
        1 => change(file),
        _ => black(file),
    }
}

fn stream(more: &str, content: &str) -> String {
    let long = content.len();
    format!("<< {more} /Length {long} >>\nstream\n{content}\nendstream")
}

/// The objects of a file with everything the app looks at: two pages that share their fonts and
/// pictures, drawings within drawings, an outline, a form, a note, an attached file.
fn objects() -> Vec<u8> {
    let page = |content: u8, more: &str| {
        let size = "/Type /Page /Parent 2 0 R /MediaBox [0 0 300 200]";
        format!("<< {size} /Contents {content} 0 R /Resources 7 0 R {more} >>")
    };
    let image = |pixels: &str| {
        let kind = "/Type /XObject /Subtype /Image /Width 2 /Height 2";
        stream(&format!("{kind} /BitsPerComponent 8 /ColorSpace /DeviceRGB"), pixels)
    };
    let form = |more: &str, content: &str| {
        let kind = "/Type /XObject /Subtype /Form /BBox [0 0 300 200]";
        stream(&format!("{kind} {more}"), content)
    };
    let catalog = "<< /Type /Catalog /Pages 2 0 R /Outlines 14 0 R /AF [17 0 R] /Metadata 19 0 R \
        /Names << /EmbeddedFiles << /Names [(r.xml) 17 0 R] >> >> \
        /AcroForm << /Fields [22 0 R] /DR 7 0 R /DA (/F1 0 Tf 0 g) >> >>";
    let first = "q 90 0 0 90 200 10 cm /Im1 Do Q /Fm1 Do BT /F1 20 Tf 20 150 Td \
        (Name Geheimnis) Tj 0 -60 Td (Betrag 4711) Tj ET /P1 scn";
    let second = "q 90 0 0 90 200 10 cm /Im2 Do Q /Fm2 Do BT /F2 20 Tf 20 150 Td \
        (Seite zwei) Tj ET";
    let shared = "<< /Font << /F1 8 0 R /F2 9 0 R >> /XObject << /Im1 10 0 R /Im2 11 0 R \
        /Fm1 12 0 R /Fm2 13 0 R /Im3 21 0 R >> /Pattern << /P1 13 0 R >> >>";
    let field = "<< /Type /Annot /Subtype /Widget /FT /Tx /T (kennung) /V (Feldwert) \
        /Rect [20 20 120 40] /P 3 0 R /AP << /N 12 0 R >> /DA (/F1 9 Tf 0 g) >>";
    let square = "<< /Type /Annot /Subtype /Square /Rect [50 60 120 90] /Contents (Notiz) /P 3 0 R \
        /BS << /W 2 >> /C [1 0 0] >>";
    let all = [
        catalog.to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page(5, "/Annots [22 0 R 23 0 R]"),
        page(6, "/Rotate 90"),
        stream("", first),
        stream("", second),
        shared.to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        image("GEHEIMBILD12"),
        image("BLEIBTBILD12"),
        form("/Resources << /XObject << /In 20 0 R >> >>", "/In Do"),
        form("", "q 40 0 0 40 20 20 cm /Im3 Do Q"),
        "<< /Type /Outlines /First 15 0 R /Last 16 0 R /Count 2 >>".to_owned(),
        "<< /Title (Name Geheimnis) /Parent 14 0 R /Next 16 0 R /Dest [3 0 R /Fit] >>".to_owned(),
        "<< /Title (Anhang) /Parent 14 0 R /Prev 15 0 R /Dest [4 0 R /Fit] >>".to_owned(),
        "<< /Type /Filespec /F (r.xml) /EF << /F 18 0 R >> >>".to_owned(),
        stream("", "<Betrag>4711</Betrag>"),
        stream("", "<x:xmpmeta>Geheimnis</x:xmpmeta>"),
        image("INNENGEHEIM1"),
        image("OHNEEIGENES1"),
        field.to_owned(),
        square.to_owned(),
        "<< /Title (Rechnung Geheimnis) /Subject (4711) /Author (Erika) >>".to_owned(),
    ];
    all.map(String::into_bytes).join(&OBJECT)
}

/// That file and two of the tests of the PDF app, each read, changed and blacked.
pub fn seeds() -> Vec<Vec<u8>> {
    let mixed = include_bytes!("../../../apps/ultar-pdf/tests/fixtures/mixed.pdf").to_vec();
    let plain = include_bytes!("../../../apps/ultar-pdf/tests/fixtures/plain3.pdf").to_vec();
    let files = [(0, objects()), (FILE, mixed), (FILE, plain)];
    let ways = |(kind, file): (u8, Vec<u8>)| {
        (0..3u8).map(move |way| [&[kind | (way << 1)][..], &file].concat())
    };
    files.into_iter().flat_map(ways).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_are_whole_files_and_can_be_blacked() {
        let file = document(&objects());
        let doc = PdfDoc::open(file.clone()).unwrap();
        assert_eq!((doc.pages(), doc.outline().len()), (2, 2));
        assert!(doc.page_text(0).contains("Geheimnis"));
        assert_eq!(doc.marks().fields.len(), 1);
        let boxes = vec![[80.0, 140.0, 200.0, 175.0]];
        let blacked = redact(&Arc::new(file), &[Blackout { page: 0, boxes }]).unwrap();
        let text = PdfDoc::open(blacked).unwrap().page_text(0);
        assert!(!text.contains("Geheimnis"), "{text}");
        seeds().iter().for_each(|seed| run(seed));
    }
}
