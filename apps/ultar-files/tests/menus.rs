//! The menu of an item is about that item: the click, the finger or the key that opens it
//! chooses what it is about, whatever was marked before (two installed devices, 2026-12-25: with
//! a folder marked, a right click on a file and "Move to trash" put the folder into the trash).

mod common;

use common::{act, app, node, Root};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use ultar_bus::messages::filepick::{request_uri, Purpose};
use ultar_bus::messages::mesh::DeviceKind;
use ultar_files::action::{Command, Target};
use ultar_files::fs::{AreaId, Loc};
use ultar_files::model::{Dialog, ViewMode};
use ultar_files::service::{Device, Fake};
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::tokens::motion;
use ultar_ui::Point;

const VIEWS: [ViewMode; 2] = [ViewMode::Grid, ViewMode::List];

static NOW: AtomicU64 = AtomicU64::new(0);

fn root() -> Root {
    let root = Root::new();
    for name in ["a.txt", "b.txt", "c.txt"] {
        root.write(&format!("documents/{name}"), name.as_bytes());
        root.write(&format!("desktop/{name}"), name.as_bytes());
    }
    root
}

fn give(app: &mut App, event: Event) {
    let mut actions = app.ui.handle(event).actions;
    actions.extend(app.ui.take_actions());
    app.actions(actions, false).unwrap();
    app.ui.layout();
}

/// `ms` milliseconds later.
fn later(app: &mut App, ms: u64) {
    let now = NOW.fetch_add(ms, Ordering::Relaxed) + ms;
    app.ui.advance_to(now);
    let actions = app.ui.take_actions();
    app.actions(actions, false).unwrap();
    app.ui.layout();
}

fn press(app: &mut App, pos: Point, button: PointerButton, modifiers: Modifiers) {
    later(app, 5_000);
    give(app, Event::Modifiers { modifiers });
    give(app, Event::PointerMove { pos });
    give(app, Event::PointerDown { pos, button });
    give(app, Event::PointerUp { pos, button });
    let modifiers = Modifiers::default();
    give(app, Event::Modifiers { modifiers });
}

/// Where `name` is shown: the middle of its tile or its row.
fn place(app: &App, name: &str) -> Point {
    let built = app.built();
    if let Some(tile) = built.node(&Target::Item(name.into())) {
        let r = app.ui.rect(tile).unwrap();
        return Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    }
    let r = app.ui.rect(built.items.unwrap()).unwrap();
    let row = built.rows.iter().position(|n| n == name).unwrap();
    // (a header, then the rows, all of one height)
    let h = r.h / (built.rows.len() + 1) as f32;
    Point::new(r.x + r.w / 2.0, r.y + h * (row as f32 + 1.5))
}

fn click(app: &mut App, name: &str, modifiers: Modifiers) {
    let pos = place(app, name);
    press(app, pos, PointerButton::Primary, modifiers);
}

fn right_click(app: &mut App, name: &str) {
    let pos = place(app, name);
    press(app, pos, PointerButton::Secondary, Modifiers::default());
}

fn ctrl() -> Modifiers {
    common::ctrl()
}

/// The documents in `view`, a.txt marked, a paired device beside.
fn start(r: &Root, view: ViewMode) -> (App, Rc<RefCell<Fake>>) {
    let (mut app, fake) = app(r, Mode::Window, Lang::En, Some("files://documents/"));
    fake.borrow_mut().mesh.devices = vec![Device {
        id: "pc".into(),
        name: "PC".into(),
        kind: DeviceKind::Desktop,
        reachable: true,
    }];
    app.poll().unwrap();
    app.state.look.view = view;
    app.rebuild().unwrap();
    app.ui.layout();
    click(&mut app, "a.txt", Modifiers::default());
    assert_eq!(app.state.selected, ["a.txt"], "{view:?}");
    (app, fake)
}

