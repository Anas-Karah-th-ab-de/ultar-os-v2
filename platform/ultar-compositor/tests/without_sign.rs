//! Windows that open without the person's sign (docs/archiv/integration/ultar-compositor.md, "Focus"):
//! they never cover what somebody works in – they open right behind it, the shell's list says
//! that they wait, and they wait until somebody turns to them. With the sign a window comes to
//! the front with the keyboard; for a person who asked in another way than by a press on one of
//! its surfaces, only the shell vouches, and not while the session is locked.

mod common;

use common::*;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{
    Edge, Event, OutputId, Request, Rights, Role, ShellWindow, SurfaceId, WindowAction, WindowState,
};

const SHELL_UID: u32 = 5001;
const LOCK_UID: u32 = 5002;
const KEY_A: u16 = 30;
/// The colours of the two windows.
const USED: u32 = 0x20_4060;
const NEW: u32 = 0xc0_8020;

fn setup() -> (Compositor, Peer) {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    rights.grant(LOCK_UID, Rights::LOCK_SCREEN);
    let config = Config {
        rights,
        ..test_config()
    };
    let mut comp = compositor(config, &[(1280, 800)]);
    let shell = Peer::hello_as(&mut comp, SHELL_UID);
    (comp, shell)
}

/// The window of an app, shown.
fn open(comp: &mut Compositor, app: &str, uid: u32, color: u32) -> Peer {
    let mut peer = Peer::hello_app(comp, uid, app);
    peer.window(comp, 1, color);
    peer
}

/// The apps of the windows, bottom to top.
fn stack(comp: &Compositor) -> Vec<String> {
    let app =
        |w: &ultar_compositor::state::Window| comp.state.clients[&w.key.client].app_id.clone();
    comp.state.windows.iter().map(app).collect()
}

/// The app that has the keyboard.
fn used(comp: &Compositor) -> Option<String> {
    let client = comp.state.focus?.client;
    Some(comp.state.clients[&client].app_id.clone())
}

/// The window of `app` as the shell was told last.
fn told(comp: &mut Compositor, shell: &mut Peer, app: &str) -> ShellWindow {
    shell.pump(comp);
    let list = shell.events.iter().rev().find_map(|e| match e {
        Event::WindowsChanged { windows } => Some(windows.clone()),
        _ => None,
    });
    let list = list.expect("a window list");
    list.into_iter()
        .find(|w| w.app_id == app)
        .expect("in the list")
}

/// The colour in the middle of the window of `app`.
fn middle(comp: &mut Compositor, app: &str) -> u32 {
    comp.render_now();
    let state = &comp.state;
    let window = state
        .windows
        .iter()
        .find(|w| state.clients[&w.key.client].app_id == app);
    let content = window.expect("the window").content();
    let f = comp.frame(OutputId(0)).unwrap();
    let (x, y) = (content.x + content.w / 2, content.y + content.h / 2);
    f.data()[(y as u32 * f.width() + x as u32) as usize] & 0xff_ffff
}

fn act(comp: &mut Compositor, shell: &mut Peer, window: u32, action: WindowAction) {
    shell.send(&Request::WindowAction { window, action });
    shell.pump(comp);
    assert_eq!(shell.error(), None);
}

/// Asks for a token without a serial and answers it (0: refused).
fn vouched(comp: &mut Compositor, peer: &mut Peer) -> u64 {
    peer.events.clear();
    peer.send(&Request::RequestActivation { serial: 0 });
    peer.pump(comp);
    let token = peer.events.iter().find_map(|e| match e {
        Event::ActivationToken { token } => Some(*token),
        _ => None,
    });
    token.expect("an answer")
}

/// The window of an app that was started with `token`.
fn open_with(comp: &mut Compositor, app: &str, uid: u32, token: u64) -> Peer {
    let mut peer = Peer::hello_app(comp, uid, app);
    let surface = SurfaceId(1);
    peer.send(&Request::CreateSurface {
        surface,
        role: Role::Toplevel,
    });
    peer.send(&Request::Activate { surface, token });
    peer.pump(comp);
    peer.draw(comp, surface, NEW);
    peer
}

