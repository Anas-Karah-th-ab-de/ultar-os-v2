//! OFFEN-PLAN 9.4 in the window, with the pointer as a person moves it: dragging a tile or a row
//! onto a folder, a place, a drive, the trash and the other side; the checkboxes of the list; a
//! double click on a row; a new tab on the start page; and a folder that somebody else changes.
//! Two real windows: `tools/files-e2e`.
mod common;

use common::*;
use ultar_files::action::{Command, Target};
use ultar_files::carry;
use ultar_files::fs::AreaId;
use ultar_files::overview::Page;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::ui::{NodeId, Role};
use ultar_ui::widgets::Label;
use ultar_ui::{Point, Size};

fn filled() -> Root {
    let root = Root::new();
    for name in ["a.txt", "b.txt", "c.txt"] {
        root.write(&format!("documents/{name}"), name.as_bytes());
    }
    std::fs::create_dir_all(root.path("documents/Reise")).unwrap();
    root
}

/// A window on "Documents"; `list`: as a table.
fn window(root: &Root, lang: Lang, list: bool) -> App {
    let (mut app, _) = app(root, Mode::Window, lang, Some("files://documents/"));
    app.ui.set_size(Size::new(1000.0, 640.0)).unwrap();
    if list {
        key(&mut app, Key::Char('2'), ctrl());
    }
    app.rebuild().unwrap();
    app.ui.layout();
    app
}

fn feed(app: &mut App, event: Event) {
    let mut actions = app.ui.handle(event).actions;
    actions.extend(app.ui.take_actions());
    app.actions(actions, false).unwrap();
    app.ui.layout();
}

fn middle(app: &App, id: NodeId) -> Point {
    app.ui.rect(id).unwrap().center()
}

/// The middle of row `name` of the list (its first cell).
fn row(app: &mut App, role: Role, name: &str) -> Point {
    let table = app.built().items.unwrap();
    let parts = app.ui.a11y_tree();
    let mut parts = parts.iter().filter(|n| n.id == table && n.role == role);
    let found = parts.find(|n| n.name.as_ref() == Some(&Label::data(name)));
    let found = found.unwrap_or_else(|| panic!("no {role:?} {name}"));
    found.rect.center()
}

fn button(app: &mut App, pos: Point, down: bool) {
    let button = PointerButton::Primary;
    feed(app, Event::PointerMove { pos });
    feed(
        app,
        if down {
            Event::PointerDown { pos, button }
        } else {
            Event::PointerUp { pos, button }
        },
    );
}

/// Presses at `from`, moves in steps to `to` and lets go there.
fn drag(app: &mut App, from: Point, to: Point) {
    button(app, from, true);
    for step in 1..=8 {
        let part = step as f32 / 8.0;
        let at = |a: f32, b: f32| a + (b - a) * part;
        let pos = Point::new(at(from.x, to.x), at(from.y, to.y));
        feed(app, Event::PointerMove { pos });
    }
    button(app, to, false);
}

fn drag_to(app: &mut App, name: &str, to: &Target) {
    let from = middle(app, node(app, &Target::Item(name.into())));
    let to = middle(app, node(app, to));
    drag(app, from, to);
}

fn there(root: &Root, rel: &str) -> bool {
    exists(&root.path(rel))
}

#[test]
fn a_tile_goes_where_it_is_let_go() {
    for lang in [Lang::De, Lang::Ar] {
        let root = filled();
        let mut app = window(&root, lang, false);
        // another item is marked: only the one under the pointer goes
        let c = node(&app, &Target::Item("c.txt".into()));
        click(&mut app, c);
        drag_to(&mut app, "a.txt", &Target::Item("Reise".into()));
        assert!(there(&root, "documents/Reise/a.txt") && !there(&root, "documents/a.txt"));
        assert!(
            there(&root, "documents/c.txt"),
            "never the one marked before"
        );
        // a place of the sidebar: moved; a drive: copied; the trash
        drag_to(&mut app, "b.txt", &Target::Place(2));
        assert!(there(&root, "downloads/b.txt") && !there(&root, "documents/b.txt"));
        drag_to(&mut app, "c.txt", &Target::Drive(0));
        assert!(there(&root, "removable/USB/c.txt") && there(&root, "documents/c.txt"));
        drag_to(&mut app, "c.txt", &Target::TrashPlace);
        assert!(!there(&root, "documents/c.txt"));
        key(&mut app, Key::Char('z'), ctrl());
        assert!(there(&root, "documents/c.txt"), "with undo");
    }
}

