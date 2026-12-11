//! The shortcuts as on Windows (DESKTOP-SPEC §5.4): what the compositor does itself
//! (Alt+Tab and back, workspaces, the window to the other display), what it hands to the
//! shell (Super+X and the other Super keys, Print) – also while a menu of the shell has the
//! keyboard –, that no such key or its release reaches an app, and that none of it works
//! while the session is locked.

mod common;

use common::*;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{Edge, Event, Modifiers, Request, Rights, Role, SurfaceId, WindowState};

const SHELL_UID: u32 = 5001;
const LOCK_UID: u32 = 5002;
const APP_UID: u32 = 5003;

const CTRL: u16 = 29;
const SHIFT: u16 = 42;
const ALT: u16 = 56;
const SUPER: u16 = 125;
const TAB: u16 = 15;
const KEY_D: u16 = 32;
const KEY_L: u16 = 38;
const KEY_X: u16 = 45;
const F4: u16 = 62;
const PRINT: u16 = 99;
const PAGE_UP: u16 = 104;
const LEFT: u16 = 105;
const RIGHT: u16 = 106;
const PAGE_DOWN: u16 = 109;

/// A compositor with these displays, the shell with its bar, and an app client.
fn setup(sizes: &[(u32, u32)]) -> (Compositor, Peer, Peer) {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    rights.grant(LOCK_UID, Rights::LOCK_SCREEN);
    let config = Config {
        rights,
        ..test_config()
    };
    let mut comp = compositor(config, sizes);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let role = Role::Panel {
        edge: Edge::Bottom,
        size: 56,
    };
    shell.send(&Request::CreateSurface {
        surface: SurfaceId(1),
        role,
    });
    shell.pump(&mut comp);
    let c = shell.last_configure(SurfaceId(1)).unwrap();
    shell.fill(
        &mut comp,
        SurfaceId(1),
        c.serial,
        (c.width, c.height),
        0x101010,
    );
    let app = Peer::hello_as(&mut comp, APP_UID);
    (comp, shell, app)
}

/// Presses the keys in order and releases them in reverse.
fn chord(comp: &mut Compositor, keys: &[u16]) {
    for &k in keys {
        key(comp, k, true);
    }
    for &k in keys.iter().rev() {
        key(comp, k, false);
    }
}

fn shell_keys(p: &mut Peer, comp: &mut Compositor) -> Vec<(u16, u8)> {
    p.pump(comp);
    p.take()
        .into_iter()
        .filter_map(|e| match e {
            Event::ShellKey {
                code, modifiers, ..
            } => Some((code, modifiers.0)),
            _ => None,
        })
        .collect()
}

/// The key events a client got: (code, state).
fn keys_of(p: &mut Peer, comp: &mut Compositor) -> Vec<(u16, u8)> {
    p.pump(comp);
    p.take()
        .into_iter()
        .filter_map(|e| match e {
            Event::Key { code, state, .. } => Some((code, state)),
            _ => None,
        })
        .collect()
}

fn workspaces(comp: &Compositor) -> (u8, u8) {
    let ws = comp.state.workspaces();
    (ws.current, ws.count)
}

/// The workspace of the window with this surface id.
fn workspace_of(comp: &Compositor, surface: u32) -> u8 {
    let w = comp
        .state
        .windows
        .iter()
        .find(|w| w.key.surface.0 == surface);
    w.unwrap().place.workspace
}

fn lock(comp: &mut Compositor) -> Peer {
    let lock = Peer::hello_as(comp, LOCK_UID);
    chord(comp, &[SUPER, KEY_L]);
    assert!(comp.state.locked());
    lock
}

