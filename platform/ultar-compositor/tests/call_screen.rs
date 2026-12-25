//! The incoming-call screen (`Role::CallScreen`, right `ui.call-screen`): shown above the lock
//! screen as a band at the top, answerable there by pointer or touch while locked, but never
//! given keys, never the lock's entry area below the band and never able to unlock. Without the
//! right the role is refused. Its holder is the system dialog service (user 815 in the shipped
//! rights file), which shows the band next to its dialogs; no app gets the right (S-7).

mod common;

use common::*;
use std::os::unix::net::UnixStream;
use ultar_compositor::{Config, RightsTable};
use ultar_surface::proto::{
    ErrorCode, Event, OutputId, Request, Rights, Role, SurfaceId, WindowState,
};

fn my_uid() -> u32 {
    let (a, _b) = UnixStream::pair().unwrap();
    ultar_compositor::server::peer_of(&a).uid
}

fn config_with(rights: Rights) -> Config {
    let mut table = RightsTable::default();
    table.grant(my_uid(), rights);
    Config {
        rights: table,
        ..test_config()
    }
}

/// The user of the system dialog service (`ultar-sysdialog`).
const SYSDIALOG_UID: u32 = 815;

/// The rights the shipped file gives the system dialog service: the tests' clients run
/// with them, as the service does.
fn sysdialog_rights() -> Rights {
    let shipped = include_str!("../../../rootfs/etc/ultar/compositor-rights.toml");
    RightsTable::parse(shipped)
        .expect("the shipped rights file parses")
        .rights_of(SYSDIALOG_UID)
}

fn layer(
    p: &mut Peer,
    comp: &mut ultar_compositor::Compositor,
    id: u32,
    role: Role,
    color: u32,
) -> SurfaceId {
    let s = SurfaceId(id);
    p.send(&Request::CreateSurface { surface: s, role });
    p.pump(comp);
    let c = p.last_configure(s).expect("layer configured");
    p.fill(comp, s, c.serial, (c.width, c.height), color);
    s
}

fn pixel(comp: &ultar_compositor::Compositor, x: u32, y: u32) -> u32 {
    let f = comp.frame(OutputId(0)).unwrap();
    f.data()[(y * f.width() + x) as usize] & 0xff_ffff
}

#[test]
fn call_screen_needs_its_right() {
    let mut comp = compositor(config_with(Rights::LOCK_SCREEN), &[(800, 600)]);
    let mut app = Peer::hello(&mut comp);
    app.send(&Request::CreateSurface {
        surface: SurfaceId(1),
        role: Role::CallScreen,
    });
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
    assert!(ultar_compositor::config::PERMISSION_NAMES
        .iter()
        .any(|(name, r)| *name == "ui.call-screen" && *r == Rights::CALL_SCREEN));
}

/// A locked desktop (app window, lock screen) with the call screen of the system dialog
/// service on top.
struct Locked {
    comp: ultar_compositor::Compositor,
    lock: Peer,
    dialogs: Peer,
    call: SurfaceId,
    _app: Peer,
}

fn locked_with_call() -> Locked {
    let rights = Rights::LOCK_SCREEN.union(sysdialog_rights());
    let mut comp = compositor(config_with(rights), &[(800, 600)]);
    let mut app = Peer::hello(&mut comp);
    app.window(&mut comp, 1, 0xff0000);
    let mut lock = Peer::hello(&mut comp);
    layer(&mut lock, &mut comp, 1, Role::Lock, 0x00ff00);
    assert!(comp.state.locked());
    comp.render_now();
    assert_eq!(
        pixel(&comp, 400, 300),
        0x00ff00,
        "lock screen covers the app"
    );
    let mut dialogs = Peer::hello(&mut comp);
    let call = layer(&mut dialogs, &mut comp, 1, Role::CallScreen, 0x0000ff);
    Locked {
        comp,
        lock,
        dialogs,
        call,
        _app: app,
    }
}

fn pointer_buttons(p: &mut Peer) -> usize {
    p.take()
        .iter()
        .filter(|e| matches!(e, Event::PointerButton { .. }))
        .count()
}