#[test]
fn rows_of_the_list_are_dragged_too_and_the_other_side_takes_them() {
    let root = filled();
    let mut app = window(&root, Lang::En, true);
    for name in ["a.txt", "b.txt"] {
        let check = row(&mut app, Role::Checkbox, name);
        button(&mut app, check, true);
        button(&mut app, check, false);
    }
    assert_eq!(app.state.selected, ["a.txt", "b.txt"]);
    let from = row(&mut app, Role::Cell, "b.txt");
    let to = middle(&app, node(&app, &Target::Place(2)));
    drag(&mut app, from, to);
    assert!(there(&root, "downloads/a.txt") && there(&root, "downloads/b.txt"));
    // the other side shows "Downloads": what is let go in its room goes there
    key(
        &mut app,
        Key::Char('d'),
        Modifiers {
            shift: true,
            ..ctrl()
        },
    );
    let other = app.state.sides.other.as_mut().unwrap();
    other.pane.folder = loc(AreaId::Downloads, &[]);
    app.reload();
    app.rebuild().unwrap();
    app.ui.layout();
    let from = row(&mut app, Role::Cell, "c.txt");
    let side = app.ui.rect(node(&app, &Target::Side(true))).unwrap();
    let low = Point::new(side.x + side.w / 2.0, side.y + side.h - 20.0);
    drag(&mut app, from, low);
    assert!(there(&root, "downloads/c.txt") && !there(&root, "documents/c.txt"));
    // and nothing happens in its own room
    let from = row(&mut app, Role::Cell, "Reise");
    drag(&mut app, from, Point::new(from.x + 60.0, from.y + 200.0));
    assert!(there(&root, "documents/Reise") && app.state.dialog.is_none());
}

#[test]
fn a_double_click_opens_the_row_and_a_header_or_checkbox_does_not() {
    let root = filled();
    root.write("documents/Reise/x.txt", b"x");
    let mut app = window(&root, Lang::En, true);
    let twice = |app: &mut App, pos: Point| {
        for _ in 0..2 {
            button(app, pos, true);
            button(app, pos, false);
        }
    };
    let check = row(&mut app, Role::Checkbox, "Reise");
    twice(&mut app, check);
    let table = app.built().items.unwrap();
    let parts = app.ui.a11y_tree();
    let mut heads = parts.iter().filter(|n| n.role == Role::ColumnHeader);
    let head = heads.find(|n| n.id == table).unwrap().rect.center();
    let folder = row(&mut app, Role::Cell, "Reise");
    button(&mut app, folder, true);
    button(&mut app, folder, false);
    twice(&mut app, head);
    assert!(app.state.folder.parts.is_empty(), "still in Documents");
    // the double-click time has passed
    app.ui.advance_to(1_000_000);
    let folder = row(&mut app, Role::Cell, "Reise");
    twice(&mut app, folder);
    assert_eq!(app.state.folder.parts, ["Reise"]);
}

#[test]
fn a_choice_for_an_app_has_no_checkboxes() {
    let root = filled();
    let uri = "files://documents/?pick=file&ticket=0123456789abcdef0123456789abcdef";
    let (mut app, _) = app(&root, Mode::Window, Lang::En, Some(uri));
    assert!(app.state.outside.pick.is_some());
    key(&mut app, Key::Char('2'), ctrl());
    let boxes = |app: &mut App| {
        let parts = app.ui.a11y_tree();
        parts.iter().filter(|n| n.role == Role::Checkbox).count()
    };
    assert_eq!(boxes(&mut app), 0);
    let mut own = window(&root, Lang::En, true);
    assert_eq!(boxes(&mut own), 5, "four items and all of them");
}