#[test]
fn super_keys_and_print_go_to_the_shell_and_never_to_the_app() {
    let (mut comp, mut shell, mut app) = setup(&[(800, 600)]);
    app.window(&mut comp, 1, 0xff0000);
    shell_keys(&mut shell, &mut comp);
    keys_of(&mut app, &mut comp);
    // X (quick menu), D, M, S, R, N, Tab, E, I, V, A.
    for code in [KEY_X, KEY_D, 50, 31, 19, 49, TAB, 18, 23, 47, 30] {
        chord(&mut comp, &[SUPER, code]);
        assert_eq!(
            shell_keys(&mut shell, &mut comp),
            vec![(code, Modifiers::SUPER)],
            "Super+{code}"
        );
        let seen = keys_of(&mut app, &mut comp);
        assert!(!seen.iter().any(|(c, _)| *c == code), "{code}: {seen:?}");
    }
    // Super+Shift+S (the screenshot) carries Shift.
    chord(&mut comp, &[SUPER, SHIFT, 31]);
    assert_eq!(
        shell_keys(&mut shell, &mut comp),
        vec![(31, Modifiers::SUPER | Modifiers::SHIFT)]
    );
    // Print needs no Super; held, it is sent once and nothing of it reaches the app.
    key(&mut comp, PRINT, true);
    comp.inject(&[ev(ultar_hal::InputEventKind::Key {
        code: PRINT,
        state: ultar_hal::KeyState::Repeated,
    })]);
    key(&mut comp, PRINT, false);
    assert_eq!(shell_keys(&mut shell, &mut comp), vec![(PRINT, 0)]);
    let seen = keys_of(&mut app, &mut comp);
    assert!(
        !seen.iter().any(|(c, _)| *c == PRINT || *c == 31),
        "{seen:?}"
    );
    // The app still types.
    chord(&mut comp, &[KEY_X]);
    assert_eq!(keys_of(&mut app, &mut comp), vec![(KEY_X, 1), (KEY_X, 0)]);
}

/// The open quick menu has the keyboard: a second Super+X still reaches the shell as its
/// shortcut (which closes the menu) instead of being typed into the menu.
#[test]
fn a_super_key_is_the_shells_shortcut_also_while_its_menu_has_the_keyboard() {
    let (mut comp, mut shell, mut app) = setup(&[(800, 600)]);
    app.window(&mut comp, 1, 0xff0000);
    let menu = SurfaceId(2);
    let role = Role::Popup {
        parent: SurfaceId(1),
        x: 300,
        y: -208,
    };
    shell.send(&Request::CreateSurface {
        surface: menu,
        role,
    });
    shell.pump(&mut comp);
    let serial = shell.last_configure(menu).map_or(0, |c| c.serial);
    shell.fill(&mut comp, menu, serial, (200, 200), 0x00aa00);
    shell.send(&Request::ShellFocus { surface: menu });
    shell.pump(&mut comp);
    shell.take();
    chord(&mut comp, &[SUPER, KEY_X]);
    shell.pump(&mut comp);
    let events = shell.take();
    let shortcut = |e: &Event| matches!(e, Event::ShellKey { code: KEY_X, .. });
    assert_eq!(events.iter().filter(|e| shortcut(e)).count(), 1);
    let typed = |e: &Event| matches!(e, Event::Key { code: KEY_X, .. });
    assert!(!events.iter().any(typed), "X was typed into the menu");
    // Other keys still go to the menu (arrows, Enter, Esc).
    chord(&mut comp, &[108]);
    assert_eq!(keys_of(&mut shell, &mut comp), vec![(108, 1), (108, 0)]);
    assert!(keys_of(&mut app, &mut comp).is_empty());
}

#[test]
fn alt_tab_walks_forward_and_alt_shift_tab_back_without_switching_the_language() {
    let (mut comp, _shell, mut app) = setup(&[(800, 600)]);
    for id in 1..=3 {
        app.window(&mut comp, id, 0x00ff00);
    }
    let top = |comp: &Compositor| comp.state.focus.map(|k| k.surface.0);
    let focus = |comp: &mut Compositor, id: u32| {
        let key = comp.state.windows.iter().find(|w| w.key.surface.0 == id);
        let key = key.unwrap().key;
        comp.state.focus_window(key);
    };
    for id in 1..=3 {
        focus(&mut comp, id);
    }
    keys_of(&mut app, &mut comp);
    // Bottom to top: 1, 2, 3. Alt+Tab: the one below the top; again: back to the top one.
    chord(&mut comp, &[ALT, TAB]);
    assert_eq!(top(&comp), Some(2));
    chord(&mut comp, &[ALT, TAB]);
    assert_eq!(top(&comp), Some(3));
    // Alt+Shift+Tab: the other way round, through all of them.
    for expected in [1, 2, 3, 1] {
        chord(&mut comp, &[ALT, SHIFT, TAB]);
        assert_eq!(top(&comp), Some(expected));
    }
    // Shift first is the same shortcut.
    chord(&mut comp, &[SHIFT, ALT, TAB]);
    assert_eq!(top(&comp), Some(2));
    assert_eq!(comp.state.keyboard.layout_index, 0, "no language switch");
    let seen = keys_of(&mut app, &mut comp);
    assert!(!seen.iter().any(|(c, _)| *c == TAB), "{seen:?}");
    // A minimised window comes back by it (the bottom one is the next the way back).
    let bottom = comp.state.windows[0].key.surface.0;
    comp.state.set_window_state(0, WindowState::Minimized, None);
    chord(&mut comp, &[ALT, SHIFT, TAB]);
    assert_eq!(top(&comp), Some(bottom));
    assert!(comp.state.windows.iter().all(|w| w.visible()));
}

