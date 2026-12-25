//! What a saved workbook holds: texts as Excel shares them, numbers with every digit, and nothing
//! that is left out without a word.

use std::io::{Cursor, Write};
use ultar_office::csv::{read_csv, write_csv};
use ultar_office::docx::read_zip_entry;
use ultar_office::sheet::{Sheet, Value, Workbook};
use ultar_office::style::CellStyle;
use ultar_office::xlsx;

fn part(bytes: &[u8], name: &str) -> String {
    String::from_utf8(read_zip_entry(bytes, name).unwrap()).unwrap()
}

/// With `ULTAR_OFFICE_OUT=<dir>` the file is kept there, to be opened by another program.
fn hand_out(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("ULTAR_OFFICE_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

/// The texts stand in a part of their own, each once; the sheets only have their numbers.
#[test]
fn a_text_stands_once_in_the_file() {
    let mut wb = Workbook::new();
    let long = "الخبز & the bread that many rows repeat, ".repeat(30) + "end";
    for r in 0..1000 {
        wb.sheets[0].set(r, 0, &long);
        wb.sheets[0].set(r, 1, &r.to_string());
    }
    wb.sheets[0].set(0, 2, " with blanks ");
    wb.sheets[0].set(1, 2, "two\nlines");
    wb.sheets[0].set(2, 2, "'=1+1");
    wb.sheets[0].set(3, 2, "=B2&\" piece\"");
    wb.sheets.push(Sheet::new("Zwei"));
    wb.sheets[1].set(0, 0, &long);
    let bytes = xlsx::write(&wb).unwrap();
    hand_out("shared.xlsx", &bytes);
    let texts = part(&bytes, "xl/sharedStrings.xml");
    assert!(texts.contains(r#"count="1004" uniqueCount="4""#));
    assert_eq!(texts.matches("<si>").count(), 4);
    assert!(texts.contains(r#"<t xml:space="preserve"> with blanks </t>"#));
    assert!(texts.contains("<t>=1+1</t>"));
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    assert!(sheet.contains(r#"<c r="A1000" t="s"><v>0</v></c>"#));
    assert!(!sheet.contains("bread") && !sheet.contains("inlineStr"));
    for name in ["[Content_Types].xml", "xl/_rels/workbook.xml.rels"] {
        assert!(part(&bytes, name).contains("sharedStrings.xml"), "{name}");
    }
    let back = xlsx::read(&bytes).unwrap();
    for (a, b) in wb.sheets.iter().zip(&back.sheets) {
        assert_eq!(a.cells, b.cells);
    }
    // without any text there is no such part, and none is named
    let bytes = xlsx::write(&Workbook::new()).unwrap();
    assert!(read_zip_entry(&bytes, "xl/sharedStrings.xml").is_err());
    assert!(!part(&bytes, "[Content_Types].xml").contains("sharedStrings"));
}

/// 6.6e-34 is not 0, and a result keeps the digits behind the tenth.
#[test]
fn a_number_is_the_same_number_after_a_save() {
    let numbers = [
        "6.62607015e-34",
        "3.141592653589793",
        "0.30000000000000004",
        "1234567890123456",
        "-1.5e300",
        "19.99",
    ];
    let mut wb = Workbook::new();
    for (r, raw) in (0..).zip(numbers) {
        wb.sheets[0].set(r, 0, raw);
        wb.sheets[0].set(r, 1, &format!("=A{}/3", r + 1));
    }
    // larger than any number: a text, and a result that is an error
    wb.sheets[0].set(6, 0, "1e999");
    wb.sheets[0].set(6, 1, "=1.5e300*1e300");
    let bytes = xlsx::write(&wb).unwrap();
    hand_out("numbers.xlsx", &bytes);
    let back = xlsx::read(&bytes).unwrap();
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    for (r, raw) in (0..).zip(numbers) {
        let number: f64 = raw.parse().unwrap();
        assert_eq!(back.value(0, r, 0), Value::Num(number), "{raw}");
        let written = sheet.split("<v>").nth(2 * r as usize + 2).unwrap();
        let result = written.split('<').next().unwrap().parse();
        assert_eq!(result, Ok(number / 3.0), "{raw} / 3");
    }
    assert_eq!(back.value(0, 6, 0), Value::Text("1e999".into()));
    assert!(sheet.contains(r#"t="e"><f>1.5e300*1e300</f><v>#NUM!</v>"#));
}

/// Postal codes, articles, parcels and phones: a list is the same after it was a workbook, also
/// where it could be read as numbers. What is an amount is one in the file, for other programs too.
#[test]
fn digits_a_number_would_lose_stay_as_they_are() {
    let list = "PLZ;Artikel;Paket;Preis;Tag\n\
                01067;0000;00340434161094015902;0.5;01.02.2026\n\
                10115;-0815;12345678901234567890;12.25;09:30\n\
                00;007.50;4006381333931;0;05%\n\
                +4930123456;0049;1e21;-7;+49 30 1\n";
    let mut wb = Workbook {
        sheets: vec![read_csv(list)],
    };
    let same = xlsx::read(&xlsx::write(&wb).unwrap()).unwrap();
    assert_eq!(same.sheets[0].cells, wb.sheets[0].cells);
    assert_eq!(write_csv(&same, 0, ';').unwrap(), list);
    // (a plus in front of an amount says nothing)
    wb.sheets[0].set(5, 0, "+5");
    let bytes = xlsx::write(&wb).unwrap();
    hand_out("codes.xlsx", &bytes);
    let mut back = xlsx::read(&bytes).unwrap();
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    let number = |cell: &str, n: &str| sheet.contains(&format!(r#"<c r="{cell}"><v>{n}</v></c>"#));
    assert!(number("A3", "10115") && number("D2", "0.5") && number("D4", "0"));
    assert!(number("D3", "12.25") && number("C4", "4006381333931"));
    assert!(number("A6", "5") && number("D5", "-7"));
    assert_eq!(sheet.matches(r#" t="s""#).count(), 18);
    assert_eq!(back.value(0, 1, 0), Value::Text("01067".into()));
    // who calculates with one gets its number all the same
    back.sheets[0].set(6, 0, "=A2+1");
    back.sheets[0].set(6, 1, "=COUNTIF(A2:A4,\"01067\")");
    let results = [0, 1].map(|c| back.value(0, 6, c));
    assert_eq!(results, [Value::Num(1068.0), Value::Num(1.0)]);
}

/// A coloured gap, a high row without a word in it: what has a look and no content stays.
#[test]
fn what_is_empty_keeps_its_look() {
    let mut wb = Workbook::new();
    let sheet = &mut wb.sheets[0];
    sheet.set(1, 1, "text");
    sheet.set(4, 0, "=1+1");
    let places = [(0, 3), (1, 0), (1, 1), (1, 5), (3, 2), (9, 0)];
    for ((r, c), colour) in places
        .into_iter()
        .zip([0xFF0000, 0x00FF00, 0x0000FF].repeat(2))
    {
        let look = CellStyle {
            fill: Some(colour),
            ..CellStyle::default()
        };
        sheet.set_style(r, c, look);
    }
    let heights = [(0, 40.0), (1, 30.0), (2, 25.0), (6, 50.0), (12, 60.0)];
    sheet.heights.extend(heights);
    let bytes = xlsx::write(&wb).unwrap();
    hand_out("looks.xlsx", &bytes);
    let (was, back) = (&wb.sheets[0], &xlsx::read(&bytes).unwrap().sheets[0]);
    assert_eq!(was.cells, back.cells);
    assert_eq!(was.styles, back.styles);
    assert_eq!(was.heights, back.heights);
}

/// A cell that names no format has the first one of the file: it is the plain one, or the bold
/// heading of a list would make the whole list bold in every other program.
#[test]
fn a_cell_without_a_format_is_plain_elsewhere_too() {
    let mut wb = Workbook::new();
    wb.sheets[0].set(0, 0, "Kopf");
    wb.sheets[0].set(1, 0, "Zeile");
    let bold = CellStyle {
        bold: true,
        ..CellStyle::default()
    };
    wb.sheets[0].set_style(0, 0, bold);
    let bytes = xlsx::write(&wb).unwrap();
    hand_out("plain.xlsx", &bytes);
    let plain = r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#;
    let first = format!(r#"<cellXfs count="2">{plain}<xf numFmtId="0" fontId="1""#);
    assert!(part(&bytes, "xl/styles.xml").contains(&first));
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    assert!(sheet.contains(r#"<c r="A1" s="1""#) && sheet.contains(r#"<c r="A2" t="s""#));
}

/// A part that is damaged is said; its texts are not missing in their cells without a word.
#[test]
fn a_damaged_part_is_an_error() {
    let mut wb = Workbook::new();
    for r in 0..50 {
        wb.sheets[0].set(r, 0, &format!("important {r}"));
    }
    let good = xlsx::write(&wb).unwrap();
    for name in ["xl/sharedStrings.xml", "xl/worksheets/sheet1.xml"] {
        let mut bad = good.clone();
        let at = bad.windows(name.len()).position(|w| w == name.as_bytes());
        bad[at.unwrap() + name.len() + 40] ^= 0x10;
        assert!(xlsx::read(&bad).is_err(), "{name}");
    }
}

/// A few kilobytes that put one long text into every cell.
#[test]
fn a_file_does_not_say_how_much_memory_its_texts_take() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let packed = zip::write::SimpleFileOptions::default();
    let text = "x".repeat(1 << 20);
    let cells = r#"<c t="s"><v>0</v></c>"#.repeat(300);
    for (name, xml) in [
        (
            "xl/workbook.xml",
            r#"<workbook><sheets><sheet name="A"/></sheets></workbook>"#.to_owned(),
        ),
        (
            "xl/sharedStrings.xml",
            format!("<sst><si><t>{text}</t></si></sst>"),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!("<worksheet><sheetData><row>{cells}</row></sheetData></worksheet>"),
        ),
    ] {
        zip.start_file(name, packed).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    assert!(bytes.len() < 10_000);
    assert_eq!(xlsx::read(&bytes).unwrap_err(), xlsx::TOO_LARGE);
}
