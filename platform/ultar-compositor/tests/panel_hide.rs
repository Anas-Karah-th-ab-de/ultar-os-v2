//! A shell panel hidden in place (`Request::SetPanelHidden`, the setting `bar.autohide`):
//! it reserves nothing and is not drawn, the line at its screen edge brings it back, only
//! the shell may ask for it and only for its own panel – and maximised and snapped windows
//! follow the work area.

mod common;

use common::*;
use ultar_compositor::decor::TITLEBAR;
use ultar_compositor::geom::Rect;
use ultar_compositor::wm::Snap;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{
    Edge, ErrorCode, Event, OutputId, Request, Rights, Role, SurfaceId, WindowState,
};

const SHELL_UID: u32 = 5001;
const APP_UID: u32 = 5003;
const DIALOG_UID: u32 = 5004;
const BAR: SurfaceId = SurfaceId(1);
const BAR_H: u32 = 40;
const BAR_COLOR: u32 = 0x101010;
const SHEET_COLOR: u32 = 0x00aa00;

fn config() -> Config {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    rights.grant(DIALOG_UID, Rights::SYSTEM_DIALOG);
    Config {
        rights,
        ..test_config()
    }
}

/// The bar: a panel at the top edge.
fn bar(shell: &mut Peer, comp: &mut Compositor) {
    let role = Role::Panel {
        edge: Edge::Top,
        size: BAR_H,
    };
    shell.send(&Request::CreateSurface { surface: BAR, role });
    shell.pump(comp);
    let c = shell.last_configure(BAR).unwrap();
    shell.fill(comp, BAR, c.serial, (c.width, c.height), BAR_COLOR);
}

fn hide(shell: &mut Peer, comp: &mut Compositor, hidden: bool) {
    let surface = BAR;
    shell.send(&Request::SetPanelHidden { surface, hidden });
    shell.pump(comp);
}

fn pixel(comp: &mut Compositor, x: u32, y: u32) -> u32 {
    comp.render_now();
    let f = comp.frame(OutputId(0)).unwrap();
    f.data()[(y * f.width() + x) as usize] & 0xff_ffff
}

fn work(comp: &Compositor) -> Rect {
    comp.state.work_area(OutputId(0))
}

/// The size the app was last asked for (content: the frame without the title bar).
fn asked(app: &mut Peer, comp: &mut Compositor, s: SurfaceId) -> (u32, u32) {
    app.pump(comp);
    let c = app.last_configure(s).unwrap();
    (c.width, c.height)
}

fn maximized(app: &mut Peer, comp: &mut Compositor, id: u32) -> SurfaceId {
    let s = app.window(comp, id, 0xff0000);
    let state = WindowState::Maximized;
    app.send(&Request::SetState { surface: s, state });
    app.pump(comp);
    app.draw(comp, s, 0xff0000);
    s
}

fn enters(p: &mut Peer, comp: &mut Compositor, s: SurfaceId) -> usize {
    p.pump(comp);
    let on = |e: &Event| matches!(e, Event::PointerEnter { surface, .. } if *surface == s);
    p.take().iter().filter(|e| on(e)).count()
}

/// Without the request everything is as before: the panel reserves its edge and is drawn.
#[test]
fn a_panel_reserves_its_edge_by_default() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    bar(&mut shell, &mut comp);
    let s = maximized(&mut app, &mut comp, 1);
    assert_eq!(work(&comp), Rect::new(0, 40, 800, 560));
    assert_eq!(asked(&mut app, &mut comp, s), (800, 560 - TITLEBAR as u32));
    assert_eq!(pixel(&mut comp, 400, 20), BAR_COLOR);
    assert!(!comp.state.panel_hidden(comp.state.layers[0]));
    assert!(shell.error().is_none() && app.error().is_none());
}

