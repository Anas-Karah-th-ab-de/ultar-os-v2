//! The window of a running app: every template's every screen builds in Arabic, English and
//! German, its buttons answer a pointer click with their press, and the texts it names exist
//! in all three catalogues.
#![cfg(feature = "gui")]

use std::collections::BTreeSet;
use ultar_appkit::run::{Act, App, Note, Places};
use ultar_appkit::window::{self, Built, Target};
use ultar_appkit::{i18n, parts, templates};
use ultar_i18n::Lang;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::Widget;

fn ui(lang: Lang) -> Ui {
    Ui::new(
        PaintEnv::new(lang, ThemeKind::Dark),
        InputMode::Pointer,
        ultar_ui::Size::new(960.0, 1400.0),
        i18n::translator(lang),
    )
    .unwrap()
}

/// What a pointer click on `id` reports, mapped as the program maps it.
fn click(ui: &mut Ui, built: &Built, id: NodeId) -> Option<Target> {
    use ultar_ui::event::{ActionKind, Event as Input, PointerButton};
    ui.layout();
    let pos = ui.rect(id)?.center();
    let mut actions = Vec::new();
    for input in [
        Input::PointerMove { pos },
        Input::PointerDown {
            pos,
            button: PointerButton::Primary,
        },
        Input::PointerUp {
            pos,
            button: PointerButton::Primary,
        },
    ] {
        actions.extend(ui.handle(input).actions);
    }
    actions
        .iter()
        .find(|a| a.kind == ActionKind::Activated)
        .and_then(|a| built.targets.get(&a.node).cloned())
}

fn keys(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|l| l.split_once(" = ").map(|(k, _)| k.trim().to_owned()))
        .collect()
}

#[test]
fn the_three_catalogues_hold_every_text_the_window_names() {
    let ar = keys(i18n::source(Lang::Ar).unwrap());
    let en = keys(i18n::source(Lang::En).unwrap());
    let de = keys(include_str!("../locales/de.ftl"));
    assert_eq!(ar, en);
    assert_eq!(ar, de);
    let code = [
        include_str!("../src/window.rs"),
        include_str!("../src/window_intake.rs"),
    ];
    for piece in code
        .iter()
        .flat_map(|c| c.split('"'))
        .filter(|p| p.starts_with("appkit.") && !p.ends_with('.') && !p.contains('{'))
    {
        assert!(ar.contains(piece), "{piece}");
    }
    for p in parts::PARTS {
        if matches!(p.kind, parts::Kind::Document) {
            assert!(ar.contains(&format!("appkit.run.doc.{}", p.id)), "{}", p.id);
        }
    }
    for f in ["count", "sum", "average", "low_stock", "stock_value"] {
        assert!(ar.contains(&format!("appkit.run.fn.{f}")));
        assert!(ar.contains(&format!("appkit.run.fn.{f}.line")));
    }
    for t in templates::TEMPLATES {
        let plan = templates::make(t.id, "x", &i18n::translator(Lang::En)).unwrap();
        for s in plan.screens {
            assert!(ar.contains(&s.title), "{}", s.title);
        }
    }
}

#[test]
fn every_screen_builds_and_its_buttons_answer() {
    let tmp = tempfile::tempdir().unwrap();
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = i18n::translator(lang);
        for t in templates::TEMPLATES {
            let plan = templates::make(t.id, "Test", &tr).unwrap();
            let places = Places {
                data: tmp.path().join(format!("{}-{lang:?}", t.id)),
                seed: tmp.path().join("seed"),
                out: None,
            };
            let mut app = App::open(plan.clone(), places);
            for n in 0..plan.screens.len() {
                app.act(Act::Screen(n), &tr);
                let mut ui = ui(lang);
                let built = window::build(&mut ui, &app).unwrap();
                assert!(!built.targets.is_empty(), "{} screen {n}", t.id);
                let buttons: Vec<(NodeId, Target)> = built
                    .targets
                    .iter()
                    .filter(|(_, x)| {
                        matches!(x, Target::Act(Act::Screen(_) | Act::Save(_) | Act::New(_)))
                    })
                    .map(|(n, x)| (*n, x.clone()))
                    .collect();
                for (node, target) in buttons {
                    assert_eq!(
                        click(&mut ui, &built, node),
                        Some(target),
                        "{} {lang:?}",
                        t.id
                    );
                }
            }
        }
    }
}

/// The VM of the device run, 25 December 2026: the words of the tiles and the fields of the form
/// stood on the frame of their card, every row of buttons had a frame, and the tiles one below
/// the other.
#[test]
fn a_card_keeps_its_content_off_its_frame_and_tiles_stand_side_by_side() {
    let tr = i18n::translator(Lang::De);
    for t in templates::TEMPLATES {
        let plan = templates::make(t.id, "Test", &tr).unwrap();
        let place = std::env::temp_dir().join("appkit-none");
        let places = Places {
            data: place.clone(),
            seed: place,
            out: None,
        };
        let mut app = App::open(plan.clone(), places);
        for n in 0..plan.screens.len() {
            app.act(Act::Screen(n), &tr);
            let mut ui = ui(Lang::De);
            window::build(&mut ui, &app).unwrap();
            ui.layout();
            let nodes = all(&ui, ui.root());
            let cards = nodes
                .iter()
                .filter(|n| matches!(ui.widget(**n), Some(Widget::Card(_))));
            let mut tiles = Vec::new();
            for card in cards {
                let frame = ui.rect(*card).unwrap();
                for inner in ui.children(*card) {
                    let r = ui.rect(*inner).unwrap();
                    let gap = (r.x - frame.x).min(r.y - frame.y);
                    assert!(gap > 15.5, "{} screen {n}: {gap}", t.id);
                }
                tiles.push(frame);
            }
            if app.parts().iter().any(|p| p.part == "tiles") {
                assert!(!tiles.is_empty(), "{}", t.id);
                assert!(tiles.iter().all(|r| r.y == tiles[0].y), "{tiles:?}");
            }
        }
    }
}

