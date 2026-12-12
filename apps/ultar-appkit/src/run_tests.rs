//! Tests of the running app.

use super::*;
use ultar_i18n::Lang;

#[test]
fn days_from_the_epoch() {
    assert_eq!(civil(0), (1970, 1, 1));
    assert_eq!(civil(20_434), (2025, 12, 12));
    assert_eq!(civil(-1), (1969, 12, 31));
    assert_eq!(civil(11_016), (2000, 2, 29));
}

#[test]
fn stock_rows_are_kept_moved_and_removed() {
    let tmp = std::env::temp_dir().join(format!("appkit-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let tr = crate::i18n::translator(Lang::De);
    let plan = crate::templates::make("stock", "Lager", &tr).unwrap();
    let places = Places {
        data: tmp.join("data"),
        seed: tmp.join("app"),
        out: Some(tmp.join("out")),
    };
    let mut app = App::open(plan.clone(), places.clone());
    app.act(Act::Screen(1), &tr);
    app.act(Act::Save("items".into()), &tr);
    assert!(matches!(app.note, Some(Note::Unfit(_))), "a name is needed");
    app.set_field("items", "name", "Schraube");
    app.set_field("items", "quantity", "abc");
    app.act(Act::Save("items".into()), &tr);
    assert!(matches!(app.note, Some(Note::Unfit(_))), "no number");
    app.set_field("items", "quantity", "10");
    app.set_field("items", "minimum", "4");
    app.set_field("items", "code", "400638");
    app.act(Act::Save("items".into()), &tr);
    assert_eq!(app.note, Some(Note::Saved));
    app.amount = "7".into();
    app.act(Act::Out("items".into()), &tr);
    assert_eq!(app.rows_of("items")[0]["quantity"], "3");
    app.act(Act::Out("items".into()), &tr);
    assert_eq!(app.note, Some(Note::NotEnough));
    // kept in the data area: a new start sees the row
    let again = App::open(plan.clone(), places.clone());
    assert_eq!(again.rows_of("items").len(), 1);
    app.act(Act::Screen(0), &tr);
    let low = app
        .parts()
        .iter()
        .find(|p| p.part == "low_stock")
        .unwrap()
        .clone();
    assert_eq!(app.result(&low).as_deref(), Some("1"));
    app.act(Act::Document(0), &tr);
    assert!(matches!(app.note, Some(Note::Written(_))), "{:?}", app.note);
    app.act(Act::Screen(1), &tr);
    app.code = "400638".into();
    app.act(
        Act::FindCode {
            table: "items".into(),
            field: "code".into(),
        },
        &tr,
    );
    assert_eq!(app.note, Some(Note::Saved));
    app.act(Act::Delete("items".into()), &tr);
    assert_eq!(app.note, Some(Note::Sure));
    app.act(Act::Delete("items".into()), &tr);
    assert_eq!(app.note, Some(Note::Deleted));
    assert!(app.rows_of("items").is_empty());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn invoices_are_numbered_searched_and_filtered() {
    let tmp = std::env::temp_dir().join(format!("appkit-inv-{}", std::process::id()));
    let tr = crate::i18n::translator(Lang::En);
    let plan = crate::templates::make("invoices", "Bills", &tr).unwrap();
    let places = Places {
        data: tmp.join("data"),
        seed: tmp.join("app"),
        out: None,
    };
    let mut app = App::open(plan, places);
    app.act(Act::Screen(1), &tr);
    for (who, amount) in [("Ali", "10,50"), ("Bea", "4")] {
        app.act(Act::New("invoices".into()), &tr);
        app.set_field("invoices", "day", "2026-12-12");
        app.set_field("invoices", "customer", who);
        app.set_field("invoices", "amount", amount);
        app.act(Act::Save("invoices".into()), &tr);
        assert_eq!(app.note, Some(Note::Saved));
    }
    assert_eq!(app.rows_of("invoices")[1]["number"], "R-2");
    app.act(Act::Screen(0), &tr);
    let tiles = app
        .parts()
        .iter()
        .find(|p| p.part == "tiles")
        .unwrap()
        .clone();
    assert_eq!(app.tiles(&tiles)[1].1, "14.50");
    let table = app
        .parts()
        .iter()
        .find(|p| p.part == "table")
        .unwrap()
        .clone();
    app.search = "bea".into();
    assert_eq!(app.shown(&table), vec![1]);
    app.act(Act::Export("invoices".into()), &tr);
    assert_eq!(app.note, Some(Note::Failed), "no documents area given");
    let _ = std::fs::remove_dir_all(&tmp);
}
