//! Switching the input language with Ctrl+Shift and Alt+Shift as on Windows (COMPOSITOR.md
//! §7, DESKTOP-SPEC `shell.kbd`): either order, left and right keys, once per grip, never
//! when another key was part of the grip, also on the lock screen, only the combination
//! `keyboard.switch_shortcut` leaves, nothing with one language – and the bar and the lock
//! screen hear of every switch.

mod common;

use common::*;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{Edge, Event, Request, Rights, Role, SurfaceId, SwitchShortcut};

const SHELL_UID: u32 = 5001;
const LOCK_UID: u32 = 5002;
const APP_UID: u32 = 5003;
const DISPLAYD_UID: u32 = 5004;

const L_CTRL: u16 = 29;
const R_CTRL: u16 = 97;
const L_SHIFT: u16 = 42;
const R_SHIFT: u16 = 54;
const L_ALT: u16 = 56;
const SUPER: u16 = 125;
const KEY_L: u16 = 38;

/// A shell with its bar, a lock screen client, an app with a focused window.
fn setup() -> (Compositor, Peer, Peer, Peer) {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    rights.grant(LOCK_UID, Rights::LOCK_SCREEN);
    rights.grant(DISPLAYD_UID, Rights::OUTPUT_CONFIG);
    let config = Config {
        rights,
        ..test_config()
    };
    let mut comp = compositor(config, &[(800, 600)]);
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
    let lock = Peer::hello_as(&mut comp, LOCK_UID);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    app.window(&mut comp, 1, 0xff0000);
    (comp, shell, lock, app)
}

/// Presses the keys in order and releases them in the order given.
fn grip(comp: &mut Compositor, down: &[u16], up: &[u16]) {
    for &k in down {
        key(comp, k, true);
    }
    for &k in up {
        key(comp, k, false);
    }
}

fn active(comp: &Compositor) -> usize {
    comp.state.keyboard.layout_index
}

/// The active layout as last announced to `p`, and how often it was announced since the
/// last look.
fn announced(p: &mut Peer, comp: &mut Compositor) -> (Option<u8>, usize) {
    p.pump(comp);
    let all: Vec<u8> = p
        .take()
        .into_iter()
        .filter_map(|e| match e {
            Event::KeyboardLayouts { active, .. } => Some(active),
            _ => None,
        })
        .collect();
    (all.last().copied(), all.len())
}

fn configure(comp: &mut Compositor, switch_shortcut: SwitchShortcut) {
    let mut displayd = Peer::hello_as(comp, DISPLAYD_UID);
    displayd.send(&Request::ConfigureKeyboard {
        switch_shortcut,
        per_window: false,
    });
    displayd.pump(comp);
    assert!(displayd.error().is_none());
}

#[test]
fn ctrl_shift_switches_once_per_grip_in_either_order_with_left_and_right_keys() {
    let (mut comp, mut shell, mut lock, _app) = setup();
    announced(&mut shell, &mut comp);
    announced(&mut lock, &mut comp);
    let mut expected = 0;
    for ctrl in [L_CTRL, R_CTRL] {
        for shift in [L_SHIFT, R_SHIFT] {
            // Ctrl first or Shift first; the one pressed last or first released first.
            for (down, up) in [
                ([ctrl, shift], [shift, ctrl]),
                ([ctrl, shift], [ctrl, shift]),
                ([shift, ctrl], [ctrl, shift]),
                ([shift, ctrl], [shift, ctrl]),
            ] {
                key(&mut comp, down[0], true);
                key(&mut comp, down[1], true);
                assert_eq!(active(&comp), expected, "nothing while both are held");
                key(&mut comp, up[0], false);
                expected = 1 - expected;
                assert_eq!(active(&comp), expected, "{down:?}: on the first release");
                key(&mut comp, up[1], false);
                assert_eq!(active(&comp), expected, "{down:?}: once per grip");
                // The bar and the lock screen hear of it, once.
                let told = (Some(expected as u8), 1);
                assert_eq!(announced(&mut shell, &mut comp), told);
                assert_eq!(announced(&mut lock, &mut comp), told);
            }
        }
    }
    // Ctrl stays held, Shift is tapped twice: two grips, two switches (as on Windows).
    key(&mut comp, L_CTRL, true);
    grip(&mut comp, &[L_SHIFT], &[L_SHIFT]);
    grip(&mut comp, &[L_SHIFT], &[L_SHIFT]);
    key(&mut comp, L_CTRL, false);
    assert_eq!(active(&comp), expected, "there and back");
}