/// Hidden: the work area is the whole screen, the maximised window is asked to fill it and
/// is drawn where the bar was; shown again, it shrinks back.
#[test]
fn a_hidden_panel_reserves_nothing_and_the_maximised_window_follows() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    bar(&mut shell, &mut comp);
    let s = maximized(&mut app, &mut comp, 1);
    app.take();

    hide(&mut shell, &mut comp, true);
    assert_eq!(work(&comp), Rect::new(0, 0, 800, 600));
    assert_eq!(asked(&mut app, &mut comp, s), (800, 600 - TITLEBAR as u32));
    assert_eq!(app.last_configure(s).unwrap().state, WindowState::Maximized);
    app.draw(&mut comp, s, 0xff0000);
    assert_ne!(pixel(&mut comp, 400, 20), BAR_COLOR, "not drawn");
    assert_eq!(pixel(&mut comp, 400, 0), pixel(&mut comp, 400, 20));
    assert_eq!(pixel(&mut comp, 400, 300), 0xff0000);
    // asking twice changes nothing and sends nothing
    app.take();
    hide(&mut shell, &mut comp, true);
    app.pump(&mut comp);
    assert!(app.last_configure(s).is_none());

    hide(&mut shell, &mut comp, false);
    assert_eq!(work(&comp), Rect::new(0, 40, 800, 560));
    assert_eq!(asked(&mut app, &mut comp, s), (800, 560 - TITLEBAR as u32));
    app.draw(&mut comp, s, 0xff0000);
    assert_eq!(pixel(&mut comp, 400, 20), BAR_COLOR);
    assert!(shell.error().is_none() && app.error().is_none());
}

/// Snapped windows follow too; a free window and a minimised one are left alone.
#[test]
fn snapped_windows_follow_and_free_windows_stay() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    bar(&mut shell, &mut comp);
    let half = app.window(&mut comp, 1, 0xff0000);
    let free = app.window(&mut comp, 2, 0x0000ff);
    comp.state
        .set_window_state(0, WindowState::Normal, Some(Snap::Left));
    assert_eq!(
        asked(&mut app, &mut comp, half),
        (400, 560 - TITLEBAR as u32)
    );
    app.draw(&mut comp, half, 0xff0000);
    app.take();

    hide(&mut shell, &mut comp, true);
    assert_eq!(
        asked(&mut app, &mut comp, half),
        (400, 600 - TITLEBAR as u32)
    );
    assert!(app.last_configure(free).is_none(), "a free window stays");
    assert!(shell.error().is_none() && app.error().is_none());
}

/// A panel that appears or goes moves the windows as well (the shell started late, or died).
#[test]
fn a_panel_that_comes_or_goes_moves_the_maximised_window() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    let s = maximized(&mut app, &mut comp, 1);
    assert_eq!(asked(&mut app, &mut comp, s), (800, 600 - TITLEBAR as u32));
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    bar(&mut shell, &mut comp);
    assert_eq!(asked(&mut app, &mut comp, s), (800, 560 - TITLEBAR as u32));
    app.draw(&mut comp, s, 0xff0000);
    hide(&mut shell, &mut comp, true);
    assert_eq!(asked(&mut app, &mut comp, s), (800, 600 - TITLEBAR as u32));
    hide(&mut shell, &mut comp, false);
    app.draw(&mut comp, s, 0xff0000);
    // the shell dies: its panel goes, and with it what it reserved
    drop(shell);
    app.pump(&mut comp);
    assert_eq!(work(&comp), Rect::new(0, 0, 800, 600));
    assert_eq!(asked(&mut app, &mut comp, s), (800, 600 - TITLEBAR as u32));
    assert!(app.error().is_none());
}

