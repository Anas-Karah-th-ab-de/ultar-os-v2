//! Files on a TV box (`Ui::set_remote`): the remote control alone reaches every place, the
//! bar and every file; OK opens a folder, Back leaves it.

mod common;

use common::*;
use ultar_files::action::Target;
use ultar_files::fs::AreaId;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::event::{Action, Event, Key, Modifiers};
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::Widget;

/// A key as the window feeds it: the widgets first, the app's shortcuts for what they left.
fn press(app: &mut App, key: Key) {
    let event = Event::Key {
        key,
        modifiers: Modifiers::default(),
    };
    let response = app.ui.handle(event);
    let mut actions: Vec<Action> = response.actions.clone();
    actions.extend(app.ui.take_actions());
    app.actions(actions, true).unwrap();
    if !response.consumed {
        app.keys(vec![event]).unwrap();
    }
    // the frame the window paints after every event
    let size = app.ui.size();
    let mut canvas = Canvas::new(size.w as u32, size.h as u32, PixelFormat::Rgba8).unwrap();
    app.ui.paint_all(&mut canvas);
}

fn go(app: &mut App, with: Key, target: NodeId) {
    for _ in 0..200 {
        if app.ui.focused() == Some(target) {
            return;
        }
        press(app, with);
    }
    panic!("{target:?} is not reached with {with:?}");
}

fn folder() -> Root {
    let root = Root::new();
    root.write("documents/a.txt", b"x");
    root.write("documents/sub/b.txt", b"x");
    root.write("documents/zeta.txt", b"x");
    root
}

fn open(root: &Root) -> App {
    let (mut app, _fake) = app(root, Mode::Window, Lang::En, Some("files://documents"));
    app.ui.set_remote(true);
    app
}

#[test]
fn down_passes_the_places_the_bar_and_every_file() {
    let root = folder();
    let mut app = open(&root);
    let order = app.ui.focus_order();
    assert!(
        !order
            .iter()
            .any(|id| matches!(app.ui.widget(*id), Some(Widget::Scroll(_)))),
        "the lists are no stops"
    );
    let mut passed = Vec::new();
    for _ in 0..order.len() {
        press(&mut app, Key::ArrowDown);
        passed.push(app.ui.focused().unwrap());
    }
    assert_eq!(passed, order, "one press, one stop");
    for name in ["sub", "a.txt", "zeta.txt"] {
        let tile = node(&app, &Target::Item(name.into()));
        assert!(order.contains(&tile), "{name}");
    }
    let search = node(&app, &Target::Search);
    go(&mut app, Key::ArrowUp, search);
    assert!(app.ui.text_parked(), "the search field is only passed");
    assert_eq!(
        app.state.folder,
        loc(AreaId::Documents, &[]),
        "nothing was opened on the way"
    );
}

#[test]
fn ok_opens_a_folder_and_back_leaves_it() {
    let root = folder();
    let mut app = open(&root);
    let tile = node(&app, &Target::Item("sub".into()));
    go(&mut app, Key::ArrowDown, tile);
    press(&mut app, Key::Enter);
    assert_eq!(app.state.folder, loc(AreaId::Documents, &["sub"]));
    assert!(app.ui.is_remote(), "the window was built again");
    assert!(app.ui.focused().is_some(), "and the focus is not lost");
    let file = node(&app, &Target::Item("b.txt".into()));
    go(&mut app, Key::ArrowDown, file);
    press(&mut app, Key::Escape);
    assert_eq!(
        app.state.folder,
        loc(AreaId::Documents, &[]),
        "Back: one level up"
    );
    press(&mut app, Key::Escape);
    assert_eq!(
        app.state.folder,
        loc(AreaId::Documents, &[]),
        "the place itself is the top"
    );
}

#[test]
fn without_a_remote_control_escape_stays_in_the_folder() {
    let root = folder();
    let (mut app, _fake) = app(&root, Mode::Window, Lang::En, Some("files://documents/sub"));
    assert_eq!(app.state.folder, loc(AreaId::Documents, &["sub"]));
    press(&mut app, Key::Escape);
    assert_eq!(app.state.folder, loc(AreaId::Documents, &["sub"]));
}
