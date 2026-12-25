//! The shell's background and bar on another display (`SurfaceOnOutput`, the setting
//! `bar.displays`, OFFEN-PLAN 11.12): they stand there and only there, the bar keeps its room from
//! that display's windows, a sheet of it opens beside it, and nothing of it is left on the main
//! display when the other one goes.

mod common;

use common::*;
use ultar_compositor::geom::Rect;
use ultar_compositor::output::DisplayMode;
use ultar_compositor::state::SurfaceKey;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{
    Edge, ErrorCode, OutputId, Request, Rights, Role, SurfaceId, WindowAction, WindowState,
};

const SHELL_UID: u32 = 5001;
const APP_UID: u32 = 5003;
const BAR: i32 = 56;
/// The main display's bar, the other display's background, bar and its sheet.
const MAIN_BAR: SurfaceId = SurfaceId(1);
const PICTURE: SurfaceId = SurfaceId(2);
const SECOND_BAR: SurfaceId = SurfaceId(3);
const SHEET: SurfaceId = SurfaceId(4);

struct World {
    comp: Compositor,
    shell: Peer,
    main: OutputId,
    second: OutputId,
}

fn panel() -> Role {
    Role::Panel {
        edge: Edge::Bottom,
        size: BAR as u32,
    }
}

/// Two displays, 800 × 600 and 1000 × 700 beside it, a bar on each and a picture on the second.
fn world() -> World {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    let config = Config {
        rights,
        ..test_config()
    };
    let mut comp = compositor(config, &[(800, 600), (1000, 700)]);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let main = comp.state.layout.primary().unwrap().id;
    let second = comp.state.layout.outputs().iter().find(|o| o.id != main);
    let second = second.unwrap().id;
    shell.window_role(&mut comp, MAIN_BAR.0, panel(), 0x111111);
    for (surface, role) in [(PICTURE, Role::Background), (SECOND_BAR, panel())] {
        shell.send(&Request::CreateSurface { surface, role });
        shell.send(&Request::SurfaceOnOutput {
            surface,
            output: second,
        });
        shell.pump(&mut comp);
        shell.draw(&mut comp, surface, 0x222222);
    }
    assert_eq!(shell.error(), None);
    World {
        comp,
        shell,
        main,
        second,
    }
}

impl World {
    fn screen(&self, id: OutputId) -> Rect {
        self.comp.state.layout.get(id).unwrap().logical_rect()
    }

    fn place(&self, surface: SurfaceId) -> Option<Rect> {
        let scene = self.comp.state.scene();
        let own = |k: SurfaceKey| k.surface == surface && k.client == scene[0].key.client;
        scene.iter().find(|p| own(p.key)).map(|p| p.content)
    }
}

fn above_bar(screen: Rect) -> Rect {
    Rect::new(screen.x, screen.y, screen.w, screen.h - BAR)
}

#[test]
fn a_bar_and_a_picture_stand_on_the_display_they_name() {
    let mut w = world();
    let (main, second) = (w.screen(w.main), w.screen(w.second));
    assert_eq!(second, Rect::new(800, 0, 1000, 700));
    assert_eq!(w.place(PICTURE), Some(second));
    let strip = Rect::new(second.x, second.max_y() - BAR, second.w, BAR);
    assert_eq!(w.place(SECOND_BAR), Some(strip));
    let strip = Rect::new(main.x, main.max_y() - BAR, main.w, BAR);
    assert_eq!(w.place(MAIN_BAR), Some(strip));
    // each bar keeps its room from the windows of its own display
    assert_eq!(w.comp.state.work_area(w.main), above_bar(main));
    assert_eq!(w.comp.state.work_area(w.second), above_bar(second));
    // a sheet of the second bar opens beside it
    let role = Role::Popup {
        parent: SECOND_BAR,
        x: 700,
        y: -300,
    };
    w.shell.send(&Request::CreateSurface {
        surface: SHEET,
        role,
    });
    w.shell.pump(&mut w.comp);
    w.shell.fill(&mut w.comp, SHEET, 0, (240, 280), 0x333333);
    let sheet = w.place(SHEET).expect("the sheet is shown");
    assert_eq!((sheet.x, sheet.y), (800 + 700, 700 - BAR - 300));
}

#[test]
fn a_filled_window_follows_the_room_of_its_own_display() {
    let mut w = world();
    let mut app = Peer::hello_as(&mut w.comp, APP_UID);
    app.window(&mut w.comp, 1, 0xff0000);
    let id = w.comp.state.shell_windows()[0].id;
    let output = w.second;
    w.shell
        .send(&Request::WindowToOutput { window: id, output });
    let action = WindowAction::ToggleMaximize;
    w.shell.send(&Request::WindowAction { window: id, action });
    w.shell.pump(&mut w.comp);
    app.pump(&mut w.comp);
    app.draw(&mut w.comp, SurfaceId(1), 0x00ff00);
    let second = w.screen(w.second);
    assert_eq!(w.comp.state.windows[0].state, WindowState::Maximized);
    assert_eq!(w.comp.state.windows[0].frame, above_bar(second));
    // hidden (`bar.autohide`), then gone: the window takes the room
    let hide = |hidden| Request::SetPanelHidden {
        surface: SECOND_BAR,
        hidden,
    };
    w.shell.send(&hide(true));
    w.shell.pump(&mut w.comp);
    app.pump(&mut w.comp);
    app.draw(&mut w.comp, SurfaceId(1), 0x00ff00);
    assert_eq!(w.comp.state.windows[0].frame, second);
    w.shell.send(&hide(false));
    w.shell.send(&Request::DestroySurface {
        surface: SECOND_BAR,
    });
    w.shell.pump(&mut w.comp);
    assert_eq!(w.comp.state.work_area(w.second), second);
    assert_eq!(w.comp.state.work_area(w.main), above_bar(w.screen(w.main)));
}

#[test]
fn nothing_of_the_other_display_comes_to_the_main_one() {
    let mut w = world();
    let main = w.screen(w.main);
    for (mode, there) in [(DisplayMode::Mirror, false), (DisplayMode::Extend, true)] {
        w.comp.state.layout.set_mode(mode);
        assert_eq!(w.place(SECOND_BAR).is_some(), there, "{mode:?}");
        assert_eq!(w.place(PICTURE).is_some(), there, "{mode:?}");
        assert_eq!(w.comp.state.work_area(w.main), above_bar(main));
    }
    // it becomes the main one: its own bar is the shell's first
    w.comp.state.layout.set_primary(w.second);
    assert_eq!(w.place(SECOND_BAR), None);
    assert!(w.place(MAIN_BAR).is_some());
}

#[test]
fn only_the_shell_and_only_a_background_or_bar() {
    let mut w = world();
    let on = |surface| Request::SurfaceOnOutput {
        surface,
        output: OutputId(2),
    };
    let mut app = Peer::hello_as(&mut w.comp, APP_UID);
    app.window(&mut w.comp, 1, 0xff0000);
    app.send(&on(SurfaceId(1)));
    app.pump(&mut w.comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
    let role = Role::Popup {
        parent: MAIN_BAR,
        x: 0,
        y: -90,
    };
    w.shell.send(&Request::CreateSurface {
        surface: SHEET,
        role,
    });
    w.shell.send(&on(SHEET));
    w.shell.pump(&mut w.comp);
    assert_eq!(w.shell.error(), Some(ErrorCode::UnknownObject));
}