/// The line at the screen edge of a hidden panel takes the pointer: the panel gets the
/// usual `PointerEnter`. One point further in the pointer is the window's.
#[test]
fn the_pointer_at_the_edge_enters_the_hidden_panel() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    bar(&mut shell, &mut comp);
    let s = maximized(&mut app, &mut comp, 1);
    move_to(&mut comp, 400.0, 300.0);
    hide(&mut shell, &mut comp, true);
    app.draw(&mut comp, s, 0xff0000);
    shell.take();

    move_to(&mut comp, 400.0, 20.0);
    assert_eq!(enters(&mut shell, &mut comp, BAR), 0, "where the bar was");
    move_to(&mut comp, 400.0, 1.0);
    assert_eq!(enters(&mut shell, &mut comp, BAR), 0, "one point in");
    move_to(&mut comp, 400.0, 0.0);
    assert_eq!(enters(&mut shell, &mut comp, BAR), 1, "the edge");
    // shown again, the pointer is on the bar: no second enter
    hide(&mut shell, &mut comp, false);
    move_to(&mut comp, 410.0, 10.0);
    assert_eq!(enters(&mut shell, &mut comp, BAR), 0);
    assert!(shell.error().is_none());
}

/// The edge line is at the panel's place in the stack: below a system dialog (modal) and
/// gone while the session is locked – it can take nothing from the trusted surfaces.
#[test]
fn the_edge_line_stays_below_system_dialogs() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    bar(&mut shell, &mut comp);
    hide(&mut shell, &mut comp, true);
    let mut dialog = Peer::hello_as(&mut comp, DIALOG_UID);
    dialog.window_role(&mut comp, 1, Role::SystemDialog, 0xffffff);
    shell.take();
    move_to(&mut comp, 400.0, 300.0);
    move_to(&mut comp, 400.0, 0.0);
    assert_eq!(enters(&mut shell, &mut comp, BAR), 0);
    assert!(shell.error().is_none());
}

/// Popups of a hidden panel are hidden with it and lose the keyboard; they are back when
/// the panel is shown.
#[test]
fn popups_of_a_hidden_panel_are_hidden_and_lose_the_keyboard() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    bar(&mut shell, &mut comp);
    let sheet = SurfaceId(2);
    let role = Role::Popup {
        parent: BAR,
        x: 100,
        y: 48,
    };
    shell.send(&Request::CreateSurface {
        surface: sheet,
        role,
    });
    shell.pump(&mut comp);
    shell.fill(&mut comp, sheet, 0, (200, 100), SHEET_COLOR);
    shell.send(&Request::ShellFocus { surface: sheet });
    shell.pump(&mut comp);
    assert_eq!(pixel(&mut comp, 150, 100), SHEET_COLOR);
    shell.take();

    hide(&mut shell, &mut comp, true);
    assert_ne!(pixel(&mut comp, 150, 100), SHEET_COLOR);
    let lost = |e: &Event| matches!(e, Event::ShellFocusLost { surface } if *surface == sheet);
    assert!(shell.events.iter().any(lost));
    // the hidden sheet takes neither the pointer nor the keyboard
    move_to(&mut comp, 150.0, 100.0);
    assert_eq!(enters(&mut shell, &mut comp, sheet), 0);
    shell.send(&Request::ShellFocus { surface: sheet });
    shell.pump(&mut comp);
    assert_eq!(comp.state.session.shell.focus, None);

    hide(&mut shell, &mut comp, false);
    assert_eq!(pixel(&mut comp, 150, 100), SHEET_COLOR);
    assert!(shell.error().is_none());
}

/// A sheet of the bar, shown at (100, 48).
fn sheet(shell: &mut Peer, comp: &mut Compositor) -> SurfaceId {
    let surface = SurfaceId(2);
    let role = Role::Popup {
        parent: BAR,
        x: 100,
        y: 48,
    };
    shell.send(&Request::CreateSurface { surface, role });
    shell.pump(comp);
    shell.fill(comp, surface, 0, (200, 100), SHEET_COLOR);
    surface
}