#[test]
fn call_screen_is_a_band_above_the_lock() {
    let Locked {
        mut comp,
        dialogs,
        call,
        ..
    } = locked_with_call();
    let band = dialogs.last_configure(call).unwrap();
    assert_eq!(
        (band.width, band.height),
        (
            800,
            600 * ultar_compositor::state::CALL_BAND_PERCENT as u32 / 100
        ),
        "while locked only a band at the top"
    );
    comp.render_now();
    assert_eq!(
        pixel(&comp, 400, 60),
        0x0000ff,
        "call screen above the lock screen"
    );
    assert_eq!(
        pixel(&comp, 400, 300),
        0x00ff00,
        "the lock's entry area stays visible"
    );
}

#[test]
fn locked_call_screen_takes_pointer_in_the_band_only_and_no_keys() {
    let Locked {
        mut comp,
        mut lock,
        mut dialogs,
        ..
    } = locked_with_call();
    dialogs.take();
    lock.take();
    click(&mut comp, 400.0, 60.0);
    dialogs.pump(&mut comp);
    assert_eq!(
        pointer_buttons(&mut dialogs),
        2,
        "press and release in the band reach the call screen"
    );

    // below the band the lock screen gets the taps, the call screen nothing (S-5: no PIN harvest)
    click(&mut comp, 400.0, 400.0);
    dialogs.pump(&mut comp);
    lock.pump(&mut comp);
    assert_eq!(
        pointer_buttons(&mut dialogs),
        0,
        "no tap of the entry area reaches the call screen"
    );
    assert!(pointer_buttons(&mut lock) > 0, "the lock screen gets them");

    key(&mut comp, 30, true);
    key(&mut comp, 30, false);
    dialogs.pump(&mut comp);
    lock.pump(&mut comp);
    assert!(
        !dialogs
            .take()
            .iter()
            .any(|e| matches!(e, Event::Key { .. })),
        "no keys to the call screen"
    );
    assert!(
        lock.take().iter().any(|e| matches!(e, Event::Key { .. })),
        "keys stay with the lock"
    );
}

#[test]
fn call_screen_cannot_unlock_and_the_lock_returns_when_it_goes() {
    let Locked {
        mut comp,
        mut lock,
        mut dialogs,
        call,
        ..
    } = locked_with_call();
    lock.pump(&mut comp);
    dialogs.send(&Request::Unlock { surface: call });
    dialogs.pump(&mut comp);
    assert_eq!(dialogs.error(), Some(ErrorCode::Permission));
    assert!(comp.state.locked(), "a call screen never unlocks");

    // When the call screen goes, the lock screen shows again.
    dialogs.send(&Request::DestroySurface { surface: call });
    dialogs.pump(&mut comp);
    lock.pump(&mut comp);
    comp.render_now();
    assert_eq!(pixel(&comp, 400, 300), 0x00ff00);
}

#[test]
fn client_header_needs_its_right_and_drops_the_title_bar() {
    let mut comp = compositor(config_with(Rights::NONE), &[(800, 600)]);
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0xff0000);
    app.send(&Request::ClientHeader {
        surface: s,
        on: true,
    });
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
    assert!(comp.state.windows.iter().all(|w| w.decorated()));

    let mut comp = compositor(config_with(Rights::CLIENT_HEADER), &[(800, 600)]);
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0xff0000);
    let before = app.last_configure(s).unwrap();
    app.send(&Request::ClientHeader {
        surface: s,
        on: true,
    });
    app.pump(&mut comp);
    assert!(app.error().is_none());
    let w = &comp.state.windows[0];
    assert!(
        !w.decorated() && w.content() == w.frame,
        "no compositor title bar"
    );
    let after = app.last_configure(s).unwrap();
    assert!(
        after.serial > before.serial && after.height > before.height,
        "content grew by the bar"
    );
    // The compositor still closes it with its own keys (Alt+F4).
    app.take();
    key(&mut comp, 56, true);
    key(&mut comp, 62, true);
    key(&mut comp, 62, false);
    key(&mut comp, 56, false);
    app.pump(&mut comp);
    assert!(app
        .take()
        .iter()
        .any(|e| matches!(e, Event::CloseRequested { .. })));
}