/// Chooses `entry` with the keys, which walk what the open menu really shows; `down`: the
/// entry of its submenu.
fn choose(app: &mut App, entry: Command, down: Option<usize>) {
    let (_, at) = app.ui.menu_position().expect("a menu is open");
    // (opened by a key, it starts at its first entry)
    let first = usize::from(at.is_none());
    let shown = ultar_files::view::item_menu(&app.state).items;
    let mut usable = shown.iter().filter(|i| !i.disabled);
    let steps = usable.position(|i| i.id == entry.id()).unwrap();
    let mut keys = vec![Key::ArrowDown; steps + first];
    keys.push(Key::Enter);
    if let Some(down) = down {
        keys.extend(vec![Key::ArrowDown; down]);
        keys.push(Key::Enter);
    }
    for key in keys {
        let modifiers = Modifiers::default();
        give(app, Event::Key { key, modifiers });
    }
}

/// What is left in the folder.
fn left(app: &App) -> Vec<&str> {
    let items = app.state.items.iter();
    let mut names: Vec<&str> = items.map(|i| i.entry.name.as_str()).collect();
    names.sort_unstable();
    names
}

fn doc(name: &str) -> Loc {
    Loc::root(AreaId::Documents).child(name).unwrap()
}

#[test]
fn a_right_click_is_about_the_item_under_it() {
    for view in VIEWS {
        let r = root();
        let (mut app, _) = start(&r, view);
        right_click(&mut app, "b.txt");
        assert_eq!(app.state.selected, ["b.txt"], "{view:?}");
        choose(&mut app, Command::Trash, None);
        assert_eq!(left(&app), ["a.txt", "c.txt"], "{view:?}");

        click(&mut app, "a.txt", Modifiers::default());
        right_click(&mut app, "c.txt");
        choose(&mut app, Command::Rename, None);
        assert_eq!(
            app.state.dialog,
            Some(Dialog::Rename(doc("c.txt"))),
            "{view:?}"
        );
    }
}

#[test]
fn a_right_click_sends_the_item_under_it() {
    for view in VIEWS {
        for marked in [true, false] {
            let r = root();
            let (mut app, fake) = start(&r, view);
            if !marked {
                app.state.selected.clear();
                app.rebuild().unwrap();
                app.ui.layout();
            }
            right_click(&mut app, "b.txt");
            // the drive, then the device
            choose(&mut app, Command::SendToDevice, Some(1));
            let sent = fake.borrow().mesh.sent.clone();
            let b = "/data/ultar/areas/documents/b.txt".to_owned();
            assert_eq!(sent, [(b, "pc".to_owned())], "{view:?} {marked}");
        }
    }
}

#[test]
fn a_right_click_on_one_of_several_marked_items_is_about_all_of_them() {
    for view in VIEWS {
        let r = root();
        let (mut app, _) = start(&r, view);
        click(&mut app, "b.txt", ctrl());
        right_click(&mut app, "a.txt");
        assert_eq!(app.state.selected, ["a.txt", "b.txt"], "{view:?}");
        choose(&mut app, Command::Trash, None);
        assert_eq!(left(&app), ["c.txt"], "{view:?}");
    }
}

#[test]
fn the_menu_key_is_about_the_item_with_the_focus() {
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    for (key, modifiers) in [(Key::Menu, Modifiers::default()), (Key::F(10), shift)] {
        for view in VIEWS {
            let r = root();
            let (mut app, _) = start(&r, view);
            // marked and unmarked again: the keys are at b, only a is marked
            click(&mut app, "b.txt", ctrl());
            click(&mut app, "b.txt", ctrl());
            assert_eq!(app.state.selected, ["a.txt"], "{view:?}");
            if let Some(tile) = app.built().node(&Target::Item("b.txt".into())) {
                app.ui.focus(tile).unwrap();
            }
            give(&mut app, Event::Key { key, modifiers });
            assert_eq!(app.state.selected, ["b.txt"], "{view:?}");
            choose(&mut app, Command::Trash, None);
            assert_eq!(left(&app), ["a.txt", "c.txt"], "{view:?}");
        }
    }
}

#[test]
fn a_long_press_is_about_the_item_under_the_finger() {
    for view in VIEWS {
        let r = root();
        let (mut app, _) = start(&r, view);
        let pos = place(&app, "b.txt");
        give(&mut app, Event::TouchDown { id: 1, pos });
        later(&mut app, u64::from(motion::LONG_PRESS) + 50);
        give(&mut app, Event::TouchUp { id: 1, pos });
        assert_eq!(app.state.selected, ["b.txt"], "{view:?}");
        choose(&mut app, Command::Trash, None);
        assert_eq!(left(&app), ["a.txt", "c.txt"], "{view:?}");
    }
}

