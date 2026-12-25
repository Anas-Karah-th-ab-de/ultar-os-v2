//! A sheet read into the running app: columns by their names, what is there already stays, what
//! does not fit is told by its line, nothing is kept before the yes, and an app's own export comes
//! back as nothing new.
#![allow(clippy::unwrap_used)]

use ultar_appkit::import::{book_from, grid_of};
use ultar_appkit::incoming::{read, Fault};
use ultar_appkit::plan::{FieldKind, Plan};
use ultar_appkit::run::{Act, App, Bring, Note, Places};
use ultar_appkit::{i18n, report, templates};
use ultar_i18n::Lang;
use ultar_office::sheet::Workbook;
use ultar_office::style::CellStyle;

type Grid = Vec<Vec<String>>;

fn grid(rows: &[&[&str]]) -> Grid {
    let row = |r: &&[&str]| r.iter().map(|c| (*c).to_owned()).collect();
    rows.iter().map(row).collect()
}

fn stock() -> Plan {
    templates::make("stock", "Lager", &i18n::translator(Lang::De)).unwrap()
}

fn app(name: &str) -> (App, Places) {
    let dir = std::env::temp_dir().join(format!("appkit-in-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let places = Places {
        data: dir.join("data"),
        seed: dir.join("app"),
        out: None,
    };
    (App::open(stock(), places.clone()), places)
}

fn names(plan: &Plan) -> Vec<String> {
    let fields = &plan.table("items").unwrap().fields;
    fields.iter().map(|f| f.name.clone()).collect()
}

#[test]
fn new_rows_are_counted_and_added_only_after_the_yes() {
    let tr = i18n::translator(Lang::De);
    let (mut app, places) = app("yes");
    app.set_field("items", "name", "Schraube M4");
    app.set_field("items", "code", "0012");
    app.set_field("items", "quantity", "10");
    app.act(Act::Save("items".into()), &tr);
    let n = names(&app.plan);
    let (name, code, amount) = (n[0].as_str(), n[1].to_uppercase(), n[2].as_str());
    let sheet = grid(&[
        &[],
        &["", "", "", ""],
        &[&code, "Farbe", name, amount],
        &["0012", "rot", "anders geschrieben", "99"],
        &["0013", "blau", "Mutter M4", "2,5"],
        &["", "", "", ""],
        &["0014", "", "", "3"],
        &["0015", "", "Scheibe", "viele"],
        &["0013", "", "Mutter noch einmal", "1"],
        &["", "", "Dübel", "7"],
        &["", "", "dübel", "7,0"],
    ]);
    app.act(Act::Bring(Bring::Sheet("items".into())), &tr);
    assert_eq!(app.intake.sheet.as_deref(), Some("items"));
    app.sheet_read("items", "Liste.xlsx", Some(&sheet));
    let new = app.intake.rows.clone().unwrap();
    assert_eq!((new.file.as_str(), new.rows.len()), ("Liste.xlsx", 2));
    assert_eq!(new.known, 3, "the code twice, and the same dowel");
    assert_eq!(new.unfit, [7, 8], "as the sheet numbers its lines");
    assert_eq!(new.unused, ["Farbe"]);
    assert_eq!(app.rows_of("items").len(), 1, "nothing before the yes");
    app.act(Act::Bring(Bring::Leave), &tr);
    assert_eq!((app.rows_of("items").len(), &app.intake.rows), (1, &None));
    app.sheet_read("items", "Liste.xlsx", Some(&sheet));
    app.act(Act::Bring(Bring::Take), &tr);
    assert_eq!(app.note, Some(Note::Added(2)));
    let rows = app.rows_of("items");
    assert_eq!(rows[0]["name"], "Schraube M4", "it stays as it is");
    assert_eq!(
        (rows[1]["code"].as_str(), rows[1]["quantity"].as_str()),
        ("0013", "2,5")
    );
    assert_eq!(rows[2]["name"], "Dübel");
    // kept in the data area
    let again = App::open(app.plan.clone(), places);
    assert_eq!(again.rows_of("items"), rows);
}

#[test]
fn what_the_app_exported_comes_back_as_nothing_new() {
    let (mut app, _) = app("export");
    let row = |name: &str, code: &str, price: &str| {
        let fields = [("name", name), ("code", code), ("price", price)];
        let of = |(k, v): (&str, &str)| (k.to_owned(), v.to_owned());
        fields
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(of)
            .collect()
    };
    let rows = vec![row("Öl", "0007", "1.250,50"), row("=1+1", "", "3")];
    app.rows.insert("items".into(), rows);
    let table = app.plan.table("items").unwrap().clone();
    let bytes = report::sheet(&table, app.rows_of("items")).unwrap();
    let book = book_from(&bytes, "Lager.xlsx").unwrap();
    let sheet = grid_of(&book).unwrap();
    assert_eq!(sheet[1][1], "0007", "a code keeps its zeros");
    assert_eq!(sheet[2][0], "=1+1", "what was typed is no formula");
    let price = book.value(0, 1, 4);
    assert_eq!(
        price,
        ultar_office::sheet::Value::Num(1250.5),
        "a number is one"
    );
    app.sheet_read("items", "Lager.xlsx", Some(&sheet));
    let new = app.intake.rows.take().unwrap();
    assert_eq!((new.rows.len(), new.known), (0, 2), "{new:?}");
    assert!(new.unfit.is_empty() && new.unused.is_empty());
}

#[test]
fn columns_are_found_by_name_in_any_script_and_a_sheet_without_them_is_refused() {
    let plan = stock();
    let table = plan.table("items").unwrap();
    // letter forms and marks aside, and the field's id
    let shouted = format!(" {}: ", names(&plan)[0].to_uppercase());
    let sheet = grid(&[&[&shouted, "quantity"], &["x", "1"]]);
    let by_id = read(table, &[], &sheet, "a.csv").unwrap();
    assert_eq!(by_id.rows[0].get("quantity").map(String::as_str), Some("1"));
    let none = grid(&[&["Farbe", "Form"], &["rot", "rund"]]);
    assert_eq!(read(table, &[], &none, "a.csv"), Err(Fault::NoColumn));
    assert_eq!(
        read(table, &[], &grid(&[&[""]]), "a.csv"),
        Err(Fault::Empty)
    );
    let (mut app, _) = app("refused");
    app.sheet_read("items", "a.csv", Some(&none));
    let Some(Note::NoColumn(fields)) = &app.note else {
        panic!("{:?}", app.note);
    };
    assert!(fields.starts_with(&names(&app.plan)[0]), "{fields}");
    app.sheet_read("items", "a.pdf", None);
    assert_eq!(app.note, Some(Note::NoSheet));
    let arabic = templates::make("stock", "x", &i18n::translator(Lang::Ar)).unwrap();
    let table = arabic.table("items").unwrap();
    let head = table.fields[0].name.replace('أ', "ا").replace('ة', "ه");
    let sheet = grid(&[&[&head], &["مسمار"]]);
    assert_eq!(read(table, &[], &sheet, "x").unwrap().rows.len(), 1);
}

#[test]
fn days_codes_and_choices_come_as_the_app_keeps_them() {
    let mut book = Workbook::new();
    let page = &mut book.sheets[0];
    for (c, text) in ["Tag", "Nr", "Stand", "Summe"].iter().enumerate() {
        page.set(0, c as u32, text);
    }
    page.set(1, 0, "46381");
    let day = CellStyle {
        num_fmt: "dd.mm.yyyy".into(),
        ..CellStyle::default()
    };
    page.set_style(1, 0, day);
    page.set(1, 1, "0042");
    page.set(1, 2, "OFFEN");
    page.set(1, 3, "=2*21");
    let grid = grid_of(&book).unwrap();
    assert_eq!(grid[1], ["2026-12-25", "0042", "OFFEN", "42"]);
    let mut table = stock().table("items").unwrap().clone();
    let kinds = [
        FieldKind::Date,
        FieldKind::Code,
        FieldKind::Choice,
        FieldKind::Number,
    ];
    table.fields.truncate(4);
    for (f, (kind, name)) in table.fields.iter_mut().zip(kinds.into_iter().zip(&grid[0])) {
        (f.kind, f.name) = (kind, name.clone());
        f.choices = vec!["offen".into(), "erledigt".into()];
    }
    let new = read(&table, &[], &grid, "x.xlsx").unwrap();
    let row: Vec<&str> = new.rows[0].values().map(String::as_str).collect();
    assert!(
        row.contains(&"offen"),
        "a choice as the plan writes it: {row:?}"
    );
    let csv = "Tag;Nr\r\n25.12.2026;Stra\u{df}e\r\n";
    let latin: Vec<u8> = csv.chars().map(|c| c as u8).collect();
    let book = book_from(&latin, "LISTE.CSV").unwrap();
    assert_eq!(grid_of(&book).unwrap()[1].len(), 2);
    assert!(book_from(b"no sheet", "x.xlsx").is_none());
}

#[test]
fn a_running_number_goes_on_and_a_scanned_code_finds_its_row_or_fills_the_form() {
    let tr = i18n::translator(Lang::De);
    let (mut app, _) = app("number");
    let part = ultar_appkit::plan::Use {
        part: "next_number".into(),
        table: "items".into(),
        fields: Vec::new(),
        params: [("field", "place"), ("prefix", "L-")]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
    };
    app.plan.screens[1].parts.push(part);
    let n = names(&app.plan);
    let sheet = grid(&[
        &[&n[0], &n[1], &n[5]],
        &["a", "1", ""],
        &["b", "2", "L-7"],
        &["c", "3", ""],
    ]);
    app.sheet_read("items", "x", Some(&sheet));
    app.act(Act::Bring(Bring::Take), &tr);
    let places: Vec<&str> = app
        .rows_of("items")
        .iter()
        .map(|r| r["place"].as_str())
        .collect();
    assert_eq!(places, ["L-8", "L-7", "L-9"], "no number twice");
    let scan = Act::Bring(Bring::Scan {
        table: "items".into(),
        field: "code".into(),
    });
    app.act(scan.clone(), &tr);
    app.code_read(" 2 ");
    assert_eq!(
        (app.note.clone(), app.chosen["items"]),
        (Some(Note::Saved), 1)
    );
    assert_eq!(app.intake.scan, None, "the camera is not needed any more");
    app.act(scan.clone(), &tr);
    app.code_read("4711");
    assert_eq!(app.note, Some(Note::NewCode("4711".into())));
    assert_eq!(app.form["items"]["code"], "4711");
    assert!(
        !app.chosen.contains_key("items"),
        "a new row, not the old one"
    );
    app.act(scan, &tr);
    app.act(Act::Bring(Bring::EndScan), &tr);
    app.code_read("2");
    assert!(!app.chosen.contains_key("items"), "nobody asked any more");
}
