//! Makes an app from a sheet and writes everything the kit produces for it:
//!
//! `appkit_make <list.xlsx|list.csv> <name> <out dir> [ar|en|de] [date]`
//!
//! Out: `app.uapp` (the plan), `rows.json` (the data), the standard documents of the plan as
//! PDF and `.xlsx`. Prints what it found and whether the plan is sound.

use std::path::Path;
use ultar_appkit::{data, i18n, import, plan, report};
use ultar_i18n::Lang;

fn book(path: &str) -> Option<ultar_office::sheet::Workbook> {
    let bytes = std::fs::read(path).ok()?;
    if path.to_lowercase().ends_with(".csv") {
        let mut book = ultar_office::sheet::Workbook::new();
        book.sheets = vec![ultar_office::sheet::read_csv(&String::from_utf8_lossy(
            &bytes,
        ))];
        Some(book)
    } else {
        ultar_office::xlsx::read(&bytes).ok()
    }
}

/// The plan, the rows and every standard document of the plan, as files to write.
fn documents(
    app: &plan::Plan,
    rows: &[data::Row],
    name: &str,
    date: &str,
    lang: Lang,
) -> Vec<(&'static str, Option<Vec<u8>>)> {
    let table = &app.tables[0];
    let tr = i18n::translator(lang);
    let mut written = vec![
        ("app.uapp", serde_json::to_vec_pretty(app).ok()),
        ("rows.json", serde_json::to_vec_pretty(rows).ok()),
    ];
    for doc in &app.documents {
        let title = doc.params.get("title").map_or("", String::as_str);
        match doc.part.as_str() {
            "pdf_stock" => written.push((
                "stock.pdf",
                report::pdf(report::stock(table, rows, title, date, &tr), name),
            )),
            "pdf_list" => written.push((
                "list.pdf",
                report::pdf(
                    report::list(table, rows, &doc.fields, title, date, &tr),
                    name,
                ),
            )),
            "sheet" => written.push(("rows.xlsx", report::sheet(table, rows))),
            _ => {}
        }
    }
    written
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, name, out, rest @ ..] = args.as_slice() else {
        return println!(
            "APPKIT: FEHLER usage: appkit_make <list.xlsx|csv> <name> <out dir> [ar|en|de] [date]"
        );
    };
    let lang = match rest.first().map(String::as_str) {
        Some("en") => Lang::En,
        Some("de") => Lang::De,
        _ => Lang::Ar,
    };
    let date = rest.get(1).map_or("", String::as_str);
    let Some((app, rows)) = book(file).and_then(|b| import::from_workbook(name, &b)) else {
        return println!("APPKIT: FEHLER no table with a header row in {file}");
    };
    let table = &app.tables[0];
    let out = Path::new(out);
    let _ = std::fs::create_dir_all(out);
    let fields: Vec<String> = table
        .fields
        .iter()
        .map(|f| format!("{}:{:?}", f.name, f.kind))
        .collect();
    println!("fields: {}", fields.join(", "));
    println!("stock: {:?}", table.stock);
    println!(
        "rows: {}, low stock: {}",
        rows.len(),
        data::low_stock(table, &rows).len()
    );
    let sound = plan::fault(&app);
    println!(
        "plan: {} screens, {} documents, fault: {sound:?}",
        app.screens.len(),
        app.documents.len()
    );
    let written = documents(&app, &rows, name, date, lang);
    let mut failed = sound.is_some();
    for (file, bytes) in written {
        let ok = bytes
            .as_ref()
            .is_some_and(|b| std::fs::write(out.join(file), b).is_ok());
        println!(
            "{file}: {}",
            bytes.map_or("not made".to_owned(), |b| format!("{} bytes", b.len()))
        );
        failed |= !ok;
    }
    println!("APPKIT: {}", if failed { "FEHLER" } else { "ALLES OK" });
}