#[test]
fn beside_the_items_the_menu_is_about_the_folder() {
    for view in VIEWS {
        let r = root();
        let (mut app, _) = start(&r, view);
        let around = app.ui.rect(app.built().scroll.unwrap()).unwrap();
        let items = app.ui.rect(app.built().items.unwrap()).unwrap();
        // below all items, and at the end of the row of tiles or on the header of the table
        for pos in [
            Point::new(around.x + around.w / 2.0, around.y + around.h - 6.0),
            Point::new(items.x + items.w - 20.0, items.y + 14.0),
        ] {
            click(&mut app, "a.txt", Modifiers::default());
            press(
                &mut app,
                pos,
                PointerButton::Secondary,
                Modifiers::default(),
            );
            assert!(app.state.selected.is_empty(), "{view:?} {pos:?}");
            choose(&mut app, Command::Properties, None);
            let folder = Loc::root(AreaId::Documents);
            let about = Some(Dialog::Properties(folder));
            assert_eq!(app.state.dialog, about, "{view:?} {pos:?}");
            app.state.dialog = None;
            app.rebuild().unwrap();
            app.ui.layout();
        }
    }
}

#[test]
fn an_empty_folder_has_its_menu_too() {
    let r = root();
    let (mut app, _) = app(&r, Mode::Window, Lang::En, Some("files://downloads/"));
    let pos = Point::new(560.0, 300.0);
    press(
        &mut app,
        pos,
        PointerButton::Secondary,
        Modifiers::default(),
    );
    choose(&mut app, Command::NewFolder, None);
    assert_eq!(app.state.items.len(), 1);
}

#[test]
fn in_a_choice_for_an_app_the_right_click_chooses_the_item_under_it() {
    let r = root();
    let ticket = "00112233445566778899aabbccddeeff";
    let ask = request_uri("files://documents/", Purpose::File, ticket).unwrap();
    let (mut app, _) = app(&r, Mode::Window, Lang::En, Some(&ask));
    click(&mut app, "a.txt", Modifiers::default());
    right_click(&mut app, "b.txt");
    assert_eq!(app.state.selected, ["b.txt"]);
    assert!(app.ui.menu_owner().is_some());
}

#[test]
fn on_the_desktop_the_right_click_marks_the_icon_under_it() {
    let r = root();
    let (mut app, _) = app(&r, Mode::Desk, Lang::En, None);
    click(&mut app, "a.txt", Modifiers::default());
    right_click(&mut app, "b.txt");
    let icon = |app: &App, name: &str| node(app, &Target::Item(name.into()));
    let marked = |app: &App, name: &str| app.ui.is_item_selected(icon(app, name)).unwrap();
    assert!(marked(&app, "b.txt") && !marked(&app, "a.txt"));
    let b = icon(&app, "b.txt");
    assert_eq!(app.ui.menu_owner(), Some(b));
    act(&mut app, b, ActionKind::MenuChosen(Command::Trash.id()));
    assert_eq!(left(&app), ["a.txt", "c.txt"]);
}

/// A notice goes by itself after some seconds, and a menu opened meanwhile stays (device,
/// 2026-12-25: after packing, the menu was gone before "Pack…" could be chosen in it).
#[test]
fn a_menu_stays_open_when_a_notice_ends() {
    for view in VIEWS {
        let r = root();
        let (mut app, _) = start(&r, view);
        right_click(&mut app, "b.txt");
        choose(&mut app, Command::Trash, None);
        let pos = place(&app, "c.txt");
        let button = PointerButton::Secondary;
        give(&mut app, Event::PointerMove { pos });
        give(&mut app, Event::PointerDown { pos, button });
        give(&mut app, Event::PointerUp { pos, button });
        assert!(app.state.notice.is_some(), "{view:?}: it is in the trash");
        later(&mut app, 60_000);
        assert!(app.state.notice.is_none(), "{view:?}: that was said");
        choose(&mut app, Command::Rename, None);
        let c = Some(Dialog::Rename(doc("c.txt")));
        assert_eq!(app.state.dialog, c, "{view:?}");
    }
}
