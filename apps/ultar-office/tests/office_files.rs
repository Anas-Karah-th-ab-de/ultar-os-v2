//! Files saved by Excel and Word themselves (test files of Apache POI, `fixtures/poi/README.md`;
//! OFFEN-PLAN 9.14): what they hold is read, every formula comes out as Excel had calculated it,
//! what a save would lose is named, and what the model carries survives a save.

use quick_xml::events::Event;
use quick_xml::Reader;
use std::io::{Cursor, Read};
use ultar_office::doc::{Block, Document};
use ultar_office::sheet::{Value, Workbook};
use ultar_office::{docx, xlsx};

const NOW: f64 = 45_366.75;

fn file(name: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read(dir.join("tests/fixtures/poi").join(name)).unwrap()
}

/// One part of the package as text.
fn part(bytes: &[u8], name: &str) -> String {
    let mut package = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    let mut part = package.by_name(name).unwrap();
    part.read_to_string(&mut text).unwrap();
    text
}

/// The program that saved a file says so in it.
#[test]
fn excel_and_word_have_saved_them() {
    for (name, program) in [
        ("WithThreeCharts.xlsx", "Microsoft Excel"),
        ("StructuredReferences.xlsx", "Microsoft Excel"),
        ("right-to-left.xlsx", "Microsoft Excel Online"),
        ("61745.docx", "Microsoft Office Word"),
        ("checkboxes.docx", "Microsoft Office Word"),
        ("VariousPictures.docx", "Microsoft Office Word"),
    ] {
        let said = part(&file(name), "docProps/app.xml");
        let wanted = format!("<Application>{program}</Application>");
        assert!(said.contains(&wanted), "{name}: {said}");
    }
}

/// The formula cells of a sheet with the values the program that saved it had calculated.
fn calculated(bytes: &[u8], sheet: &str) -> Vec<(String, String)> {
    let xml = part(bytes, sheet);
    let mut reader = Reader::from_str(&xml);
    let (mut cells, mut cell) = (Vec::new(), (String::new(), String::new()));
    let (mut formula, mut value) = (false, false);
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) => match e.local_name().as_ref() {
                "c" => {
                    let at = e.try_get_attribute("r").unwrap().unwrap();
                    (cell, formula) = ((at.value.into_owned(), String::new()), false);
                }
                "f" => formula = true,
                "v" => value = true,
                _ => {}
            },
            Event::Empty(e) if e.local_name().as_ref() == "f" => formula = true,
            Event::Text(t) if value => cell.1.push_str(t.as_ref()),
            Event::End(e) => match e.local_name().as_ref() {
                "v" => value = false,
                "c" if formula => cells.push(cell.clone()),
                _ => {}
            },
            Event::Eof => return cells,
            _ => {}
        }
    }
}

fn value(wb: &Workbook, sheet: usize, cell: &str) -> Value {
    let (_, (r, c), _) = ultar_office::sheet::parse_range(cell).unwrap();
    wb.value_at(sheet, r, c, NOW)
}

/// Every formula of the sheet comes out as the program that saved it had it.
fn agrees(name: &str, sheet: usize, least: usize) {
    let bytes = file(name);
    let wb = xlsx::read(&bytes).unwrap();
    let cells = calculated(&bytes, &format!("xl/worksheets/sheet{}.xml", sheet + 1));
    assert!(cells.len() >= least, "{name}: {} formulas", cells.len());
    for (cell, theirs) in cells {
        let ours = match value(&wb, sheet, &cell) {
            Value::Num(n) => n.to_string(),
            Value::Text(t) => t,
            other => format!("{other:?}"),
        };
        assert_eq!(ours, theirs, "{name} {cell}");
    }
}

#[test]
fn formulas_come_out_as_excel_calculated_them() {
    agrees("WithThreeCharts.xlsx", 0, 6);
    agrees("StructuredReferences.xlsx", 1, 6);
    agrees("StructuredReferences.xlsx", 0, 3);
}

/// What a save loses is named, for every file with all of it.
#[test]
fn what_a_save_loses_is_named() {
    for (name, lost) in [
        ("WithThreeCharts.xlsx", &["charts", "pictures", "names"][..]),
        ("StructuredReferences.xlsx", &["tables"]),
        ("right-to-left.xlsx", &["pictures", "comments"]),
    ] {
        assert_eq!(xlsx::lossy_features(&file(name)), lost, "{name}");
    }
    for (name, lost) in [
        ("61745.docx", &["charts", "objects"][..]),
        (
            "checkboxes.docx",
            &[
                "headers_footers",
                "fields",
                "text_boxes",
                "borders",
                "table_format",
            ],
        ),
        ("VariousPictures.docx", &[]),
    ] {
        assert_eq!(docx::lossy_features(&file(name)), lost, "{name}");
    }
}

