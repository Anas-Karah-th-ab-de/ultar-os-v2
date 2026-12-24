//! The helper's capture (`Request::CaptureMasked`): system dialogs and the shell's sheets
//! come black, the app windows and the bar stay; the person's own screenshot stays whole.

mod common;

use common::*;
use std::os::unix::net::UnixStream;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{Edge, Event, OutputId, Request, Rights, Role, SurfaceId};

fn my_uid() -> u32 {
    let (a, _b) = UnixStream::pair().unwrap();
    ultar_compositor::server::peer_of(&a).uid
}

fn config_all() -> Config {
    let mut table = RightsTable::default();
    table.grant(my_uid(), Rights::ALL);
    Config {
        rights: table,
        ..test_config()
    }
}

/// The whole frame a capture sent (`width`, pixels as `0xRRGGBB`).
fn captured(p: &mut Peer, comp: &mut Compositor, request: Request) -> (u32, Vec<u32>) {
    p.take();
    p.send(&request);
    let mut rows = Vec::new();
    let mut width = 0;
    for _ in 0..64 {
        p.pump(comp);
        comp.dispatch(Some(std::time::Duration::ZERO)).unwrap();
        let mut done = false;
        for e in p.take() {
            if let Event::CaptureData {
                width: w,
                data,
                last,
                ..
            } = e
            {
                width = w;
                rows.extend(
                    data.chunks_exact(4)
                        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) & 0xff_ffff),
                );
                done |= last;
            }
        }
        if done {
            return (width, rows);
        }
    }
    panic!("the capture did not end");
}

fn at((width, px): &(u32, Vec<u32>), x: i32, y: i32) -> u32 {
    px[(y as u32 * width + x as u32) as usize]
}

fn centre(r: ultar_compositor::geom::Rect) -> (i32, i32) {
    (r.x + r.w / 2, r.y + r.h / 2)
}

/// A screen with the bar, the helper's figure (a popup of the bar), an app window and a
/// system dialog; the peers stay open as long as it lives.
struct Screen {
    comp: Compositor,
    shell: Peer,
    _app: Peer,
    _dialog: Peer,
    figure_at: (i32, i32),
    dialog_at: (i32, i32),
    app_at: (i32, i32),
}

/// The shell with its bar at the bottom and the helper's figure (a popup of the bar, at
/// the top left) as surface 2.
fn shell_with_figure(comp: &mut Compositor) -> Peer {
    let mut shell = Peer::hello(comp);
    let bar = SurfaceId(1);
    shell.send(&Request::CreateSurface {
        surface: bar,
        role: Role::Panel {
            edge: Edge::Bottom,
            size: 48,
        },
    });
    shell.pump(comp);
    let c = shell.last_configure(bar).unwrap();
    shell.fill(comp, bar, c.serial, (c.width, c.height), 0x00ff00);
    shell.send(&Request::CreateSurface {
        surface: SurfaceId(2),
        role: Role::Popup {
            parent: bar,
            x: 8,
            y: -400,
        },
    });
    shell.pump(comp);
    shell.fill(comp, SurfaceId(2), 0, (64, 64), 0x0000ff);
    shell
}

fn screen() -> Screen {
    let mut comp = compositor(config_all(), &[(800, 600)]);
    let shell = shell_with_figure(&mut comp);
    let mut app = Peer::hello(&mut comp);
    app.window(&mut comp, 1, 0xff0000);
    let mut dialog = Peer::hello(&mut comp);
    dialog.window_role(&mut comp, 1, Role::SystemDialog, 0xffffff);
    comp.render_now();

    let figure_at = centre(
        comp.state
            .scene()
            .iter()
            .find(|p| p.key.surface == SurfaceId(2) && p.window.is_none())
            .unwrap()
            .content,
    );
    let window = |secure: bool| {
        comp.state
            .windows
            .iter()
            .find(|w| w.secure == secure)
            .unwrap()
            .content()
    };
    let dialog_at = centre(window(true));
    let app_rect = window(false);
    // a corner of the app window that the dialog does not cover
    let app_at = (app_rect.x + 2, app_rect.y + 2);
    Screen {
        comp,
        shell,
        _app: app,
        _dialog: dialog,
        figure_at,
        dialog_at,
        app_at,
    }
}