fn all(ui: &Ui, node: NodeId) -> Vec<NodeId> {
    let inner = ui.children(node).iter().flat_map(|n| all(ui, *n));
    std::iter::once(node).chain(inner).collect()
}

#[test]
fn a_task_is_entered_through_the_window_and_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let tr = i18n::translator(Lang::Ar);
    let plan = templates::make("tasks", "مهامي", &tr).unwrap();
    let places = Places {
        data: tmp.path().join("data"),
        seed: tmp.path().join("seed"),
        out: None,
    };
    let mut app = App::open(plan, places);
    app.act(Act::Screen(1), &tr);
    let mut ui = ui(Lang::Ar);
    let built = window::build(&mut ui, &app).unwrap();
    let title = built
        .node(&Target::Field {
            table: "tasks".into(),
            field: "title".into(),
        })
        .expect("the form has the title field");
    ui.set_text(title, "فاتورة الكهرباء").unwrap();
    app.set_field("tasks", "title", ui.text(title).unwrap());
    let save = built.node(&Target::Act(Act::Save("tasks".into()))).unwrap();
    let Some(Target::Act(act)) = click(&mut ui, &built, save) else {
        panic!("save answers");
    };
    app.act(act, &tr);
    assert_eq!(app.note, Some(Note::Saved));
    app.act(Act::Screen(0), &tr);
    let built = window::build(&mut ui, &app).unwrap();
    assert!(
        built
            .node(&Target::Act(Act::Choose { part: 4, row: 0 }))
            .is_some(),
        "listed"
    );
}

#[test]
fn a_sheet_is_asked_about_and_the_camera_has_a_way_back() {
    use ultar_appkit::incoming::Incoming;
    use ultar_appkit::run::Bring;
    let tmp = tempfile::tempdir().unwrap();
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = i18n::translator(lang);
        let plan = templates::make("stock", "x", &tr).unwrap();
        let places = Places {
            data: tmp.path().join(format!("{lang:?}")),
            ..Places::default()
        };
        let mut app = App::open(plan, places);
        app.act(Act::Screen(1), &tr);
        let table = String::from("items");
        let sheet = Target::Act(Act::Bring(Bring::Sheet(table.clone())));
        let code = Bring::Scan {
            table: table.clone(),
            field: "code".into(),
        };
        let scan = Target::Act(Act::Bring(code.clone()));
        let mut ui = ui(lang);
        // without the rights there is no button that does nothing
        let built = window::build(&mut ui, &app).unwrap();
        assert!(built.node(&sheet).is_none() && built.node(&scan).is_none());
        (app.intake.files, app.intake.camera) = (true, true);
        let built = window::build(&mut ui, &app).unwrap();
        for target in [&sheet, &scan] {
            let node = built.node(target).unwrap();
            ui.scroll_into_view(node).unwrap();
            assert_eq!(click(&mut ui, &built, node).as_ref(), Some(target));
        }
        let row = |name: &str| [("name".to_owned(), name.to_owned())].into_iter().collect();
        app.intake.rows = Some(Incoming {
            table,
            file: "Liste.xlsx".into(),
            rows: vec![row("a"), row("b")],
            known: 3,
            unfit: (5..20).collect(),
            unused: vec!["Farbe".into()],
            over: 1,
        });
        let built = window::build(&mut ui, &app).unwrap();
        shot(&mut ui, &format!("import-{lang:?}"));
        for step in [Bring::Take, Bring::Leave] {
            let target = Target::Act(Act::Bring(step));
            let node = built.node(&target).unwrap();
            assert_eq!(click(&mut ui, &built, node), Some(target));
        }
        app.intake.rows = None;
        app.act(Act::Bring(code), &tr);
        let built = window::build(&mut ui, &app).unwrap();
        assert!(built.picture.is_some());
        let back = Target::Act(Act::Bring(Bring::EndScan));
        let node = built.node(&back).unwrap();
        assert_eq!(click(&mut ui, &built, node), Some(back));
        shot(&mut ui, &format!("scan-{lang:?}"));
    }
}

/// Paints the window; with `$ULTAR_SHOTS` the picture is kept there.
fn shot(ui: &mut Ui, name: &str) {
    ui.layout();
    let canvas = ultar_ui::snapshot::render(ui).unwrap();
    if let Ok(dir) = std::env::var("ULTAR_SHOTS") {
        let png = ultar_ui::snapshot::Image::from_canvas(&canvas).encode_png();
        let path = std::path::Path::new(&dir).join(format!("appkit-{name}.png"));
        ultar_ui::snapshot::write_atomic(&path, &png.unwrap()).unwrap();
    }
}