/// What the model carries of a workbook is the same after a save and still calculates the same,
/// with the table and its names gone.
#[test]
fn a_workbook_from_excel_survives_a_save() {
    for (name, sheets) in [
        ("WithThreeCharts.xlsx", &["Sheet1", "Sheet2", "Sheet3"][..]),
        ("StructuredReferences.xlsx", &["Formulas", "Table"]),
        ("right-to-left.xlsx", &["English", "عربى"]),
    ] {
        let before = xlsx::read(&file(name)).unwrap();
        let after = xlsx::read(&xlsx::write(&before).unwrap()).unwrap();
        let names = |wb: &Workbook| -> Vec<String> {
            let sheets = wb.sheets.iter();
            sheets.map(|s| s.name.clone()).collect()
        };
        assert_eq!(names(&before), sheets, "{name}");
        assert_eq!(names(&after), sheets, "{name}");
        for (i, (a, b)) in before.sheets.iter().zip(&after.sheets).enumerate() {
            assert_eq!(a.cells, b.cells, "{name} {}", a.name);
            for &(r, c) in a.cells.keys() {
                let values = [&before, &after].map(|wb| wb.value_at(i, r, c, NOW));
                assert_eq!(values[0], values[1], "{name} {} {r} {c}", a.name);
                assert_eq!(a.style(r, c), b.style(r, c), "{name} {} {r} {c}", a.name);
            }
        }
        let own = xlsx::write(&before).unwrap();
        assert_eq!(xlsx::lossy_features(&own), [""; 0]);
    }
}

/// The Arabic sheet: its name, its letters with their marks, and a cell with two directions.
#[test]
fn the_arabic_sheet_is_read_letter_by_letter() {
    let wb = xlsx::read(&file("right-to-left.xlsx")).unwrap();
    assert_eq!(value(&wb, 1, "A1"), Value::Text("نص".into()));
    let Value::Text(text) = value(&wb, 1, "A4") else {
        panic!("text");
    };
    let shared = part(&file("right-to-left.xlsx"), "xl/sharedStrings.xml");
    assert!(shared.contains(&text), "{text:?}");
    // (Hebrew and Arabic with their marks, a Latin word between them, the space in front)
    for (from, to) in [
        ('\u{5d0}', '\u{5ea}'),
        ('\u{5b0}', '\u{5bc}'),
        ('\u{627}', '\u{64a}'),
        ('\u{64b}', '\u{652}'),
    ] {
        let there = text.chars().any(|c| (from..=to).contains(&c));
        assert!(there, "{from:?}: {text:?}");
    }
    assert!(text.starts_with(' ') && text.contains(" and "), "{text:?}");
}

/// Everything a person reads in a document, line by line.
fn lines(d: &Document) -> Vec<String> {
    let mut all = Vec::new();
    for block in &d.blocks {
        match block {
            Block::Para(p) => all.push(p.text().trim().to_owned()),
            Block::Table(rows) => {
                all.extend(rows.iter().map(|row| row.join(" | ").trim().to_owned()))
            }
            Block::Picture(p) => all.push(format!("[{}]", p.name)),
        }
    }
    all.retain(|line| !line.is_empty());
    all
}

#[test]
fn a_document_from_word_is_read_and_survives_a_save() {
    let before = docx::read(&file("checkboxes.docx")).unwrap();
    let text = lines(&before);
    for wanted in [
        "This is a small test for checkboxes",
        "Or checked:",
        "Test a checkbox within a textbox:  ->",
        "In Table:",
        "In Sequence:",
    ] {
        let there = text.iter().any(|line| line == wanted);
        assert!(there, "{wanted}: {text:?}");
    }
    let after = docx::read(&docx::write(&before).unwrap()).unwrap();
    assert_eq!(lines(&after), text);
}

/// Every picture comes through a save with its bytes, its size and its kind, also those only
/// Windows can draw (WMF, EMF).
#[test]
fn pictures_from_word_survive_a_save() {
    let before = file("VariousPictures.docx");
    let doc = docx::read(&before).unwrap();
    assert_eq!(
        lines(&doc),
        [
            "Sheet with various pictures",
            "(jpeg, png, wmf, emf and pict)",
            "[image1.wmf]",
            "[image2.png]",
            "[image3.emf]",
            "[image4.emf]",
            "[image5.jpeg]",
        ]
    );
    let after = docx::write(&doc).unwrap();
    let again = docx::read(&after).unwrap();
    assert_eq!(lines(&again), lines(&doc));
    let types = part(&after, "[Content_Types].xml");
    for block in &doc.blocks {
        let Block::Picture(p) = block else { continue };
        let inside = format!("word/media/{}", p.name);
        for package in [&before, &after] {
            let there = docx::read_zip_entry(package, &inside).unwrap();
            assert_eq!(there, p.bytes, "{inside}");
        }
        let mime = match p.name.rsplit('.').next().unwrap() {
            kind @ ("wmf" | "emf") => format!("image/x-{kind}"),
            kind => format!("image/{kind}"),
        };
        let said = format!(r#"PartName="/{inside}" ContentType="{mime}""#);
        assert!(types.contains(&said), "{said}: {types}");
        let size = |d: &Document| {
            d.blocks.iter().find_map(|b| match b {
                Block::Picture(q) if q.name == p.name => Some((q.width_pt, q.height_pt)),
                _ => None,
            })
        };
        assert_eq!(size(&again), size(&doc), "{}", p.name);
    }
}
