//! The button "Open" of a notification (`notify::OPEN_APP`, posted for Android apps by the
//! service for programs of other systems): the shell opens the app like a click on it – its
//! window comes to the front, an app without a window is started – and tells the sender. An
//! app the launcher holds in its light sleep goes on by either (docs/OFFEN-PLAN.md 3.2 d).

mod common;

use common::*;
use ultar_bus::messages::notify::{Action, Body, Post, Posted, OPEN_APP};
use ultar_desktop::model::services::Call;
use ultar_desktop::shell::{Effect, Opening};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_surface::proto::WindowAction;
use ultar_ui::tokens::ThemeKind;

const CHAT: &str = "foreign.apk-chat";

/// A desktop with one notification (id 7) of [`CHAT`]; `shown`: a window of it is there.
fn desk(shown: bool) -> Harness {
    let mut d = board_desktop(Lang::Ar, ThemeKind::Dark);
    if shown {
        d.windows.push(window(77, CHAT, "chat", false));
    }
    let action = |id: &str| Action {
        id: id.into(),
        label: ultar_bus::Text::key("desk.menu.open"),
    };
    d.notes.add(Posted {
        id: 7,
        timestamp_ms: BOARD_MS,
        sender: "system.foreign".into(),
        post: Post {
            urgency: Default::default(),
            category: Default::default(),
            app_id: CHAT.into(),
            title: ultar_bus::Text::key("desk.cal.notes"),
            body: Body::Verbatim("x".into()),
            actions: vec![action(OPEN_APP), action("reply")],
        },
        show: Default::default(),
    });
    Harness::with(d, Lang::Ar, ThemeKind::Dark)
}

fn told(action: &str) -> Effect {
    Effect::Service(Call::NoteAction(7, action.into()))
}

fn start() -> Effect {
    Effect::Launch {
        app: CHAT.into(),
        open: Opening::start(),
    }
}

/// The same effects in either order.
fn both(mut found: Vec<Effect>, wanted: [Effect; 2]) {
    assert_eq!(found.len(), 2, "{found:?}");
    for effect in wanted {
        let at = found.iter().position(|e| *e == effect);
        assert!(at.is_some(), "{effect:?} is missing in {found:?}");
        found.remove(at.unwrap());
    }
}

#[test]
fn open_in_the_panel_starts_an_app_without_a_window_and_tells_the_sender() {
    let mut h = desk(false);
    h.click_bar(Target::Clock);
    h.take();
    h.click_popup(Target::NoteAction(7, 0));
    both(h.take(), [told(OPEN_APP), start()]);
    assert!(h.shell.d.notes.list().iter().all(|n| n.id != 7));
}

#[test]
fn open_on_the_banner_brings_the_window_to_the_front() {
    let mut h = desk(true);
    let out = h.shell.note_action(7, 0);
    h.apply(out);
    let front = Effect::Window(77, WindowAction::Activate);
    both(h.take(), [told(OPEN_APP), front]);
}

#[test]
fn another_button_opens_nothing() {
    let mut h = desk(true);
    let out = h.shell.note_action(7, 1);
    h.apply(out);
    assert_eq!(h.take(), vec![told("reply")]);
}