#[test]
fn workspaces_by_key_add_step_and_close() {
    let (mut comp, mut shell, mut app) = setup(&[(800, 600)]);
    app.window(&mut comp, 1, 0xff0000);
    shell_keys(&mut shell, &mut comp);
    keys_of(&mut app, &mut comp);
    // Super+Ctrl+D: a new workspace, shown; a window opened there lives there.
    chord(&mut comp, &[SUPER, CTRL, KEY_D]);
    assert_eq!(workspaces(&comp), (1, 2));
    app.window(&mut comp, 2, 0x00ff00);
    assert_eq!((workspace_of(&comp, 1), workspace_of(&comp, 2)), (0, 1));
    chord(&mut comp, &[SUPER, CTRL, KEY_D]);
    app.window(&mut comp, 3, 0x0000ff);
    assert_eq!(workspaces(&comp), (2, 3));
    // Super+Ctrl+Left / Right step and stop at the ends; Super+PageUp / PageDown too.
    chord(&mut comp, &[SUPER, CTRL, RIGHT]);
    assert_eq!(workspaces(&comp), (2, 3));
    chord(&mut comp, &[SUPER, CTRL, LEFT]);
    assert_eq!(workspaces(&comp), (1, 3));
    chord(&mut comp, &[SUPER, PAGE_UP]);
    chord(&mut comp, &[SUPER, CTRL, LEFT]);
    assert_eq!(workspaces(&comp), (0, 3));
    chord(&mut comp, &[SUPER, PAGE_DOWN]);
    assert_eq!(workspaces(&comp), (1, 3));
    // Super+Ctrl+F4 closes the shown one: its window joins the one before, the later
    // workspace moves up.
    chord(&mut comp, &[SUPER, CTRL, F4]);
    assert_eq!(workspaces(&comp), (0, 2));
    let places = [1, 2, 3].map(|id| workspace_of(&comp, id));
    assert_eq!(places, [0, 0, 1]);
    // The first one closed: the next one's windows join its own.
    chord(&mut comp, &[SUPER, CTRL, F4]);
    assert_eq!(workspaces(&comp), (0, 1));
    assert!([1, 2, 3].iter().all(|id| workspace_of(&comp, *id) == 0));
    assert!(comp.state.windows.iter().all(|w| w.visible()));
    // The only workspace stays.
    chord(&mut comp, &[SUPER, CTRL, F4]);
    assert_eq!(workspaces(&comp), (0, 1));
    // None of these keys went to the shell or to an app, and no window was closed.
    assert!(shell_keys(&mut shell, &mut comp).is_empty());
    app.pump(&mut comp);
    let events = app.take();
    let used = [KEY_D, F4, LEFT, RIGHT, PAGE_UP, PAGE_DOWN];
    let leaked = |e: &Event| matches!(e, Event::Key { code, .. } if used.contains(code));
    assert!(!events.iter().any(leaked));
    let closing = |e: &Event| matches!(e, Event::CloseRequested { .. });
    assert!(!events.iter().any(closing));
}

#[test]
fn super_shift_arrow_moves_the_window_to_the_other_display() {
    let (mut comp, _shell, mut app) = setup(&[(800, 600), (1024, 768)]);
    app.window(&mut comp, 1, 0xff0000);
    let on = |comp: &Compositor| {
        let frame = comp.state.windows[0].frame;
        comp.state.window_output(frame).unwrap()
    };
    let rect = |comp: &Compositor, id| comp.state.layout.get(id).unwrap().logical_rect();
    let first = on(&comp);
    let size = (comp.state.windows[0].frame.w, comp.state.windows[0].frame.h);
    chord(&mut comp, &[SUPER, SHIFT, RIGHT]);
    let other = on(&comp);
    assert_ne!(other, first, "it went to the other display");
    let frame = comp.state.windows[0].frame;
    assert_eq!((frame.w, frame.h), size, "its size stays");
    assert_eq!(
        rect(&comp, other).intersect(&frame),
        Some(frame),
        "whole on it"
    );
    assert_eq!(comp.state.windows[0].snap, None, "no snap by this key");
    // Around the end and back by the other arrow.
    chord(&mut comp, &[SUPER, SHIFT, RIGHT]);
    assert_eq!(on(&comp), first);
    chord(&mut comp, &[SUPER, SHIFT, LEFT]);
    assert_eq!(on(&comp), other);
    // A maximised window is maximised on the other display.
    comp.state.set_window_state(0, WindowState::Maximized, None);
    chord(&mut comp, &[SUPER, SHIFT, LEFT]);
    assert_eq!(comp.state.windows[0].state, WindowState::Maximized);
    app.pump(&mut comp);
    let c = app.last_configure(SurfaceId(1)).unwrap();
    assert_eq!(c.state, WindowState::Maximized);
    app.draw(&mut comp, SurfaceId(1), 0xff0000);
    assert_eq!(on(&comp), first);
    assert_eq!(comp.state.windows[0].frame, comp.state.work_area(first));
    let seen = keys_of(&mut app, &mut comp);
    assert!(!seen.iter().any(|(c, _)| [LEFT, RIGHT].contains(c)));
    // One display: the key is used, nothing moves.
    let (mut comp, mut shell, mut app) = setup(&[(800, 600)]);
    app.window(&mut comp, 1, 0xff0000);
    let before = comp.state.windows[0].frame;
    shell_keys(&mut shell, &mut comp);
    chord(&mut comp, &[SUPER, SHIFT, RIGHT]);
    assert_eq!(comp.state.windows[0].frame, before);
    assert_eq!(comp.state.windows[0].snap, None);
    assert!(shell_keys(&mut shell, &mut comp).is_empty());
}

