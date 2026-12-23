//! The system's choice of a file for an app (OFFEN-PLAN 9.2b): only the Files window the app
//! launcher started gets the security frame; it stands in front of the asking app's windows,
//! which get neither keys nor the pointer until it is gone. Every other app goes on.

mod common;

use common::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use ultar_compositor::app_rights::AppRights;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{Event, OutputId, Request, Role, SurfaceId, WindowState};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{ColorRole, ThemeKind};

const FILES: u32 = 20001;
const APP: u32 = 20003;
const OTHER: u32 = 20004;
const TICKET: &str = "0123456789abcdef0123456789abcdef";
const KEY_A: u16 = 30;

/// A compositor whose launcher announced the picker `TICKET` of Files for `APP`.
fn world(tag: &str) -> Compositor {
    let dir = temp_dir(tag);
    let rights = dir.join("apps.toml");
    let pickers = dir.join(ultar_compositor::app_pickers::FILE_NAME);
    std::fs::write(&rights, "").unwrap();
    std::fs::write(&pickers, format!("{TICKET} = \"{FILES} {APP}\"\n")).unwrap();
    for p in [&rights, &pickers] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    let me = std::fs::metadata(&rights).unwrap().uid();
    let mut table = RightsTable::default();
    table.set_apps(AppRights::new(rights, 20000, 20009, me));
    let config = Config {
        rights: table,
        ..test_config()
    };
    compositor(config, &[(1000, 700)])
}

/// A window that says it is the picker `ticket` before its first picture, as Files does.
fn picker(comp: &mut Compositor, uid: u32, ticket: &str) -> (Peer, SurfaceId) {
    let mut p = Peer::hello_as(comp, uid);
    let s = SurfaceId(1);
    p.send(&Request::CreateSurface {
        surface: s,
        role: Role::Toplevel,
    });
    p.send(&Request::PickerFrame {
        surface: s,
        ticket: ticket.into(),
    });
    p.pump(comp);
    assert_eq!(p.error(), None, "a wrong ticket ends no client");
    p.draw(comp, s, 0x203040);
    p.pump(comp);
    (p, s)
}

fn framed(comp: &Compositor, uid: u32) -> bool {
    (comp.state.windows.iter())
        .find(|w| comp.state.clients[&w.key.client].conn.peer.uid == uid)
        .is_some_and(|w| w.framed())
}

fn protected_pixels(comp: &Compositor) -> usize {
    let env = PaintEnv::new(ultar_ui::Lang::En, ThemeKind::Dark);
    let green =
        ultar_compositor::decor::to_pixel(env.palette().get(ColorRole::Protected)) & 0xff_ffff;
    let f = comp.frame(OutputId(0)).unwrap();
    f.data().iter().filter(|p| *p & 0xff_ffff == green).count()
}

fn got_key(p: &mut Peer, comp: &mut Compositor) -> bool {
    p.pump(comp);
    (p.take().iter()).any(|e| matches!(e, Event::Key { .. }))
}

#[test]
fn only_the_launchers_picker_gets_the_frame() {
    let mut comp = world("picker-frame");
    // another app with the right ticket, and Files with a wrong one: ordinary windows
    let (_fake, _) = picker(&mut comp, OTHER, TICKET);
    let (_stray, _) = picker(&mut comp, FILES, "ffffffffffffffffffffffffffffffff");
    comp.render_now();
    assert!(!framed(&comp, OTHER) && !framed(&comp, FILES));
    assert_eq!(protected_pixels(&comp), 0);
    let (_files, _) = picker(&mut comp, FILES, TICKET);
    // a second window cannot use the ticket again
    let (_second, _) = picker(&mut comp, FILES, TICKET);
    comp.render_now();
    assert_eq!(comp.state.windows.iter().filter(|w| w.framed()).count(), 1);
    assert!(protected_pixels(&comp) > 4 * 200, "ring and header");
}

/// Files draws its first picture before it names the ticket (seen in QEMU): the window has the
/// keys from the moment it is the picker.
#[test]
fn a_picker_that_names_its_ticket_late_gets_the_focus_too() {
    let mut comp = world("picker-late");
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, 0xff0000);
    let mut files = Peer::hello_as(&mut comp, FILES);
    let f = files.window(&mut comp, 1, 0x203040);
    app.pump(&mut comp);
    app.take();
    files.send(&Request::PickerFrame {
        surface: f,
        ticket: TICKET.into(),
    });
    files.pump(&mut comp);
    key(&mut comp, KEY_A, true);
    key(&mut comp, KEY_A, false);
    assert!(!got_key(&mut app, &mut comp), "the app waits");
    assert!(got_key(&mut files, &mut comp));
}

#[test]
fn the_asking_app_waits_behind_its_picker_and_other_apps_do_not() {
    let mut comp = world("picker-waits");
    let mut app = Peer::hello_as(&mut comp, APP);
    let a = app.window(&mut comp, 1, 0xff0000);
    let (mut files, f) = picker(&mut comp, FILES, TICKET);
    // it appears with the focus although nobody clicked it: the person asked for it
    let on = |comp: &Compositor| comp.state.focus.map(|k| k.client);
    let of = |comp: &Compositor, uid: u32| {
        (comp.state.clients.iter())
            .find(|(_, c)| c.conn.peer.uid == uid)
            .map(|(id, _)| *id)
    };
    assert_eq!(on(&comp), of(&comp, FILES));
    app.pump(&mut comp);
    app.take();
    // a click into the app's own window: no button for the app, the picker keeps the keys
    let w = comp
        .state
        .windows
        .iter()
        .find(|w| w.key.surface == a && !w.framed());
    let c = w.unwrap().content();
    click(&mut comp, f64::from(c.x + 3), f64::from(c.y + 3));
    key(&mut comp, KEY_A, true);
    key(&mut comp, KEY_A, false);
    app.pump(&mut comp);
    let events = app.take();
    assert!(
        !(events.iter()).any(|e| matches!(e, Event::PointerButton { .. } | Event::Key { .. })),
        "{events:?}"
    );
    assert!(got_key(&mut files, &mut comp));
    assert!(comp.state.windows.last().unwrap().framed(), "in front");
    // it cannot be put away while the app waits
    files.send(&Request::SetState {
        surface: f,
        state: WindowState::Minimized,
    });
    files.pump(&mut comp);
    assert!(comp.state.windows.last().unwrap().visible());
    // another app works on
    let mut other = Peer::hello_as(&mut comp, OTHER);
    let o = other.window(&mut comp, 7, 0x00ff00);
    let c = (comp
        .state
        .windows
        .iter()
        .find(|w| w.key.surface == o)
        .unwrap())
    .content();
    let i = comp
        .state
        .windows
        .iter()
        .position(|w| w.key.surface == o)
        .unwrap();
    let key_o = comp.state.windows[i].key;
    comp.state.focus_window(key_o);
    click(&mut comp, f64::from(c.x + 9), f64::from(c.y + 9));
    key(&mut comp, KEY_A, true);
    key(&mut comp, KEY_A, false);
    assert!(got_key(&mut other, &mut comp));
    // the choice is made: the app has its keys back
    files.send(&Request::DestroySurface { surface: f });
    files.pump(&mut comp);
    let key_a = (comp
        .state
        .windows
        .iter()
        .find(|w| w.key.surface == a)
        .unwrap())
    .key;
    comp.state.focus_window(key_a);
    key(&mut comp, KEY_A, true);
    key(&mut comp, KEY_A, false);
    assert!(got_key(&mut app, &mut comp));
}