#[test]
fn client_header_round_trips_and_refuses_bad_values() {
    use ultar_surface::proto::Request as R;
    let r = R::ClientHeader {
        surface: SurfaceId(3),
        on: true,
    };
    assert!(R::decode(42, &[3, 0, 0, 0, 1]).is_ok_and(|x| x == r));
    assert!(R::decode(42, &[3, 0, 0, 0, 2]).is_err());
    assert_eq!(Rights::ALL.0, 16383);
}

/// Security review S-5: unlocked, a call screen never covers a system dialog (a permission
/// or password prompt stays visible above it).
#[test]
fn an_unlocked_call_screen_stays_below_system_dialogs() {
    let mut comp = compositor(config_with(sysdialog_rights()), &[(800, 600)]);
    // One client, as the system dialog service: the call band and a question together.
    let mut dialogs = Peer::hello(&mut comp);
    layer(&mut dialogs, &mut comp, 1, Role::CallScreen, 0xff0000);
    dialogs.window_role(&mut comp, 2, Role::SystemDialog, 0xffffff);
    assert!(dialogs.error().is_none(), "both roles are the service's");
    comp.render_now();
    let w = comp.state.windows.iter().find(|w| w.secure).unwrap();
    let c = w.content();
    let at = pixel(&comp, (c.x + c.w / 2) as u32, (c.y + c.h / 2) as u32);
    assert_eq!(at, 0xffffff, "the dialog is above the call screen");
}

/// Unlocked the call screen is the same band at the top (the owner's decision): what is
/// below it stays visible and takes the pointer.
#[test]
fn an_unlocked_call_screen_is_a_band_at_the_top() {
    let mut comp = compositor(config_with(sysdialog_rights()), &[(800, 600)]);
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0x00ff00);
    let state = WindowState::Maximized;
    app.send(&Request::SetState { surface: s, state });
    app.pump(&mut comp);
    app.draw(&mut comp, s, 0x00ff00);
    let mut dialogs = Peer::hello(&mut comp);
    let call = layer(&mut dialogs, &mut comp, 1, Role::CallScreen, 0x0000ff);
    let band = dialogs.last_configure(call).unwrap();
    let height = 600 * ultar_compositor::state::CALL_BAND_PERCENT as u32 / 100;
    assert_eq!((band.width, band.height), (800, height));
    comp.render_now();
    assert_eq!(pixel(&comp, 400, 100), 0x0000ff, "the band");
    assert_eq!(pixel(&comp, 400, 400), 0x00ff00, "the window below it");
    dialogs.take();
    app.take();
    click(&mut comp, 400.0, 400.0);
    dialogs.pump(&mut comp);
    app.pump(&mut comp);
    assert_eq!(pointer_buttons(&mut dialogs), 0);
    assert_eq!(
        pointer_buttons(&mut app),
        2,
        "a click below the band is the app's"
    );
    click(&mut comp, 400.0, 100.0);
    dialogs.pump(&mut comp);
    assert_eq!(
        pointer_buttons(&mut dialogs),
        2,
        "a click in the band is the call's"
    );
}

/// Security review S-7: the call screen belongs to a system service. In the shipped rights
/// file only the system dialog service holds it (next to its dialogs), and the launcher's
/// file can never hand it to an app.
#[test]
fn only_the_system_dialog_service_holds_the_call_screen() {
    let shipped = include_str!("../../../rootfs/etc/ultar/compositor-rights.toml");
    let table = RightsTable::parse(shipped).unwrap();
    let holders: Vec<u32> = table
        .uids()
        .filter(|uid| table.rights_of(*uid).contains(Rights::CALL_SCREEN))
        .collect();
    assert_eq!(holders, [SYSDIALOG_UID]);
    assert_eq!(
        sysdialog_rights(),
        Rights::SYSTEM_DIALOG.union(Rights::CALL_SCREEN),
        "its dialogs and the call screen, nothing else"
    );
    let grantable = ultar_compositor::app_rights::APP_GRANTABLE;
    assert!(!grantable.contains(Rights::CALL_SCREEN));
}
