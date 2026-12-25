//! The system's choice of a file for an app (OFFEN-PLAN 9.2b): only the Files window the app
//! launcher started gets the security frame; it stands in front of the asking app's windows,
//! which get neither keys nor the pointer until it is gone. Every other app goes on.

mod common;

use common::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use ultar_compositor::app_rights::AppRights;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{Edge, Event, OutputId, Request, Rights, Role, SurfaceId, WindowState};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{ColorRole, ThemeKind};

const FILES: u32 = 20001;
const APP: u32 = 20003;
const OTHER: u32 = 20004;
const SHELL: u32 = 5001;
const TICKET: &str = "0123456789abcdef0123456789abcdef";
/// The ticket of a choice a part of the system asked for.
const SYSTEM_TICKET: &str = "00000000000000000000000000000001";
const KEY_A: u16 = 30;

/// A compositor whose launcher announced the picker `TICKET` of Files for `APP`.
fn world(tag: &str) -> Compositor {
    world_on(tag, (1000, 700))
}

fn world_on(tag: &str, size: (u32, u32)) -> Compositor {
    let dir = temp_dir(tag);
    let rights = dir.join("apps.toml");
    let pickers = dir.join(ultar_compositor::app_pickers::FILE_NAME);
    std::fs::write(&rights, "").unwrap();
    let told = format!("{TICKET} = \"{FILES} {APP}\"\n{SYSTEM_TICKET} = \"{FILES} 0\"\n");
    std::fs::write(&pickers, told).unwrap();
    for p in [&rights, &pickers] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    let me = std::fs::metadata(&rights).unwrap().uid();
    let mut table = RightsTable::default();
    table.grant(SHELL, Rights::SHELL);
    table.set_apps(AppRights::new(rights, 20000, 20009, me));
    let config = Config {
        rights: table,
        ..test_config()
    };
    compositor(config, &[size])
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

fn press_a(comp: &mut Compositor) {
    key(comp, KEY_A, true);
    key(comp, KEY_A, false);
}

/// The index of the app window (no picker) that shows `surface`.
fn app_window(comp: &Compositor, surface: SurfaceId) -> usize {
    (comp.state.windows.iter())
        .position(|w| w.key.surface == surface && !w.framed())
        .unwrap()
}

/// Whether the focus is on a window of the client `uid`.
fn focus_of(comp: &Compositor, uid: u32) -> bool {
    let client = comp.state.focus.map(|k| k.client);
    client.is_some_and(|c| comp.state.clients[&c].conn.peer.uid == uid)
}

#[test]
fn only_the_launchers_picker_gets_the_frame() {
    let mut comp = world("picker-frame");
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, 0xff0000);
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
    press_a(&mut comp);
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
    assert!(focus_of(&comp, FILES));
    app.pump(&mut comp);
    app.take();
    // a click into the app's own window: no button for the app, the picker keeps the keys
    let c = comp.state.windows[app_window(&comp, a)].content();
    click(&mut comp, f64::from(c.x + 3), f64::from(c.y + 3));
    press_a(&mut comp);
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
    let i = app_window(&comp, o);
    let c = comp.state.windows[i].content();
    let key_o = comp.state.windows[i].key;
    comp.state.focus_window(key_o);
    click(&mut comp, f64::from(c.x + 9), f64::from(c.y + 9));
    press_a(&mut comp);
    assert!(got_key(&mut other, &mut comp));
    // the choice is made: the app has its keys back
    files.send(&Request::DestroySurface { surface: f });
    files.pump(&mut comp);
    let key_a = comp.state.windows[app_window(&comp, a)].key;
    comp.state.focus_window(key_a);
    press_a(&mut comp);
    assert!(got_key(&mut app, &mut comp));
}

/// Whether `p` was asked to close its window.
fn told_to_close(p: &mut Peer, comp: &mut Compositor) -> bool {
    p.pump(comp);
    (p.take().iter()).any(|e| matches!(e, Event::CloseRequested { .. }))
}

/// OFFEN-PLAN 9.2d: an app asks for a file only while it shows a window. The compositor knows
/// what is on the screen: the picker of an app without one (or with a minimised one) gets no
/// frame and is closed, which Files answers with "cancelled".
#[test]
fn an_app_that_shows_no_window_gets_no_picker() {
    let mut comp = world("picker-hidden");
    let (mut files, _) = picker(&mut comp, FILES, TICKET);
    assert!(told_to_close(&mut files, &mut comp), "no window at all");
    assert!(!framed(&comp, FILES));
    drop(files);
    let mut comp = world("picker-minimised");
    let mut app = Peer::hello_as(&mut comp, APP);
    let a = app.window(&mut comp, 1, 0xff0000);
    app.send(&Request::SetState {
        surface: a,
        state: WindowState::Minimized,
    });
    app.pump(&mut comp);
    let (mut files, _) = picker(&mut comp, FILES, TICKET);
    assert!(told_to_close(&mut files, &mut comp), "a minimised one");
    assert!(!framed(&comp, FILES));
}