#[test]
fn the_helpers_capture_blacks_out_dialogs_and_shell_sheets_but_not_apps() {
    let Screen {
        mut comp,
        mut shell,
        figure_at,
        dialog_at,
        app_at,
        // kept open: a dropped peer takes its windows along
        _app: _app_peer,
        _dialog: _dialog_peer,
    } = screen();
    let bar_at = (400, 590);
    let whole = captured(
        &mut shell,
        &mut comp,
        Request::Capture {
            output: OutputId(0),
        },
    );
    assert_eq!(
        at(&whole, dialog_at.0, dialog_at.1),
        0xffffff,
        "screenshot whole"
    );
    // dimmed below the dialog, but there
    assert_ne!(at(&whole, figure_at.0, figure_at.1), 0);

    let seen = captured(
        &mut shell,
        &mut comp,
        Request::CaptureMasked {
            output: OutputId(0),
        },
    );
    assert_eq!(
        at(&seen, dialog_at.0, dialog_at.1),
        0,
        "system dialog black"
    );
    assert_eq!(at(&seen, figure_at.0, figure_at.1), 0, "shell sheet black");
    assert_ne!(at(&seen, app_at.0, app_at.1), 0, "app window stays");
    assert_ne!(at(&seen, bar_at.0, bar_at.1), 0, "bar stays");
    let front = front_window(&mut shell, &mut comp);
    assert_eq!(front, None, "no name while a system dialog is open");
    // the next plain capture is whole again
    let again = captured(
        &mut shell,
        &mut comp,
        Request::Capture {
            output: OutputId(0),
        },
    );
    assert_eq!(at(&again, dialog_at.0, dialog_at.1), 0xffffff);
}

#[test]
fn an_app_without_the_capture_right_cannot_ask_for_the_helpers_capture() {
    let mut comp = compositor(test_config(), &[(320, 200)]);
    let mut p = Peer::hello(&mut comp);
    p.send(&Request::CaptureMasked {
        output: OutputId(0),
    });
    p.pump(&mut comp);
    assert_eq!(p.error(), Some(ultar_surface::proto::ErrorCode::Permission));
    // nor the name of the window in front
    let mut p = Peer::hello(&mut comp);
    p.send(&Request::FrontWindow);
    p.pump(&mut comp);
    assert_eq!(p.error(), Some(ultar_surface::proto::ErrorCode::Permission));
}

/// The title of the window in front, as the helper gets it.
fn front_window(p: &mut Peer, comp: &mut Compositor) -> Option<String> {
    p.take();
    p.send(&Request::FrontWindow);
    p.pump(comp);
    let mut events = p.take().into_iter();
    let front = events.find_map(|e| match e {
        Event::FrontWindow(front) => Some(front),
        _ => None,
    });
    front.expect("answered").map(|f| f.title)
}

/// OFFEN-PLAN 5.2a: a window whose password field is typed in comes black, also after the
/// helper's own sheet took the keyboard; it is seen again once the person types elsewhere in it.
#[test]
fn a_window_with_a_password_field_comes_black_until_the_person_leaves_the_field() {
    let mut comp = compositor(config_all(), &[(800, 600)]);
    let mut shell = shell_with_figure(&mut comp);
    let mut app = Peer::hello(&mut comp);
    let window = app.window(&mut comp, 1, 0xff0000);
    comp.render_now();
    let place = comp.state.windows[0].content();
    let field = |app: &mut Peer, comp: &mut Compositor, kind: Option<u8>| {
        app.send(&Request::TextInput {
            surface: window,
            enabled: kind.is_some(),
            purpose: kind.unwrap_or(0),
        });
        app.pump(comp);
    };
    app.send(&Request::SetTitle {
        surface: window,
        title: "Sign in".into(),
    });
    app.pump(&mut comp);
    // the pixels and the name of the window go together
    let seen = |shell: &mut Peer, comp: &mut Compositor| {
        let request = Request::CaptureMasked {
            output: OutputId(0),
        };
        let frame = captured(shell, comp, request);
        let shown = at(&frame, place.x + 2, place.y + place.h - 4) != 0;
        let front = front_window(shell, comp);
        assert_eq!(front.as_deref(), shown.then_some("Sign in"));
        shown
    };
    assert!(seen(&mut shell, &mut comp), "no field");
    field(&mut app, &mut comp, Some(0));
    assert!(seen(&mut shell, &mut comp), "a plain text field");
    for secret in [2, 3] {
        field(&mut app, &mut comp, Some(secret));
        assert!(!seen(&mut shell, &mut comp), "password or PIN {secret}");
        // the helper's sheet takes the keyboard: the app reports its field gone
        let sheet = Request::ShellFocus {
            surface: SurfaceId(2),
        };
        shell.send(&sheet);
        shell.pump(&mut comp);
        field(&mut app, &mut comp, None);
        assert!(!seen(&mut shell, &mut comp), "still shown behind the sheet");
        // back in the window, the person goes on to something that is no field
        let window = SurfaceId(0);
        shell.send(&Request::ShellFocus { surface: window });
        shell.pump(&mut comp);
        field(&mut app, &mut comp, None);
        assert!(seen(&mut shell, &mut comp), "left the field");
    }
    // the person's own screenshot is not touched
    field(&mut app, &mut comp, Some(2));
    let whole = Request::Capture {
        output: OutputId(0),
    };
    let whole = captured(&mut shell, &mut comp, whole);
    assert_ne!(at(&whole, place.x + 2, place.y + place.h - 4), 0);
}