#[test]
fn a_grip_with_another_key_is_a_shortcut_and_never_switches() {
    let (mut comp, mut shell, _lock, mut app) = setup();
    announced(&mut shell, &mut comp);
    app.pump(&mut comp);
    app.take();
    // Ctrl+Shift+N, Ctrl+Shift+Esc, Ctrl+Shift+Left, Ctrl+Alt+Shift, Ctrl+Shift+Super.
    for other in [49u16, 1, 105, L_ALT, SUPER] {
        for (down, up) in [
            ([L_CTRL, L_SHIFT, other], [other, L_SHIFT, L_CTRL]),
            ([L_SHIFT, L_CTRL, other], [L_CTRL, L_SHIFT, other]),
        ] {
            grip(&mut comp, &down, &up);
            assert_eq!(active(&comp), 0, "{down:?} then {up:?}");
        }
    }
    assert_eq!(announced(&mut shell, &mut comp), (None, 0));
    // The app got Ctrl+Shift+N whole: the three presses and the three releases.
    app.pump(&mut comp);
    app.take();
    grip(&mut comp, &[L_CTRL, L_SHIFT, 49], &[49, L_SHIFT, L_CTRL]);
    app.pump(&mut comp);
    let seen: Vec<(u16, u8)> = app
        .take()
        .into_iter()
        .filter_map(|e| match e {
            Event::Key { code, state, .. } => Some((code, state)),
            _ => None,
        })
        .collect();
    let whole = [(29, 1), (42, 1), (49, 1), (49, 0), (42, 0), (29, 0)];
    assert_eq!(seen, whole);
    // A lone Ctrl, a lone Shift, and Shift with the right Alt (AltGr) switch nothing.
    grip(&mut comp, &[L_CTRL], &[L_CTRL]);
    grip(&mut comp, &[L_SHIFT], &[L_SHIFT]);
    grip(&mut comp, &[100, L_SHIFT], &[L_SHIFT, 100]);
    assert_eq!(active(&comp), 0);
}

#[test]
fn the_grip_switches_on_the_lock_screen_too() {
    let (mut comp, mut shell, mut lock, mut app) = setup();
    grip(&mut comp, &[SUPER, KEY_L], &[KEY_L, SUPER]);
    assert!(comp.state.locked());
    announced(&mut shell, &mut comp);
    announced(&mut lock, &mut comp);
    app.pump(&mut comp);
    app.take();
    grip(&mut comp, &[L_CTRL, L_SHIFT], &[L_SHIFT, L_CTRL]);
    assert_eq!(active(&comp), 1);
    assert_eq!(announced(&mut lock, &mut comp), (Some(1), 1));
    assert_eq!(announced(&mut shell, &mut comp), (Some(1), 1));
    grip(&mut comp, &[L_SHIFT, L_ALT], &[L_ALT, L_SHIFT]);
    assert_eq!(active(&comp), 0);
    assert_eq!(announced(&mut lock, &mut comp), (Some(0), 1));
    // The window under the lock saw none of it.
    app.pump(&mut comp);
    let leaked = app.take().iter().any(|e| matches!(e, Event::Key { .. }));
    assert!(!leaked, "a key reached the app under the lock");
}

#[test]
fn the_setting_chooses_the_pair_and_super_space_always_switches() {
    let (mut comp, _shell, _lock, _app) = setup();
    let ctrl_shift = |c: &mut Compositor| grip(c, &[L_CTRL, L_SHIFT], &[L_SHIFT, L_CTRL]);
    let alt_shift = |c: &mut Compositor| grip(c, &[L_ALT, L_SHIFT], &[L_SHIFT, L_ALT]);
    let super_space = |c: &mut Compositor| grip(c, &[SUPER, 57], &[57, SUPER]);
    configure(&mut comp, SwitchShortcut::CtrlShift);
    alt_shift(&mut comp);
    assert_eq!(active(&comp), 0, "not Alt+Shift");
    ctrl_shift(&mut comp);
    assert_eq!(active(&comp), 1);
    super_space(&mut comp);
    assert_eq!(active(&comp), 0, "Super+Space always");
    configure(&mut comp, SwitchShortcut::AltShift);
    ctrl_shift(&mut comp);
    assert_eq!(active(&comp), 0, "not Ctrl+Shift");
    alt_shift(&mut comp);
    assert_eq!(active(&comp), 1);
    super_space(&mut comp);
    assert_eq!(active(&comp), 0, "Super+Space always");
    configure(&mut comp, SwitchShortcut::SuperSpace);
    ctrl_shift(&mut comp);
    alt_shift(&mut comp);
    assert_eq!(active(&comp), 0, "only Super+Space");
    super_space(&mut comp);
    assert_eq!(active(&comp), 1);
}

