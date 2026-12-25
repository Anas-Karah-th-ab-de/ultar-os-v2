//! "Your usual" (OFFEN-PLAN 5.3b), the compositor's part: the shell learns where the windows
//! stand, and the next window of an app opens at the place the person kept – docked, over the
//! whole screen, free to the point, on its display and workspace. Only the shell may ask, and
//! while the session is locked it learns and moves nothing; a place is for one window and for a
//! minute.

mod common;

use common::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use ultar_compositor::backend::Headless;
use ultar_compositor::geom::Rect;
use ultar_compositor::{Clock, Compositor, Config, RightsTable};
use ultar_surface::proto::{
    Dock, ErrorCode, Event, PlacesRequest, Request, Rights, Role, Spot, SurfaceId, WindowPlace,
    WindowState,
};

const SHELL_UID: u32 = 5001;
const LOCK_UID: u32 = 5002;
const APP_UID: u32 = 5003;
const SCREEN: Rect = Rect::new(0, 0, 1280, 800);
const BESIDE: Rect = Rect::new(1280, 0, 1000, 700);
const FILES: &str = "org.ultar.files";
const EDITOR: &str = "org.ultar.editor";

struct TestClock(Arc<AtomicU64>);

impl Clock for TestClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// The compositor with two displays, the shell, and the time.
fn setup() -> (Compositor, Peer, Arc<AtomicU64>) {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    rights.grant(LOCK_UID, Rights::LOCK_SCREEN.union(Rights::SYSTEM_DIALOG));
    let config = Config {
        rights,
        ..test_config()
    };
    let clock = Arc::new(AtomicU64::new(1_000));
    let mut comp = Compositor::new(
        config,
        Box::new(Headless::new(&[(1280, 800), (1000, 700)])),
        Box::new(TestClock(clock.clone())),
    );
    let shell = Peer::hello_as(&mut comp, SHELL_UID);
    (comp, shell, clock)
}

/// The person starts `app`: its window, in front.
fn open(comp: &mut Compositor, app: &str) -> Peer {
    let mut peer = Peer::hello_app(comp, APP_UID, app);
    person_asks(comp);
    peer.window(comp, 1, 0x20_4060);
    peer
}

fn put(comp: &mut Compositor, shell: &mut Peer, place: WindowPlace) {
    shell.send(&Request::Places(PlacesRequest::Put(vec![place])));
    shell.pump(comp);
    assert_eq!(shell.error(), None);
}

fn places(comp: &mut Compositor, shell: &mut Peer) -> Vec<WindowPlace> {
    shell.events.clear();
    shell.send(&Request::Places(PlacesRequest::Ask));
    shell.pump(comp);
    let told = shell.events.iter().find_map(|e| match e {
        Event::Places(places) => Some(places.clone()),
        _ => None,
    });
    told.expect("an answer")
}

fn at(app: &str, spot: Spot, display: u8, workspace: u8) -> WindowPlace {
    WindowPlace {
        app_id: app.into(),
        spot,
        display,
        workspace,
    }
}

/// The frame and state of the last window.
fn last(comp: &Compositor) -> (Rect, WindowState) {
    let w = comp.state.windows.last().expect("a window");
    (w.frame, w.state)
}

#[test]
fn what_is_kept_opens_where_it_stood_point_for_point() {
    let (mut comp, mut shell, _) = setup();
    let free = Spot::Free {
        x: 1_111,
        y: 537,
        w: 4_321,
        h: 5_999,
    };
    let usual = [
        at(FILES, Spot::Docked(Dock::Left), 0, 0), // physical
        at(EDITOR, free, 0, 0),
        at("foreign.apk-chat", Spot::Full, 1, 0),
    ];
    // the person arranges the windows …
    let mut apps = Vec::new();
    for place in &usual {
        apps.push(open(&mut comp, &place.app_id));
        put(&mut comp, &mut shell, place.clone());
        let app = apps.last_mut().unwrap();
        app.pump(&mut comp);
        app.draw(&mut comp, SurfaceId(1), 0x20_4060);
    }
    let kept = places(&mut comp, &mut shell);
    let frames: Vec<_> = comp
        .state
        .windows
        .iter()
        .map(|w| (w.frame, w.state))
        .collect();
    assert_eq!(frames[0], (Rect::new(0, 0, 640, 800), WindowState::Normal));
    assert_eq!(frames[2], (BESIDE, WindowState::Maximized));
    let names: Vec<&str> = kept.iter().map(|p| p.app_id.as_str()).collect();
    assert_eq!(names, [FILES, EDITOR, "foreign.apk-chat"], "bottom to top");
    assert_eq!((kept[0].spot, kept[2].spot), (usual[0].spot, Spot::Full));
    assert_eq!((kept[1].display, kept[2].display), (0, 1));
    // … closes them, and has them back: each opens at once in its size and at its place
    drop(apps);
    comp.dispatch(Some(std::time::Duration::ZERO)).unwrap();
    assert!(places(&mut comp, &mut shell).is_empty());
    shell.send(&Request::Places(PlacesRequest::Put(kept.clone())));
    shell.pump(&mut comp);
    let mut apps = Vec::new();
    for (place, frame) in kept.iter().zip(&frames) {
        let app = open(&mut comp, &place.app_id);
        // told first, before the app draws: the size it has there
        let first = app.events.iter().find_map(|e| match e {
            Event::Configure(c) => Some((c.width as i32, c.height as i32)),
            _ => None,
        });
        let content = comp.state.windows.last().unwrap().content();
        assert_eq!(first, Some((content.w, content.h)), "{}", place.app_id);
        assert_eq!(last(&comp), *frame, "{}", place.app_id);
        apps.push(app);
    }
    assert_eq!(places(&mut comp, &mut shell), kept);
}

