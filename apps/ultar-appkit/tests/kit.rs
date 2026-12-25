//! The kit end to end: a stock list as people keep it in Excel becomes an app plan with rows,
//! the functions compute on it, and the standard documents come out as PDF and as a sheet.

use ultar_appkit::data::{self, Row};
use ultar_appkit::plan::{self, FieldKind, Plan, Use};
use ultar_appkit::{i18n, import, parts, report};
use ultar_i18n::Lang;

fn stock_grid() -> Vec<Vec<String>> {
    let lines = [
        "Artikel;EAN;Kategorie;Bestand;Mindestbestand;Preis;Aktiv;Eingang",
        "Schraube M4;4006381333931;Eisen;120;50;0,05;ja;2026-11-02",
        "Mutter M4;4006381333948;Eisen;40;50;0,03;ja;2026-11-02",
        "Dübel 6 mm;4006381333955;Kunststoff;0;20;0,02;ja;2026-10-14",
        "Kabel 3x1,5;4006381333962;Elektro;15;10;1,20;ja;2026-09-30",
        "Schalter;4006381333979;Elektro;8;10;2,50;nein;2026-09-30",
        "Rohr 20 mm;4006381333986;Kunststoff;33;5;3,10;ja;2026-08-21",
        "Winkel;4006381333993;Eisen;64;20;0,45;ja;2026-08-21",
        "Dose;4006381334006;Elektro;21;10;0,80;ja;2026-08-01",
        "Schelle;4006381334013;Kunststoff;90;30;0,12;ja;2026-08-01",
    ];
    lines
        .iter()
        .map(|l| l.split(';').map(str::to_owned).collect())
        .collect()
}

fn app() -> (Plan, Vec<Row>) {
    import::from_grid("Lager", &stock_grid()).unwrap()
}

#[test]
fn numbers_days_and_yes_no_are_read_as_people_write_them() {
    for (text, n) in [
        ("12", 12.0),
        ("12,5", 12.5),
        ("1.234,50", 1234.5),
        ("1,234.50", 1234.5),
        ("1 234,5", 1234.5),
        ("1,234", 1234.0),
        ("-3", -3.0),
    ] {
        assert_eq!(data::number(text), Some(n), "{text}");
    }
    assert_eq!(data::number("12 kg"), None);
    assert_eq!(data::date("2026-12-03"), Some((2026, 12, 3)));
    assert_eq!(data::date("03.12.2026"), Some((2026, 12, 3)));
    assert_eq!(data::date("31/13/2026"), None);
    assert_eq!(
        (
            data::flag("نعم"),
            data::flag("nein"),
            data::flag("vielleicht")
        ),
        (Some(true), Some(false), None)
    );
}

#[test]
fn a_stock_sheet_becomes_a_sound_app_with_its_rows() {
    let (plan, rows) = app();
    assert_eq!(plan::fault(&plan), None);
    let table = &plan.tables[0];
    let kinds: Vec<FieldKind> = table.fields.iter().map(|f| f.kind).collect();
    use FieldKind::{Choice, Code, Date, Flag, Money, Number, Text};
    assert_eq!(
        kinds,
        [Text, Code, Choice, Number, Number, Money, Flag, Date]
    );
    assert_eq!(
        table.field("kategorie").unwrap().choices,
        ["Eisen", "Elektro", "Kunststoff"]
    );
    let stock = table.stock.as_ref().unwrap();
    assert_eq!(
        (stock.quantity.as_str(), stock.minimum.as_deref()),
        ("bestand", Some("mindestbestand"))
    );
    assert_eq!(rows.len(), 9);
    assert!(rows.iter().all(|r| data::check(table, r).is_ok()));
    // the screens such a list needs, with the stock parts, and the stock document first
    let ids: Vec<&str> = plan.screens.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["overview", "entry", "search"]);
    assert!(plan.screens[1].parts.iter().any(|u| u.part == "stock_out"));
    assert_eq!(plan.documents[0].part, "pdf_stock");
    // the plan is a file: written and read back unchanged
    let text = serde_json::to_string_pretty(&plan).unwrap();
    assert_eq!(serde_json::from_str::<Plan>(&text).unwrap(), plan);
}