#[test]
fn what_leaves_the_window_is_for_another_window_of_files_only() {
    let root = filled();
    let mut from = window(&root, Lang::En, false);
    let (mut to, _) = app(&root, Mode::Window, Lang::En, Some("files://downloads/"));
    to.ui.layout();
    let start = middle(&from, node(&from, &Target::Item("a.txt".into())));
    button(&mut from, start, true);
    let near = Point::new(start.x + 30.0, start.y);
    feed(&mut from, Event::PointerMove { pos: near });
    assert_eq!(from.dragged_out(), None, "still inside");
    let outside = Point::new(1040.0, start.y);
    feed(&mut from, Event::PointerMove { pos: outside });
    let data = from.dragged_out().expect("it left the window");
    button(&mut from, outside, false);
    assert!(there(&root, "documents/a.txt"), "nothing happened here");

    let types = [carry::ITEMS.to_owned()];
    let room = middle(&to, node(&to, &Target::Side(false)));
    // another app that names the same type is not believed
    assert!(!to.drag_over(room, &types, false));
    assert!(!to.drag_over(room, &["text/uri-list".to_owned()], true));
    assert!(!to.drag_landed(room, &types, false));
    to.drag_data(Some(&data)).unwrap();
    assert!(there(&root, "documents/a.txt") && !there(&root, "downloads/a.txt"));
    // Files itself is
    assert!(to.drag_over(room, &types, true));
    to.drag_gone();
    assert!(to.drag_landed(room, &types, true));
    to.drag_data(Some(&data)).unwrap();
    assert!(!there(&root, "documents/a.txt") && there(&root, "downloads/a.txt"));
    // once: the same data again finds no landing
    root.write("documents/a.txt", b"new");
    to.drag_data(Some(&data)).unwrap();
    assert!(there(&root, "documents/a.txt"));
}

#[test]
fn a_new_tab_begins_on_the_start_page() {
    let root = filled();
    let mut app = window(&root, Lang::De, false);
    key(&mut app, Key::Char('t'), ctrl());
    assert_eq!(app.state.sides.over.page, Page::Start);
    let said = |app: &App, i: usize| {
        let tab = node(app, &Target::Tab(i));
        let name = app.ui.a11y_node(tab).unwrap().name.unwrap();
        name.resolve(app.ui.translator()).into_owned()
    };
    assert_eq!(
        (said(&app, 0).as_str(), said(&app, 1).as_str()),
        ("Dokumente", "Start")
    );
    // the first tab still shows its folder
    let first = node(&app, &Target::Tab(0));
    click(&mut app, first);
    assert_eq!(app.state.sides.over.page, Page::Folder);
    node(&app, &Target::Item("a.txt".into()));
    // "Back" on the start page goes to the folder the tab was opened from
    let second = node(&app, &Target::Tab(1));
    click(&mut app, second);
    let back = node(&app, &Target::Back);
    click(&mut app, back);
    node(&app, &Target::Item("a.txt".into()));
}

#[test]
fn a_folder_that_somebody_else_changes_is_shown_as_it_is() {
    let root = filled();
    let mut app = window(&root, Lang::En, false);
    app.state.selected = vec!["b.txt".into()];
    app.rebuild().unwrap();
    let until = |app: &mut App, name: &str, shown: bool| {
        for _ in 0..200 {
            app.poll().unwrap();
            if app.state.item(name).is_some() == shown {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("{name} shown={} for five seconds", !shown);
    };
    root.write("documents/neu.txt", b"new");
    until(&mut app, "neu.txt", true);
    node(&app, &Target::Item("neu.txt".into()));
    assert_eq!(app.state.selected, ["b.txt"], "what is marked stays marked");
    // so quickly after the last change that the folder's time is the same
    let folder = root.path("documents");
    let time = std::fs::metadata(&folder).unwrap().modified().unwrap();
    std::fs::remove_file(folder.join("a.txt")).unwrap();
    let times = std::fs::FileTimes::new().set_modified(time);
    std::fs::File::open(&folder)
        .unwrap()
        .set_times(times)
        .unwrap();
    until(&mut app, "a.txt", false);
    // nothing changes: nothing is built again
    let builds = app.builds();
    for _ in 0..50 {
        app.poll().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert_eq!(app.builds(), builds);
    // while a name is typed the window waits
    let list = app.built().items.unwrap();
    act(&mut app, list, ActionKind::MenuChosen(Command::Rename.id()));
    assert!(app.state.dialog.is_some());
    root.write("documents/spaeter.txt", b"later");
    for _ in 0..60 {
        app.poll().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(app.state.item("spaeter.txt").is_none());
    key(&mut app, Key::Escape, Modifiers::default());
    until(&mut app, "spaeter.txt", true);
}
