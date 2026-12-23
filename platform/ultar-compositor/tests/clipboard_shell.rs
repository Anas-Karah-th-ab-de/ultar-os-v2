//! The desktop shell reads the clipboard for the helper's tab "about the selection"
//! (OFFEN-PLAN 5.2a): by its right, on a press of the person. When the keyboard is elsewhere by
//! then, or a password field's content is on the clipboard, it gets nothing and keeps its
//! connection; an ordinary app without the focus is still refused.

mod common;

use common::*;
use ultar_compositor::config::RightsTable;
use ultar_compositor::{Compositor, Config};
use ultar_surface::proto::{ErrorCode, Event, Request};

const SHELL: u32 = 816;
const TEXT: &str = "text/plain;charset=utf-8";

fn config() -> Config {
    Config {
        lang: ultar_ui::Lang::En,
        inline_only: true,
        cursor: false,
        rights: RightsTable::parse("816 = \"ui.shell\"\n").unwrap(),
        ..Config::default()
    }
}

fn focus(comp: &mut Compositor, window: usize) {
    let key = comp.state.windows[window].key;
    comp.state.focus_window(key);
}

fn serial(peer: &mut Peer, comp: &mut Compositor) -> u32 {
    key(comp, 47, true);
    peer.pump(comp);
    let pressed = peer.take().into_iter().rev().find_map(|e| match e {
        Event::Key {
            serial, state: 1, ..
        } => Some(serial),
        _ => None,
    });
    key(comp, 47, false);
    pressed.expect("key delivered")
}

fn read(peer: &mut Peer, comp: &mut Compositor, serial: u32) {
    let mime = TEXT.to_owned();
    peer.send(&Request::ReadSelection { serial, mime });
    peer.pump(comp);
}

/// `app` (window 0, focused) copies; `password`: from a password field.
fn copy(app: &mut Peer, comp: &mut Compositor, password: bool) {
    let surface = comp.state.windows[0].key.surface;
    app.send(&Request::TextInput {
        surface,
        enabled: password,
        purpose: if password { 2 } else { 0 },
    });
    app.pump(comp);
    let serial = serial(app, comp);
    let mimes = vec![TEXT.to_owned()];
    app.send(&Request::SetSelection { serial, mimes });
    app.pump(comp);
}

fn asked(app: &mut Peer, comp: &mut Compositor) -> bool {
    app.pump(comp);
    let asks = |e: &Event| matches!(e, Event::SendRequest { .. });
    app.take().iter().any(asks)
}

fn cancelled(peer: &mut Peer) -> bool {
    let events = peer.take();
    let gone = |e: &Event| matches!(e, Event::TransferCancelled { .. });
    events.iter().any(gone) && !events.iter().any(|e| matches!(e, Event::Error { .. }))
}

fn both(comp: &mut Compositor) -> (Peer, Peer) {
    let mut app = Peer::hello(comp);
    app.window(comp, 1, 0x0000ff);
    let mut shell = Peer::hello_as(comp, SHELL);
    shell.window(comp, 1, 0x00ff00);
    (app, shell)
}

#[test]
fn the_shell_reads_what_was_copied_but_never_a_password() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let (mut app, mut shell) = both(&mut comp);
    focus(&mut comp, 0);
    copy(&mut app, &mut comp, false);
    focus(&mut comp, 1);
    let s = serial(&mut shell, &mut comp);
    read(&mut shell, &mut comp, s);
    assert!(asked(&mut app, &mut comp), "the owner is asked for the text");

    focus(&mut comp, 0);
    copy(&mut app, &mut comp, true);
    app.take();
    focus(&mut comp, 1);
    let s = serial(&mut shell, &mut comp);
    shell.take();
    read(&mut shell, &mut comp, s);
    assert!(cancelled(&mut shell));
    assert!(!asked(&mut app, &mut comp), "the password's owner is not asked");
}

#[test]
fn without_the_focus_the_shell_gets_nothing_and_an_app_is_refused() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let (mut app, mut shell) = both(&mut comp);
    focus(&mut comp, 1);
    let s = serial(&mut shell, &mut comp);
    focus(&mut comp, 0);
    read(&mut shell, &mut comp, s);
    assert!(cancelled(&mut shell));
    let clients = comp.state.clients.len();
    assert_eq!(clients, 2, "the shell is still connected");

    let s = serial(&mut app, &mut comp);
    focus(&mut comp, 1);
    read(&mut app, &mut comp, s);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
}
