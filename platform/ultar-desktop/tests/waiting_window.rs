//! A window that opened behind the one in use, without the person's sign
//! (docs/archiv/integration/ultar-compositor.md): its app's tile in the bar and in the dock carries the
//! mark and says it, and a click or the tile's number brings that very window. A press on an
//! app's notification is remembered for the window its sender opens for it (`shell.sign`).
//! `ULTAR_UPDATE_SNAPSHOTS=1` writes the references.

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::notify::{Action, Body, Post, Posted};
use ultar_desktop::model::Open;
use ultar_desktop::shell::{Effect, Outcome};
use ultar_desktop::view::{Target, View};
use ultar_i18n::Lang;
use ultar_surface::proto::WindowAction;
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Widget;

/// The tile of the terminal, which has two windows here: the second waits.
const TERMINAL: Target = Target::App(2);
const FILES: Target = Target::App(0);

fn desk(lang: Lang, theme: ThemeKind) -> ultar_desktop::model::Desktop {
    let mut d = board_desktop(lang, theme);
    let mut second = window(7, "org.ultar.terminal", "second", false);
    second.waiting = true;
    d.windows.insert(1, second);
    d
}

/// Whether the tile of `target` carries the mark, and its accessible name.
fn tile(view: &View, target: &Target, lang: Lang) -> (bool, String) {
    let node = view.node(target).expect("the tile");
    let marked = match view.ui.widget(node) {
        Some(Widget::Brick(brick)) => brick.calls,
        other => panic!("no tile: {other:?}"),
    };
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let name = view.ui.a11y_node(node).and_then(|n| n.name);
    (marked, name.expect("a name").resolve(&tr).into_owned())
}

#[test]
fn the_tile_carries_the_mark_and_says_it() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let mut h = Harness::with(desk(lang, ThemeKind::Dark), lang, ThemeKind::Dark);
        let (marked, name) = tile(&h.bar, &TERMINAL, lang);
        assert!(marked && !tile(&h.bar, &FILES, lang).0, "{lang:?}");
        // somebody turned to it: it runs, and nothing waits any more
        h.shell.d.windows.iter_mut().for_each(|w| w.waiting = false);
        h.apply(Outcome::surfaces());
        let (marked, runs) = tile(&h.bar, &TERMINAL, lang);
        assert!(!marked, "{lang:?}");
        assert!(
            name != runs && !name.contains("desk."),
            "{lang:?}: {name} / {runs}"
        );
    }
}

#[test]
fn the_dock_marks_it_too() {
    let d = desk(Lang::Ar, ThemeKind::Dark);
    let shape = ultar_desktop::model::Shape::TOP;
    let h = Harness::shaped(d, Lang::Ar, ThemeKind::Dark, shape, SCREEN);
    let dock = h.second.as_ref().expect("the dock");
    assert!(tile(dock, &TERMINAL, Lang::Ar).0 && !tile(dock, &FILES, Lang::Ar).0);
}

#[test]
fn a_click_and_the_tiles_number_bring_the_window_that_waits() {
    let mut h = Harness::with(desk(Lang::En, ThemeKind::Dark), Lang::En, ThemeKind::Dark);
    let brought = vec![Effect::Window(7, WindowAction::Activate)];
    h.click_bar(TERMINAL);
    assert_eq!(h.take(), brought);
    assert_eq!(h.shell.d.open, Open::None, "no list to choose from");
    const KEY_3: u16 = 4;
    assert_eq!(h.shell.on_shell_key_with(KEY_3, false).effects, brought);
}

#[test]
fn a_press_on_a_notification_is_remembered_once_for_its_sender() {
    let mut d = board_desktop(Lang::En, ThemeKind::Dark);
    d.notes.add(Posted {
        id: 7,
        timestamp_ms: BOARD_MS,
        sender: "app.store".into(),
        post: Post {
            urgency: Default::default(),
            category: Default::default(),
            app_id: "org.ultar.store".into(),
            title: ultar_bus::Text::key("desk.cal.notes"),
            body: Body::Empty,
            actions: vec![Action {
                id: "show".into(),
                label: ultar_bus::Text::key("desk.menu.open"),
            }],
        },
        show: Default::default(),
    });
    let mut h = Harness::with(d.clone(), Lang::En, ThemeKind::Dark);
    assert_eq!(h.shell.d.notes.take_pressed(), None);
    // in the banner
    let _ = h.shell.note_action(7, 0);
    assert_eq!(h.shell.d.notes.take_pressed().as_deref(), Some("app.store"));
    assert_eq!(h.shell.d.notes.take_pressed(), None);
    // in the calendar's list
    let mut h = Harness::with(d, Lang::En, ThemeKind::Dark);
    h.click_bar(Target::Clock);
    h.click_popup(Target::NoteAction(7, 0));
    assert_eq!(h.shell.d.notes.take_pressed().as_deref(), Some("app.store"));
}

#[test]
fn the_mark_looks_as_designed() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut h = Harness::with(desk(lang, theme), lang, theme);
        let size = Size::new(SCREEN.w, 56.0);
        let mut bar = blank_of(theme, size);
        over(&mut bar, &mut h.bar, size, (0, 0));
        check("bar-waiting", lang, theme, &bar, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