#[test]
fn the_functions_compute_on_the_rows() {
    let (plan, mut rows) = app();
    let table = &plan.tables[0];
    assert_eq!(data::sum(&rows, "bestand"), 391.0);
    let low: Vec<&str> = data::low_stock(table, &rows)
        .iter()
        .map(|r| r["artikel"].as_str())
        .collect();
    assert_eq!(low, ["Mutter M4", "Dübel 6 mm", "Schalter"]);
    let value = data::stock_value(table, &rows, "preis");
    assert!((value - 203.9).abs() < 0.001, "{value}");
    assert_eq!(data::stock_move(table, &mut rows[1], 25.0), Ok(65.0));
    assert!(data::stock_move(table, &mut rows[2], -1.0).is_err());
    assert_eq!(data::low_stock(table, &rows).len(), 2);
    assert_eq!(data::search(&rows, "elektro").len(), 3);
    assert_eq!(
        data::next_number(&rows, "ean", "40063813340"),
        "4006381334014"
    );
    let mut bad = rows[0].clone();
    bad.insert("bestand".into(), "viele".into());
    assert!(data::check(table, &bad).unwrap_err().contains("Bestand"));
}

#[test]
fn a_plan_names_only_parts_that_exist_and_fit() {
    let (plan, _) = app();
    let with = |change: &dyn Fn(&mut Plan)| {
        let mut p = plan.clone();
        change(&mut p);
        plan::fault(&p)
    };
    let part = |name: &str, fields: &[&str]| Use {
        part: name.to_owned(),
        table: "main".to_owned(),
        fields: fields.iter().map(|f| (*f).to_owned()).collect(),
        ..Use::default()
    };
    assert!(with(&|p| p.screens[0].parts.push(part("write_code", &[])))
        .unwrap()
        .contains("no such part"));
    assert!(
        with(&|p| p.screens[0].parts.push(part("sum", &["artikel"])))
            .unwrap()
            .contains("cannot work")
    );
    assert_eq!(
        with(&|p| p.screens[0].parts.push(part("sum", &["preis"]))),
        None
    );
    assert!(
        with(&|p| p.screens[0].parts.push(part("table", &["farbe"])))
            .unwrap()
            .contains("no field farbe")
    );
    assert!(with(&|p| p.screens[0].parts.push(part("pdf_list", &[])))
        .unwrap()
        .contains("documents"));
    assert!(with(&|p| p.documents.push(part("form", &[])))
        .unwrap()
        .contains("screen"));
    assert!(with(&|p| p.tables[0].stock = None)
        .unwrap()
        .contains("low_stock"));
    assert!(with(&|p| {
        let mut menu = part("menu", &[]);
        menu.params
            .insert("screens".into(), "overview,missing".into());
        p.screens[0].parts.push(menu);
    })
    .unwrap()
    .contains("no screen missing"));
    assert!(parts::describe().contains("pdf_stock [document]"));
}

#[test]
fn the_standard_documents_come_out_as_pdf_and_as_a_sheet() {
    let (plan, rows) = app();
    let table = &plan.tables[0];
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = i18n::translator(lang);
        let doc = report::stock(table, &rows, "", "2026-12-03", &tr);
        let text = doc.to_text();
        assert!(
            text.contains("Schraube M4") && text.contains("391"),
            "{text}"
        );
        assert!(
            !text.contains("appkit."),
            "an untranslated key in {lang:?}: {text}"
        );
        let pdf = report::pdf(doc, "Lager").unwrap();
        assert!(pdf.starts_with(b"%PDF-") && pdf.len() > 2000);
    }
    let tr = i18n::translator(Lang::De);
    let text = report::stock(table, &rows, "", "2026-12-03", &tr).to_text();
    assert!(
        text.contains("Lagerübersicht – Lager")
            && text.contains("Unter dem Mindestbestand: 3")
            && text.contains("Nachbestellen")
    );
    // a sum of money as a person of that language writes it
    let fields: [String; 2] = ["artikel".into(), "preis".into()];
    for (lang, sum) in [(Lang::De, "Summe Preis: 8,27"), (Lang::En, "8.27")] {
        let tr = i18n::translator(lang);
        let list = report::list(table, &rows, &fields, "Preisliste", "2026-12-03", &tr);
        let text = list.to_text();
        assert!(text.contains(sum), "{lang:?}: {text}");
    }
    assert!(report::row(table, &rows[0], "", "2026-12-03", &tr)
        .to_text()
        .contains("4006381333931"));
    // the sheet is read back as the same app
    let book = ultar_office::xlsx::read(&report::sheet(table, &rows).unwrap()).unwrap();
    let (again, rows_again) = import::from_workbook("Lager", &book).unwrap();
    assert_eq!(again.tables[0].fields.len(), 8);
    assert_eq!(rows_again.len(), rows.len());
    assert_eq!(data::sum(&rows_again, "bestand"), 391.0);
}