/// OFFEN-PLAN 9.2b on the phone: windows have no title bar there, the picker keeps the
/// compositor's – shield, "Ultar asks" and the title that names the app – and its ring is seen
/// on all four sides; a press on the bar neither moves nor shrinks it.
#[test]
fn on_the_phone_the_picker_keeps_the_trusted_bar_and_its_ring() {
    let mut comp = world_on("picker-phone", (360, 800));
    let mut shell = Peer::hello_as(&mut comp, SHELL);
    for (id, edge, size) in [(1, Edge::Top, 32), (2, Edge::Bottom, 44)] {
        shell.window_role(&mut comp, id, Role::Panel { edge, size }, 0x101010);
    }
    shell.send(&Request::SetPhoneMode { on: true });
    shell.pump(&mut comp);
    let mut app = Peer::hello_as(&mut comp, APP);
    let a = app.window(&mut comp, 1, 0xff0000);
    assert!(!comp.state.windows[app_window(&comp, a)].decorated());
    let (mut files, f) = picker(&mut comp, FILES, TICKET);
    let last = files.last_configure(f).unwrap();
    files.draw(&mut comp, f, 0x203040);
    comp.render_now();
    let t = ultar_compositor::decor_marks::FRAME.ceil() as i32;
    let title = ultar_compositor::decor::TITLEBAR;
    let w = comp.state.windows.last().unwrap();
    assert!(w.framed() && w.decorated() && w.visible());
    let frame = (w.frame.x, w.frame.y, w.frame.w, w.frame.h);
    assert_eq!(frame, (t, 32 + t, 360 - 2 * t, 800 - 32 - 44 - 2 * t));
    assert_eq!(
        (last.width as i32, last.height as i32),
        (frame.2, frame.3 - title)
    );
    let env = PaintEnv::new(ultar_ui::Lang::En, ThemeKind::Dark);
    let green =
        ultar_compositor::decor::to_pixel(env.palette().get(ColorRole::Protected)) & 0xff_ffff;
    let shot = comp.frame(OutputId(0)).unwrap();
    let px = |x: i32, y: i32| shot.data()[(y as u32 * shot.width() + x as u32) as usize];
    let (mx, my) = (frame.0 + frame.2 / 2, frame.1 + frame.3 / 2);
    for (x, y) in [
        (frame.0 - 1, my),
        (frame.0 + frame.2, my),
        (mx, frame.1 - 1),
        (mx, frame.1 + frame.3),
    ] {
        assert_eq!(px(x, y) & 0xff_ffff, green, "ring at {x},{y}");
    }
    // the bar is no handle: two presses and a drag leave it where it is
    for _ in 0..2 {
        click(&mut comp, 180.0, f64::from(frame.1 + 10));
    }
    let w = comp.state.windows.last().unwrap();
    assert_eq!(
        (w.frame.x, w.frame.y, w.frame.w),
        (frame.0, frame.1, frame.2)
    );
    assert_eq!(w.state, WindowState::Maximized);
    // the asking app waits: a touch of the screen goes to the picker alone
    app.pump(&mut comp);
    app.take();
    click(&mut comp, 180.0, 400.0);
    app.pump(&mut comp);
    assert!(!(app.take().iter()).any(|e| matches!(e, Event::PointerButton { .. })));
    // gone again: the app fills the work area without a bar, as before
    files.send(&Request::DestroySurface { surface: f });
    files.pump(&mut comp);
    let i = app_window(&comp, a);
    assert!(!comp.state.windows[i].decorated());
    assert_eq!(comp.state.windows[i].frame.w, 360);
}

/// On the phone only the app in front is seen: one behind it asks for nothing.
#[test]
fn on_the_phone_an_app_in_the_background_gets_no_picker() {
    let mut comp = world_on("picker-phone-back", (360, 800));
    let mut shell = Peer::hello_as(&mut comp, SHELL);
    let edge = Edge::Top;
    shell.window_role(&mut comp, 1, Role::Panel { edge, size: 32 }, 0x101010);
    shell.send(&Request::SetPhoneMode { on: true });
    shell.pump(&mut comp);
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, 0xff0000);
    let mut other = Peer::hello_as(&mut comp, OTHER);
    person_asks(&mut comp);
    other.window(&mut comp, 7, 0x00ff00);
    let (mut files, _) = picker(&mut comp, FILES, TICKET);
    assert!(told_to_close(&mut files, &mut comp));
}

/// The helper asks for the file it sends (`launcher.pick_ticket`, no app: uid 0) because the
/// person asked it to: the choice comes to the front, whatever they work with.
#[test]
fn a_choice_the_system_asks_for_comes_to_the_front() {
    let mut comp = world("picker-system");
    let mut other = Peer::hello_as(&mut comp, OTHER);
    other.window(&mut comp, 1, 0x00ff00);
    let (_files, _) = picker(&mut comp, FILES, SYSTEM_TICKET);
    assert!(framed(&comp, FILES) && focus_of(&comp, FILES));
}

/// A window without the person's sign goes behind the whole that somebody works in: behind the
/// choice of a file and behind the window of the app that waits for it.
#[test]
fn a_new_window_goes_behind_the_app_that_waits_for_the_choice() {
    let mut comp = world("picker-behind");
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, 0xff0000);
    let (_files, _) = picker(&mut comp, FILES, TICKET);
    assert!(focus_of(&comp, FILES));
    let mut other = Peer::hello_as(&mut comp, OTHER);
    other.window(&mut comp, 1, 0x00ff00);
    let uid = |w: &ultar_compositor::state::Window| comp.state.clients[&w.key.client].conn.peer.uid;
    let stack: Vec<u32> = comp.state.windows.iter().map(uid).collect();
    assert_eq!(stack, [OTHER, APP, FILES]);
    assert!(focus_of(&comp, FILES));
}