/// Fail closed: under the lock no shortcut does anything and the shell hears of none.
#[test]
fn nothing_of_it_works_while_locked() {
    let (mut comp, mut shell, mut app) = setup(&[(800, 600), (1024, 768)]);
    app.window(&mut comp, 1, 0xff0000);
    app.window(&mut comp, 2, 0x00ff00);
    chord(&mut comp, &[SUPER, CTRL, KEY_D]);
    app.window(&mut comp, 3, 0x0000ff);
    chord(&mut comp, &[SUPER, CTRL, LEFT]);
    let _lock = lock(&mut comp);
    shell_keys(&mut shell, &mut comp);
    keys_of(&mut app, &mut comp);
    let picture = |comp: &Compositor| {
        let place =
            |w: &ultar_compositor::state::Window| (w.key, w.frame, w.state, w.place.workspace);
        let windows: Vec<_> = comp.state.windows.iter().map(place).collect();
        (windows, comp.state.focus, workspaces(comp))
    };
    let before = picture(&comp);
    for keys in [
        &[SUPER, KEY_X][..],
        &[SUPER, KEY_D],
        &[SUPER, 50],
        &[SUPER, TAB],
        &[SUPER, 31],
        &[SUPER, SHIFT, 31],
        &[PRINT],
        &[SUPER],
        &[ALT, TAB],
        &[ALT, SHIFT, TAB],
        &[ALT, F4],
        &[SUPER, CTRL, KEY_D],
        &[SUPER, CTRL, RIGHT],
        &[SUPER, CTRL, F4],
        &[SUPER, PAGE_DOWN],
        &[SUPER, SHIFT, RIGHT],
        &[SUPER, LEFT],
    ] {
        chord(&mut comp, keys);
        assert_eq!(picture(&comp), before, "{keys:?}");
        assert!(shell_keys(&mut shell, &mut comp).is_empty(), "{keys:?}");
    }
    app.pump(&mut comp);
    let events = app.take();
    let touched = |e: &Event| matches!(e, Event::Key { .. } | Event::CloseRequested { .. });
    assert!(!events.iter().any(touched), "{events:?}");
}

/// The home key of a TV remote control (`KEY_HOMEPAGE`, its `KEY_HOME` as the HAL reports it)
/// belongs to the shell: it goes home from any app, the app sees neither it nor its repeat
/// and release, and while the session is locked it is not the shell's.
#[test]
fn the_home_key_of_a_remote_goes_to_the_shell_and_never_to_the_app() {
    const HOME: u16 = 172;
    let (mut comp, mut shell, mut app) = setup(&[(800, 600)]);
    app.window(&mut comp, 1, 0xff0000);
    shell_keys(&mut shell, &mut comp);
    keys_of(&mut app, &mut comp);
    key(&mut comp, HOME, true);
    comp.inject(&[ev(ultar_hal::InputEventKind::Key {
        code: HOME,
        state: ultar_hal::KeyState::Repeated,
    })]);
    key(&mut comp, HOME, false);
    assert_eq!(shell_keys(&mut shell, &mut comp), vec![(HOME, 0)]);
    assert!(keys_of(&mut app, &mut comp).is_empty());
    let _lock = lock(&mut comp);
    shell_keys(&mut shell, &mut comp);
    chord(&mut comp, &[HOME]);
    assert!(shell_keys(&mut shell, &mut comp).is_empty());
}