#[test]
fn a_window_without_a_sign_opens_behind_the_one_in_use_and_waits() {
    let (mut comp, mut shell) = setup();
    let _first = open(&mut comp, "below", 20001, 0x10_1010);
    comp.state.set_focus(None);
    let mut editor = open(&mut comp, "editor", 20002, USED);
    assert_eq!(used(&comp).as_deref(), Some("editor"), "nothing was in use");
    let mut new = open(&mut comp, "new", 20003, NEW);
    assert_eq!(stack(&comp), ["below", "new", "editor"], "right behind it");
    assert_eq!(used(&comp).as_deref(), Some("editor"));
    // it covers nothing of what the person writes in, and gets none of their keys
    assert_eq!(middle(&mut comp, "editor"), USED);
    editor.take();
    new.take();
    key(&mut comp, KEY_A, true);
    key(&mut comp, KEY_A, false);
    editor.pump(&mut comp);
    new.pump(&mut comp);
    assert_eq!((editor.take_keys(), new.take_keys()), (2, 0));
    // the bar learns that it waits
    let window = told(&mut comp, &mut shell, "new");
    assert!(window.waiting && !window.focused);
    assert!(!told(&mut comp, &mut shell, "editor").waiting);
    // the person turns to it
    act(&mut comp, &mut shell, window.id, WindowAction::Activate);
    assert_eq!(stack(&comp), ["below", "editor", "new"]);
    assert_eq!(used(&comp).as_deref(), Some("new"));
    assert_eq!(middle(&mut comp, "new"), NEW);
    assert!(!told(&mut comp, &mut shell, "new").waiting);
}

#[test]
fn a_window_put_away_or_reached_by_a_click_waits_no_more() {
    let (mut comp, mut shell) = setup();
    let _editor = open(&mut comp, "editor", 20001, USED);
    let _new = open(&mut comp, "new", 20002, NEW);
    let window = told(&mut comp, &mut shell, "new");
    assert!(window.waiting);
    act(&mut comp, &mut shell, window.id, WindowAction::Minimize);
    assert!(!told(&mut comp, &mut shell, "new").waiting, "put away");
    let _third = open(&mut comp, "third", 20003, NEW);
    assert!(told(&mut comp, &mut shell, "third").waiting);
    let third = comp.state.windows[comp.state.windows.len() - 2].frame;
    let editor = comp.state.windows.last().unwrap().frame;
    assert!(
        third.max_x() > editor.max_x(),
        "it shows beside the one in use"
    );
    click(
        &mut comp,
        f64::from(third.max_x() - 4),
        f64::from(third.max_y() - 4),
    );
    assert_eq!(used(&comp).as_deref(), Some("third"));
    assert!(!told(&mut comp, &mut shell, "third").waiting);
}

#[test]
fn with_nothing_in_use_a_window_gets_the_keyboard() {
    let (mut comp, mut shell) = setup();
    let _editor = open(&mut comp, "editor", 20001, USED);
    let id = told(&mut comp, &mut shell, "editor").id;
    act(&mut comp, &mut shell, id, WindowAction::Minimize);
    assert_eq!(used(&comp), None);
    let _new = open(&mut comp, "new", 20002, NEW);
    assert_eq!(used(&comp).as_deref(), Some("new"));
    assert!(!told(&mut comp, &mut shell, "new").waiting);
}