#[test]
fn a_place_is_for_one_window_and_for_a_minute() {
    let (mut comp, mut shell, clock) = setup();
    let _usual = open(&mut comp, "org.ultar.other");
    let (centred, _) = last(&comp);
    let left = || at(FILES, Spot::Docked(Dock::Left), 0, 0); // physical
    put(&mut comp, &mut shell, left());
    let mut files = open(&mut comp, FILES);
    assert_eq!(last(&comp).0.x, 0);
    // its second window opens as every window does
    files.window(&mut comp, 2, 0x20_4060);
    assert_eq!(last(&comp).0.w, centred.w);
    // kept, but the app came too late
    put(&mut comp, &mut shell, at(EDITOR, Spot::Full, 0, 0));
    clock.fetch_add(60_001, Ordering::SeqCst);
    comp.dispatch(Some(std::time::Duration::ZERO)).unwrap();
    let _editor = open(&mut comp, EDITOR);
    assert_eq!(last(&comp).1, WindowState::Normal);
    // an open window goes there at once; the one that is minimised comes back for it
    put(
        &mut comp,
        &mut shell,
        at(EDITOR, Spot::Docked(Dock::Right), 0, 0),
    ); // physical
    let place = |comp: &mut Compositor, shell: &mut Peer| {
        let all = places(comp, shell);
        all.into_iter().rfind(|p| p.app_id == EDITOR).unwrap().spot
    };
    let right = Spot::Docked(Dock::Right); // physical
    assert_eq!(place(&mut comp, &mut shell), right);
    let i = comp.state.windows.len() - 1;
    comp.state.set_window_state(i, WindowState::Minimized, None);
    assert_eq!(
        place(&mut comp, &mut shell),
        right,
        "where it comes back to"
    );
    put(&mut comp, &mut shell, at(EDITOR, right, 0, 0));
    assert_ne!(last(&comp).1, WindowState::Minimized);
}

#[test]
fn a_place_on_a_workspace_or_a_display_that_is_gone() {
    let (mut comp, mut shell, _) = setup();
    put(&mut comp, &mut shell, at(FILES, Spot::Full, 0, 2));
    let _files = open(&mut comp, FILES);
    let ws = comp.state.workspaces();
    assert_eq!(
        (ws.current, ws.count),
        (0, 3),
        "the person stays where they are"
    );
    assert_eq!(places(&mut comp, &mut shell)[0].workspace, 2);
    // the third display is not there any more: the main one
    put(&mut comp, &mut shell, at(EDITOR, Spot::Full, 2, 0));
    let _editor = open(&mut comp, EDITOR);
    assert_eq!(last(&comp).0, SCREEN);
}

#[test]
fn an_app_opens_no_smaller_than_it_needs_and_in_reach() {
    let (mut comp, mut shell, _) = setup();
    let far = Spot::Free {
        x: 29_000,
        y: 0,
        w: 500,
        h: 500,
    };
    put(&mut comp, &mut shell, at(FILES, far, 0, 0));
    let mut files = Peer::hello_app(&mut comp, APP_UID, FILES);
    let surface = SurfaceId(1);
    files.send(&Request::CreateSurface {
        surface,
        role: Role::Toplevel,
    });
    files.send(&Request::SetSizeLimits {
        surface,
        min: (400, 300),
        max: (0, 0),
    });
    files.pump(&mut comp);
    files.draw(&mut comp, surface, 0x20_4060);
    let (frame, _) = last(&comp);
    assert_eq!((frame.w, comp.state.windows[0].content().h), (400, 300));
    let all = SCREEN.w + BESIDE.w;
    assert!(frame.x < all, "its title bar can be grabbed: {frame:?}");
}

#[test]
fn only_the_shell_asks_never_while_locked_and_a_system_dialog_has_no_place() {
    let (mut comp, mut shell, _) = setup();
    let mut system = Peer::hello_as(&mut comp, LOCK_UID);
    system.window_role(&mut comp, 1, Role::SystemDialog, 0x20_4060);
    let _files = open(&mut comp, FILES);
    let told = places(&mut comp, &mut shell);
    assert_eq!(told.len(), 1, "{told:?}");
    let wish = at(FILES, Spot::Full, 0, 0);
    for ask in [PlacesRequest::Ask, PlacesRequest::Put(vec![wish.clone()])] {
        let mut app = Peer::hello_app(&mut comp, APP_UID, EDITOR);
        app.send(&Request::Places(ask));
        app.pump(&mut comp);
        assert_eq!(app.error(), Some(ErrorCode::Permission));
        assert!(!app.events.iter().any(|e| matches!(e, Event::Places(_))));
    }
    system.window_role(&mut comp, 2, Role::Lock, 0x20_4060);
    assert!(comp.state.locked());
    put(&mut comp, &mut shell, wish);
    put(&mut comp, &mut shell, at(EDITOR, Spot::Full, 0, 0));
    assert!(places(&mut comp, &mut shell).is_empty());
    let _editor = open(&mut comp, EDITOR);
    assert_eq!(last(&comp).1, WindowState::Normal, "nothing waits either");
    let state = comp.state.windows.iter().find(|w| !w.secure).unwrap().state;
    assert_eq!(state, WindowState::Normal, "nothing moved");
}