/// Owner's report: "on the lock window it does not work". As a device runs it: the display
/// service has imposed the settings' default (`keyboard.switch_shortcut` = `ctrl_shift`)
/// before anyone signs in, the session starts locked, the lock screen shows its
/// sign-in. Ctrl+Shift must switch there, the lock screen must hear of it, and the password
/// field must get the new language's letters – at the sign-in and after a later lock.
#[test]
fn ctrl_shift_switches_at_the_sign_in_with_the_settings_default() {
    let (mut comp, mut lock, surface) = sign_in();
    assert_eq!(typed_a(&mut lock, &mut comp, surface), Some('ش'));
    for (ctrl, shift) in [(L_CTRL, L_SHIFT), (R_CTRL, R_SHIFT)] {
        grip(&mut comp, &[ctrl, shift], &[shift, ctrl]);
        assert_eq!(announced(&mut lock, &mut comp), (Some(1), 1));
        assert_eq!(typed_a(&mut lock, &mut comp, surface), Some('a'));
        grip(&mut comp, &[shift, ctrl], &[shift, ctrl]);
        assert_eq!(announced(&mut lock, &mut comp), (Some(0), 1));
        assert_eq!(typed_a(&mut lock, &mut comp, surface), Some('ش'));
    }
    // Super+Space as well; Alt+Shift is not the chosen pair.
    grip(&mut comp, &[L_ALT, L_SHIFT], &[L_SHIFT, L_ALT]);
    assert_eq!(active(&comp), 0);
    grip(&mut comp, &[SUPER, 57], &[57, SUPER]);
    assert_eq!(announced(&mut lock, &mut comp), (Some(1), 1));
    // Unlocked and locked again: the same.
    lock.send(&Request::Unlock { surface });
    lock.pump(&mut comp);
    assert!(!comp.state.locked());
    grip(&mut comp, &[SUPER, KEY_L], &[KEY_L, SUPER]);
    assert!(comp.state.locked());
    announced(&mut lock, &mut comp);
    grip(&mut comp, &[L_CTRL, L_SHIFT], &[L_SHIFT, L_CTRL]);
    assert_eq!(announced(&mut lock, &mut comp), (Some(0), 1));
}

/// A session that starts locked, with what the display service imposes by default (that the
/// schema's default arrives as this request: displayd `tests/process.rs`,
/// `the_keyboard_switch_and_per_window_reach_the_compositor`) and a lock screen that shows
/// its surface and has sent the settings' list and active language, as it does at its start.
fn sign_in() -> (Compositor, Peer, SurfaceId) {
    let mut rights = RightsTable::default();
    rights.grant(LOCK_UID, Rights::LOCK_SCREEN);
    rights.grant(DISPLAYD_UID, Rights::OUTPUT_CONFIG);
    let config = Config {
        rights,
        start_locked: true,
        ..test_config()
    };
    let mut comp = compositor(config, &[(800, 600)]);
    assert!(comp.state.locked(), "locked before the first unlock");
    configure(&mut comp, SwitchShortcut::CtrlShift);
    let mut lock = Peer::hello_as(&mut comp, LOCK_UID);
    let surface = lock.window_role(&mut comp, 1, Role::Lock, 0x202020);
    lock.send(&Request::SetKeyboardLayouts {
        names: vec!["ar".into(), "en".into()],
    });
    lock.send(&Request::SetKeyboardLayout { index: 0 });
    announced(&mut lock, &mut comp);
    (comp, lock, surface)
}

/// The letter the key "A" types into the lock screen's password field.
fn typed_a(lock: &mut Peer, comp: &mut Compositor, surface: SurfaceId) -> Option<char> {
    lock.pump(comp);
    lock.take();
    grip(comp, &[30], &[30]);
    lock.pump(comp);
    lock.take().into_iter().find_map(|e| match e {
        Event::Key {
            surface: s,
            code: 30,
            state: 1,
            character,
            ..
        } if s == surface => char::from_u32(character),
        _ => None,
    })
}

/// A keyboard (or the kernel's keyboard layer) that repeats a held modifier: the repeats
/// neither undo the grip nor switch a second time.
#[test]
fn repeats_of_a_held_modifier_change_nothing() {
    let (mut comp, _shell, _lock, _app) = setup();
    let repeat = |comp: &mut Compositor, code: u16| {
        comp.inject(&[ev(ultar_hal::InputEventKind::Key {
            code,
            state: ultar_hal::KeyState::Repeated,
        })]);
    };
    key(&mut comp, L_CTRL, true);
    repeat(&mut comp, L_CTRL);
    key(&mut comp, L_SHIFT, true);
    for _ in 0..3 {
        repeat(&mut comp, L_SHIFT);
        repeat(&mut comp, L_CTRL);
    }
    assert_eq!(active(&comp), 0);
    key(&mut comp, L_SHIFT, false);
    assert_eq!(active(&comp), 1);
    repeat(&mut comp, L_CTRL);
    key(&mut comp, L_CTRL, false);
    assert_eq!(active(&comp), 1, "once");
    // Caps Lock on is no modifier of the grip.
    grip(&mut comp, &[58], &[58]);
    grip(&mut comp, &[L_CTRL, L_SHIFT], &[L_SHIFT, L_CTRL]);
    assert_eq!(active(&comp), 0);
}

#[test]
fn with_one_language_nothing_switches_and_nobody_is_told() {
    let (mut comp, mut shell, mut lock, _app) = setup();
    shell.send(&Request::SetKeyboardLayouts {
        names: vec!["en".into()],
    });
    announced(&mut shell, &mut comp);
    announced(&mut lock, &mut comp);
    grip(&mut comp, &[L_CTRL, L_SHIFT], &[L_SHIFT, L_CTRL]);
    grip(&mut comp, &[L_SHIFT, L_ALT], &[L_ALT, L_SHIFT]);
    grip(&mut comp, &[SUPER, 57], &[57, SUPER]);
    assert_eq!(active(&comp), 0);
    assert_eq!(announced(&mut shell, &mut comp), (None, 0));
    assert_eq!(announced(&mut lock, &mut comp), (None, 0));
}
