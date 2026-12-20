//! Arranging the home screen (OFFEN-PLAN 11.15) with real touch and keys on the built tree:
//! a long press opens an app's menu, "New folder" makes a folder in its place, the folder
//! opens and is named, "All apps" lists every app and starts one, an app dragged with the
//! finger takes the place it is dropped on (grid, folder, favourites row).

mod common;

use common::*;
use ultar_mobile::click::Click;
use ultar_mobile::model::Screen;
use ultar_mobile::Effect;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::geom::Point;
use ultar_ui::tokens::{motion, ThemeKind};
use ultar_ui::Lang;

fn key(a: &mut ultar_mobile::MobileApp, key: Key) -> Vec<Effect> {
    a.handle(Event::Key {
        key,
        modifiers: Modifiers::NONE,
    })
    .unwrap()
}

/// With `ULTAR_MOBILE_OUT` set, the screen as a picture (to look at by hand).
fn dump(a: &mut ultar_mobile::MobileApp, name: &str) {
    if let Ok(dir) = std::env::var("ULTAR_MOBILE_OUT") {
        use ultar_ui::snapshot::{render, Image};
        let png = Image::from_canvas(&render(a.ui()).unwrap())
            .encode_png()
            .unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), png).unwrap();
    }
}

thread_local! {
    static CLOCK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Holds a finger on `click` until its menu opens.
fn long_press(a: &mut ultar_mobile::MobileApp, click: &Click) {
    let id = a.built().node(click).expect("shown");
    a.ui().layout();
    let pos = a.ui().rect(id).unwrap().center();
    // the toolkit's clock goes only forward: each press starts a little later than the last
    let start = CLOCK.with(|c| {
        c.set(c.get() + 10_000);
        c.get()
    });
    a.ui().advance_to(start);
    a.handle(Event::TouchDown { id: 1, pos }).unwrap();
    a.ui().advance_to(start + u64::from(motion::LONG_PRESS));
    a.handle(Event::TouchUp { id: 1, pos }).unwrap();
    assert_eq!(a.ui().menu_owner(), Some(id), "the menu of {click:?}");
}

/// Chooses the menu entry `steps` down from the first one that can be chosen.
fn choose(a: &mut ultar_mobile::MobileApp, steps: usize) -> Vec<Effect> {
    for _ in 0..=steps {
        key(a, Key::ArrowDown);
    }
    key(a, Key::Enter)
}

#[test]
fn a_long_press_makes_a_folder_that_opens_and_is_named() {
    let mut a = app(Lang::En, ThemeKind::Dark, sample(false));
    let camera = Click::App("org.ultar.camera".into());
    long_press(&mut a, &camera);
    // Open · (favourites full: off) · Move earlier · Move later · New folder
    choose(&mut a, 3);
    let folder = a
        .model
        .launcher
        .layout
        .folders
        .first()
        .expect("a folder")
        .id;
    assert!(
        a.built().node(&camera).is_none(),
        "the app is in the folder"
    );
    dump(&mut a, "home-folder");
    tap(&mut a, &Click::Folder(folder));
    assert_eq!(a.model.screen, Screen::Folder);
    assert!(a.built().node(&camera).is_some());
    let field = a.built().folder_name.expect("the name field");
    a.ui().focus(field).unwrap();
    for c in "Fotos".chars() {
        key(&mut a, Key::Char(c));
    }
    assert_eq!(a.model.launcher.layout.folders[0].name, "Fotos");
    dump(&mut a, "folder");
    assert!(a.model.launcher.dirty, "kept by the shell");
    tap(&mut a, &Click::Back);
    assert_eq!(a.model.screen, Screen::Home);
    let names = a.ui().a11y_tree();
    let tr = a.ui().translator().clone();
    assert!(names.iter().any(|n| n.describe(&tr).contains("Fotos")));
}

#[test]
fn the_menu_moves_an_app_and_opens_it() {
    let mut a = app(Lang::Ar, ThemeKind::Light, sample(false));
    let camera = Click::App("org.ultar.camera".into());
    long_press(&mut a, &camera);
    // Open · Move earlier
    choose(&mut a, 1);
    let first = a.model.grid_apps()[0].id.clone();
    assert_eq!(first, "org.ultar.camera");
    long_press(&mut a, &camera);
    let effects = choose(&mut a, 0);
    assert!(
        effects.contains(&Effect::Launch("org.ultar.camera".into())),
        "{effects:?}"
    );
}

#[test]
fn all_apps_lists_every_app_and_starts_one() {
    let mut a = app(Lang::De, ThemeKind::Dark, sample(false));
    tap(&mut a, &Click::AllApps);
    assert_eq!(a.model.screen, Screen::Apps);
    dump(&mut a, "all-apps");
    for app in a.model.launcher.apps.clone() {
        assert!(
            a.built().node(&Click::App(app.id.clone())).is_some(),
            "{} in All apps",
            app.id
        );
    }
    let effects = tap(&mut a, &Click::App("org.ultar.terminal".into()));
    assert!(effects.contains(&Effect::Launch("org.ultar.terminal".into())));
}

/// The middle of `click`'s node.
fn centre(a: &mut ultar_mobile::MobileApp, click: &Click) -> Point {
    let id = a.built().node(click).expect("shown");
    a.ui().layout();
    a.ui().rect(id).unwrap().center()
}

/// A finger on `click` moves to `to` in steps and lifts there (no wait: no long press).
fn finger_drag(a: &mut ultar_mobile::MobileApp, click: &Click, to: Point) -> Vec<Effect> {
    let from = centre(a, click);
    let mut out = a.handle(Event::TouchDown { id: 2, pos: from }).unwrap();
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        let pos = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        out.extend(a.handle(Event::TouchMove { id: 2, pos }).unwrap());
    }
    out.extend(a.handle(Event::TouchUp { id: 2, pos: to }).unwrap());
    out
}