/// An app that shows its put-away window again by itself does not come over the one in use
/// either.
#[test]
fn a_window_that_comes_back_by_itself_comes_back_behind() {
    let (mut comp, mut shell) = setup();
    let _editor = open(&mut comp, "editor", 20001, USED);
    let mut player = open(&mut comp, "player", 20002, NEW);
    let id = told(&mut comp, &mut shell, "player").id;
    act(&mut comp, &mut shell, id, WindowAction::Activate);
    act(&mut comp, &mut shell, id, WindowAction::Minimize);
    assert_eq!(
        stack(&comp),
        ["editor", "player"],
        "put away, still above in the list"
    );
    assert_eq!(used(&comp).as_deref(), Some("editor"));
    player.send(&Request::SetState {
        surface: SurfaceId(1),
        state: WindowState::Normal,
    });
    player.pump(&mut comp);
    assert_eq!(player.error(), None);
    assert_eq!(comp.state.windows[0].state, WindowState::Normal);
    assert_eq!(stack(&comp), ["player", "editor"]);
    assert_eq!(used(&comp).as_deref(), Some("editor"));
    assert_eq!(middle(&mut comp, "editor"), USED);
    assert!(told(&mut comp, &mut shell, "player").waiting);
}

#[test]
fn the_shell_vouches_for_a_person_who_asked_in_another_way() {
    let (mut comp, mut shell) = setup();
    let mut editor = open(&mut comp, "editor", 20001, USED);
    let token = vouched(&mut comp, &mut shell);
    assert_ne!(token, 0);
    let _new = open_with(&mut comp, "new", 20002, token);
    assert_eq!(stack(&comp), ["editor", "new"]);
    assert_eq!(used(&comp).as_deref(), Some("new"));
    assert!(!told(&mut comp, &mut shell, "new").waiting);
    // a sign is good for one window
    let _again = open_with(&mut comp, "again", 20003, token);
    assert_eq!(stack(&comp), ["editor", "again", "new"]);
    // and nobody but the shell gets one without the person's press
    assert_eq!(vouched(&mut comp, &mut editor), 0);
    assert_eq!(editor.error(), None);
}

#[test]
fn a_sign_from_before_the_person_turned_elsewhere_brings_nothing_to_the_front() {
    let (mut comp, mut shell) = setup();
    let _editor = open(&mut comp, "editor", 20001, USED);
    let _mail = open(&mut comp, "mail", 20002, NEW);
    let token = vouched(&mut comp, &mut shell);
    let mail = comp.state.windows[0].frame;
    click(
        &mut comp,
        f64::from(mail.max_x() - 4),
        f64::from(mail.max_y() - 4),
    );
    assert_eq!(used(&comp).as_deref(), Some("mail"));
    let _new = open_with(&mut comp, "new", 20003, token);
    assert_eq!(used(&comp).as_deref(), Some("mail"));
    assert_eq!(stack(&comp), ["editor", "new", "mail"]);
    assert!(told(&mut comp, &mut shell, "new").waiting);
}

#[test]
fn nobody_vouches_while_the_session_is_locked() {
    let (mut comp, mut shell) = setup();
    let mut lock = Peer::hello_as(&mut comp, LOCK_UID);
    lock.window_role(&mut comp, 1, Role::Lock, 0x20_2020);
    assert!(comp.state.locked());
    assert_eq!(vouched(&mut comp, &mut shell), 0);
    lock.send(&Request::Unlock {
        surface: SurfaceId(1),
    });
    lock.pump(&mut comp);
    assert_ne!(vouched(&mut comp, &mut shell), 0);
}

/// On the phone every window fills the screen: the app in front stays the one that is seen.
#[test]
fn on_the_phone_the_app_in_front_stays() {
    let (mut comp, mut shell) = setup();
    for (id, edge) in [(1, Edge::Top), (2, Edge::Bottom)] {
        shell.window_role(&mut comp, id, Role::Panel { edge, size: 32 }, 0x10_1010);
    }
    shell.send(&Request::SetPhoneMode { on: true });
    shell.pump(&mut comp);
    let _chat = open(&mut comp, "chat", 20001, USED);
    let _new = open(&mut comp, "new", 20002, NEW);
    assert_eq!(stack(&comp), ["new", "chat"]);
    assert_eq!(middle(&mut comp, "new"), USED, "the chat covers it");
    assert!(told(&mut comp, &mut shell, "new").waiting);
}