/// Gerätelauf 25.12.2026 (9.12, 9.7a): over a film and a slide show in full screen the bar stayed
/// and covered their lower edge. The window in front has the whole display, for the pointer too;
/// the bar is back with the end of the full screen and beside another window.
#[test]
fn a_fullscreen_window_has_the_whole_display() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    bar(&mut shell, &mut comp);
    let s = app.window(&mut comp, 1, 0xff0000);
    assert_eq!(pixel(&mut comp, 700, 20), BAR_COLOR);
    let mut state = |app: &mut Peer, comp: &mut Compositor, state| {
        app.send(&Request::SetState { surface: s, state });
        app.pump(comp);
        app.draw(comp, s, 0xff0000);
    };
    state(&mut app, &mut comp, WindowState::Fullscreen);
    assert_eq!(pixel(&mut comp, 700, 20), 0xff0000, "the film, not the bar");
    move_to(&mut comp, 400.0, 300.0);
    shell.take();
    move_to(&mut comp, 700.0, 20.0);
    assert_eq!(enters(&mut shell, &mut comp, BAR), 0, "nor for the pointer");
    assert_eq!(comp.state.pointer.focus.map(|f| f.key.surface), Some(s));
    // the room of the bar is still reserved: no other window moves
    assert_eq!(work(&comp), Rect::new(0, 40, 800, 560));
    // another window in front of it: the bar as usual
    let other = app.window(&mut comp, 2, 0x0000ff);
    assert_eq!(pixel(&mut comp, 700, 20), BAR_COLOR);
    app.send(&Request::DestroySurface { surface: other });
    app.pump(&mut comp);
    assert_eq!(pixel(&mut comp, 700, 20), 0xff0000);
    state(&mut app, &mut comp, WindowState::Normal);
    assert_eq!(pixel(&mut comp, 700, 20), BAR_COLOR);
    assert!(shell.error().is_none() && app.error().is_none());
}

/// Over a fullscreen window a notification shows without the bar; the start sheet, which has the
/// keyboard, brings the bar along and takes it with it again.
#[test]
fn over_a_fullscreen_window_a_sheet_brings_the_bar_and_a_notification_does_not() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    bar(&mut shell, &mut comp);
    let s = app.window(&mut comp, 1, 0xff0000);
    let state = WindowState::Fullscreen;
    app.send(&Request::SetState { surface: s, state });
    app.pump(&mut comp);
    app.draw(&mut comp, s, 0xff0000);
    let surface = sheet(&mut shell, &mut comp);
    assert_eq!(pixel(&mut comp, 150, 100), SHEET_COLOR);
    assert_eq!(pixel(&mut comp, 700, 20), 0xff0000);
    for (surface, bar) in [(surface, BAR_COLOR), (SurfaceId(0), 0xff0000)] {
        shell.send(&Request::ShellFocus { surface });
        shell.pump(&mut comp);
        assert_eq!(pixel(&mut comp, 700, 20), bar);
        assert_eq!(pixel(&mut comp, 150, 100), SHEET_COLOR);
    }
    assert!(shell.error().is_none() && app.error().is_none());
}

/// Only the shell, and only for a panel of its own.
#[test]
fn only_the_shell_hides_and_only_its_own_panel() {
    let mut comp = compositor(config(), &[(800, 600)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    bar(&mut shell, &mut comp);

    // an app: no right, whatever surface it names (its own window or the bar's number)
    let mut app = Peer::hello_as(&mut comp, APP_UID);
    app.window(&mut comp, 1, 0xff0000);
    let (surface, hidden) = (BAR, true);
    app.send(&Request::SetPanelHidden { surface, hidden });
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
    assert_eq!(work(&comp), Rect::new(0, 40, 800, 560));

    // a second shell client: the bar is not its surface
    let mut other = Peer::hello_as(&mut comp, SHELL_UID);
    other.send(&Request::SetPanelHidden { surface, hidden });
    other.pump(&mut comp);
    assert_eq!(other.error(), Some(ErrorCode::UnknownObject));

    // the shell itself: a popup or a window is not a panel
    let mut shell2 = Peer::hello_as(&mut comp, SHELL_UID);
    let surface = shell2.window(&mut comp, 5, 0x00ff00);
    shell2.send(&Request::SetPanelHidden { surface, hidden });
    shell2.pump(&mut comp);
    assert_eq!(shell2.error(), Some(ErrorCode::UnknownObject));

    assert_eq!(work(&comp), Rect::new(0, 40, 800, 560));
    assert!(shell.error().is_none());
}