#[test]
fn an_app_dragged_onto_another_takes_its_place_and_starts_nothing() {
    let mut a = app(Lang::En, ThemeKind::Dark, sample(false));
    let before: Vec<String> = a.model.grid_apps().iter().map(|x| x.id.clone()).collect();
    let first = Click::App(before[0].clone());
    let to = centre(&mut a, &Click::App(before[2].clone()));
    let effects = finger_drag(&mut a, &first, to);
    assert!(effects.is_empty(), "a drag opens nothing: {effects:?}");
    let after: Vec<String> = a.model.grid_apps().iter().map(|x| x.id.clone()).collect();
    assert_eq!(after[2], before[0], "{after:?}");
    assert_eq!(after[..2], before[1..3]);
    assert!(a.model.launcher.dirty, "kept by the shell");
    dump(&mut a, "home-dragged");
}

#[test]
fn dragging_moves_apps_into_a_folder_and_out_of_the_favourites_row() {
    let mut a = app(Lang::De, ThemeKind::Light, sample(false));
    let camera = Click::App("org.ultar.camera".into());
    long_press(&mut a, &camera);
    // Open · (favourites full: off) · Move earlier · Move later · New folder
    choose(&mut a, 3);
    let folder = a.model.launcher.layout.folders[0].id;
    let other = a.model.grid_apps()[0].id.clone();
    let to = centre(&mut a, &Click::Folder(folder));
    finger_drag(&mut a, &Click::App(other.clone()), to);
    assert_eq!(
        a.model.launcher.layout.folders[0].apps,
        vec!["org.ultar.camera".to_owned(), other.clone()]
    );
    // a favourite dragged onto an app of the grid leaves the row and stands there
    let fav = a.model.launcher.dock[0].clone();
    let target = a.model.grid_apps()[0].id.clone();
    let to = centre(&mut a, &Click::App(target.clone()));
    finger_drag(&mut a, &Click::App(fav.clone()), to);
    assert!(!a.model.launcher.dock.contains(&fav));
    let grid: Vec<String> = a.model.grid_apps().iter().map(|x| x.id.clone()).collect();
    let at = |id: &str| grid.iter().position(|g| g == id).unwrap();
    assert_eq!(at(&fav) + 1, at(&target), "{grid:?}");
}

/// The long-press menu also has "Details in the Store" and "Remove app…" (as `apps.app`,
/// OFFEN-PLAN 11.15): both open the app's page in the Store; an app of the system cannot be
/// removed (its entry is off), another app can.
#[test]
fn the_menu_opens_the_apps_store_page_and_its_removal() {
    use ultar_mobile::model::home::menu;
    let mut a = app(Lang::En, ThemeKind::Dark, sample(false));
    let camera = Click::App("org.ultar.camera".into());
    long_press(&mut a, &camera);
    let tr = a.ui().translator().clone();
    let menu_items: Vec<(String, bool)> = a
        .ui()
        .a11y_tree()
        .iter()
        .map(|n| (n.describe(&tr), n.state.disabled))
        .collect();
    let entry = |name: &str| {
        menu_items
            .iter()
            .find(|(t, _)| t.contains(name))
            .unwrap_or_else(|| panic!("{name} in {menu_items:?}"))
            .1
    };
    assert!(!entry("Details in the Store"), "details can be chosen");
    assert!(entry("Remove app"), "a system app cannot be removed");
    let mut effects = Vec::new();
    assert!(!a.click(
        Click::AppMenu("org.ultar.camera".into(), menu::DETAILS),
        &mut effects
    ));
    assert_eq!(
        effects,
        [Effect::Store {
            app: "org.ultar.camera".into(),
            remove: false
        }]
    );
    let mut effects = Vec::new();
    a.click(
        Click::AppMenu("org.example.game".into(), menu::REMOVE),
        &mut effects,
    );
    assert_eq!(
        effects,
        [Effect::Store {
            app: "org.example.game".into(),
            remove: true
        }]
    );
}
