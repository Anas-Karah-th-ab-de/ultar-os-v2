//! What an app or the shell draws is never squeezed or stretched (N-171, seen on 26 December 2026: a sheet of the bar,
//! higher than the screen, was squeezed into it – lines were missing, and clicks went beside what they showed). A popup
//! larger than the room it gets is cut off at its edge, and the pointer and touch find the point that is drawn there.

mod common;

use common::*;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_hal::InputEventKind;
use ultar_surface::proto::{
    BufferId, ColourFilter, Edge, Event, OutputId, PixelFormat, Rect, Request, Rights, Role,
    SurfaceId,
};
use ultar_ui::Lang;

const SHELL_UID: u32 = 5001;

fn desk(lang: Lang, size: (u32, u32), scale: u32) -> (Compositor, Peer) {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL.union(Rights::OUTPUT_CONFIG));
    let config = Config {
        rights,
        lang,
        ..test_config()
    };
    let mut comp = compositor(config, &[size]);
    let id = comp.state.layout.primary().unwrap().id;
    comp.state.layout.set_scale(id, scale);
    comp.state.outputs_changed();
    let shell = Peer::hello_as(&mut comp, SHELL_UID);
    (comp, shell)
}

/// Every pixel says where in the picture it stands.
fn picture(peer: &mut Peer, comp: &mut Compositor, s: SurfaceId, (w, h): (u32, u32)) {
    let buffer = BufferId(5000 + s.0);
    let format = PixelFormat::Xrgb8888;
    if peer.buffers.contains(&buffer.0) {
        peer.send(&Request::DestroyBuffer { buffer });
    }
    peer.buffers.push(buffer.0);
    peer.send(&Request::CreateInlineBuffer {
        buffer,
        width: w,
        height: h,
        format,
    });
    for y in 0..h {
        let row = (0..w).flat_map(|x| (0xff00_0000 | y << 12 | x).to_le_bytes());
        peer.send(&Request::WritePixels {
            buffer,
            rect: Rect::new(0, y as i32, w, 1),
            data: row.collect(),
        });
    }
    peer.send(&Request::Attach { surface: s, buffer });
    let configure = peer.last_configure(s).map_or(0, |c| c.serial);
    peer.send(&Request::Commit {
        surface: s,
        configure,
    });
    peer.pump(comp);
}

fn popup(
    peer: &mut Peer,
    comp: &mut Compositor,
    (parent, x, y): (u32, i32, i32),
    size: (u32, u32),
) -> SurfaceId {
    let surface = SurfaceId(9);
    let parent = SurfaceId(parent);
    let role = Role::Popup { parent, x, y };
    peer.send(&Request::CreateSurface { surface, role });
    peer.pump(comp);
    picture(peer, comp, surface, size);
    surface
}

/// The point of the picture that the screen shows at a pixel.
fn shown(comp: &mut Compositor, x: u32, y: u32) -> (u32, u32) {
    comp.render_now();
    let frame = comp.frame(OutputId(0)).unwrap();
    let pixel = frame.data()[(y * frame.width() + x) as usize] & 0xff_ffff;
    (pixel & 0xfff, pixel >> 12)
}

/// Where in `s` the pointer is, and where a finger, at a logical point of the screen.
fn hit(
    peer: &mut Peer,
    comp: &mut Compositor,
    s: SurfaceId,
    (x, y): (f64, f64),
) -> [(i32, i32); 2] {
    peer.pump(comp);
    peer.take();
    move_to(comp, x, y);
    let screen = comp.state.layout.primary().unwrap().logical_rect();
    let part = |v: f64, of: i32| ((v + 0.25) * 65536.0 / f64::from(of)) as u16;
    let (tx, ty) = (part(x, screen.w), part(y, screen.h));
    comp.inject(&[ev(InputEventKind::TouchDown {
        slot: 0,
        x: tx,
        y: ty,
    })]);
    comp.inject(&[ev(InputEventKind::TouchUp { slot: 0 })]);
    peer.pump(comp);
    let whole = |x: i32, y: i32| (x >> 8, y >> 8);
    let events = peer.take();
    let pointer = events.iter().find_map(|e| match *e {
        Event::PointerEnter { surface, x, y } | Event::PointerMotion { surface, x, y } => {
            (surface == s).then(|| whole(x, y))
        }
        _ => None,
    });
    let finger = events.iter().find_map(|e| match *e {
        Event::TouchDown { surface, x, y, .. } => (surface == s).then(|| whole(x, y)),
        _ => None,
    });
    [pointer.expect("pointer"), finger.expect("finger")]
}

/// The calendar with six long messages: higher than the screen.
#[test]
fn a_sheet_higher_than_the_screen_is_cut_off_and_clicks_hit_what_they_show() {
    let (mut comp, mut shell) = desk(Lang::En, (800, 600), 1000);
    let edge = Edge::Bottom;
    shell.window_role(&mut comp, 1, Role::Panel { edge, size: 56 }, 0x101010);
    let sheet = popup(&mut shell, &mut comp, (1, 480, -908), (300, 900));
    for y in [0, 1, 299, 300, 598, 599] {
        assert_eq!(shown(&mut comp, 480, y), (0, y), "line for line");
        assert_eq!(shown(&mut comp, 779, y), (299, y));
    }
    let at = hit(&mut shell, &mut comp, sheet, (500.0, 400.0));
    assert_eq!(at, [(20, 400); 2]);
    assert_ne!(shown(&mut comp, 780, 300).0, 300, "nothing beside it");
}

/// Wider than the screen: seen is where one begins to read.
#[test]
fn a_sheet_wider_than_the_screen_shows_its_beginning() {
    for (lang, cut) in [(Lang::En, 0), (Lang::Ar, 100)] {
        let (mut comp, mut shell) = desk(lang, (400, 300), 1000);
        let edge = Edge::Top;
        shell.window_role(&mut comp, 1, Role::Panel { edge, size: 24 }, 0x101010);
        let sheet = popup(&mut shell, &mut comp, (1, 0, 24), (500, 200));
        for x in [0, 1, 200, 399] {
            assert_eq!(shown(&mut comp, x, 24), (x + cut, 0), "{lang:?}");
        }
        let at = hit(&mut shell, &mut comp, sheet, (150.0, 100.0));
        assert_eq!(at, [(150 + cut as i32, 76); 2], "{lang:?}");
    }
}

/// The menu of an app stays in the app's window: what does not fit there is cut off, not squeezed, and does not lie on
/// other windows.
#[test]
fn a_menu_larger_than_its_window_is_cut_off_at_the_window() {
    let (mut comp, _) = desk(Lang::En, (800, 600), 1000);
    let mut app = Peer::hello_as(&mut comp, 7000);
    let window = app.window(&mut comp, 1, 0x335577);
    let room = comp.state.windows[0].content();
    let size = (120, room.h as u32 + 300);
    let menu = popup(&mut app, &mut comp, (window.0, 10, 5), size);
    let (x, y) = (room.x as u32 + 10, room.y as u32);
    for row in [0, 7, room.h as u32 / 2, room.h as u32 - 1] {
        assert_eq!(shown(&mut comp, x, y + row), (0, row));
    }
    assert!(room.max_y() < 600, "there is something below the window");
    assert_ne!(shown(&mut comp, x, room.max_y() as u32).1, room.h as u32);
    let point = (f64::from(room.x + 30), f64::from(room.y + 50));
    assert_eq!(hit(&mut app, &mut comp, menu, point), [(20, 50); 2]);
}

/// The phone's shell at a scale that is no whole number: the page below the status bar comes out a line higher or lower
/// than the shell's own rounding made it. Every line is there once.
#[test]
fn a_page_of_the_phone_has_every_line_once() {
    let mut odd = 0;
    for scale in [1750, 2000, 2250, 2750, 3000] {
        let (mut comp, mut shell) = desk(Lang::En, (1080, 2400), scale);
        for (id, edge, size) in [(1, Edge::Top, 24), (2, Edge::Bottom, 48)] {
            shell.window_role(&mut comp, id, Role::Panel { edge, size }, 0x101010);
        }
        shell.send(&Request::SetPhoneMode { on: true });
        let screen = comp.state.layout.primary().unwrap().logical_rect();
        let points = |v: i32| (f64::from(v) * f64::from(scale) / 1000.0).round() as u32;
        // (the shell counts in parts of points: `sheet.rs` of the phone's shell)
        let height = 2400.0 - f64::from(72 * scale) / 1000.0;
        let page = popup(
            &mut shell,
            &mut comp,
            (1, 0, 24),
            (1080, height.round() as u32),
        );
        let top = points(24);
        comp.render_now();
        let bottom = points(24 + (height * 1000.0 / f64::from(scale)).round() as i32);
        odd += u32::from(bottom - top != height.round() as u32);
        for y in top..bottom.min(2400) {
            let line = (y - top).min(height.round() as u32 - 1);
            assert_eq!(
                shown_fast(&mut comp, 540, y),
                (540, line),
                "scale {scale}, line {y}"
            );
        }
        let at = (f64::from(screen.w / 2), 300.0);
        let expected = (screen.w / 2, 300 - 24);
        assert_eq!(hit(&mut shell, &mut comp, page, at), [expected; 2]);
    }
    assert!(odd > 0, "one of them does not come out even");
}

/// [`shown`] of the frame that is there.
fn shown_fast(comp: &mut Compositor, x: u32, y: u32) -> (u32, u32) {
    let frame = comp.frame(OutputId(0)).unwrap();
    let pixel = frame.data()[(y * frame.width() + x) as usize] & 0xff_ffff;
    (pixel & 0xfff, pixel >> 12)
}

/// A window on a display with 125 %: wherever it stands, its lines and columns are its app's, each once, and it keeps
/// its round corners.
#[test]
fn a_window_between_whole_pixels_keeps_every_line_and_its_corners() {
    let (mut comp, _) = desk(Lang::En, (1600, 1000), 1250);
    let mut app = Peer::hello_as(&mut comp, 7000);
    let window = app.window(&mut comp, 1, 0x335577);
    let mut odd = 0;
    for (h, y) in [(300, 40), (301, 41), (302, 42), (303, 43), (301, 44)] {
        let pixels = |v: i32| (f64::from(v) * 1.25).round() as u32;
        let (wide, high) = (pixels(401), pixels(h));
        picture(&mut app, &mut comp, window, (wide, high));
        let size = comp.state.windows[0].frame;
        comp.state.windows[0].frame = ultar_compositor::geom::Rect::new(101, y, size.w, size.h);
        comp.state.damage_all();
        comp.render_now();
        let place = comp.state.windows[0].content();
        let (left, top) = (pixels(place.x), pixels(place.y));
        let ends = pixels(place.max_y());
        odd += u32::from(ends - top != high);
        for line in 0..high.min(ends - top) {
            assert_eq!(shown_fast(&mut comp, left + 200, top + line), (200, line));
        }
        for column in 20..wide {
            assert_eq!(shown_fast(&mut comp, left + column, top + 9), (column, 9));
        }
        let corner = shown_fast(&mut comp, left, top + high - 1);
        assert_ne!(corner, (0, high - 1), "round");
    }
    assert!(odd > 0, "one of them does not come out even");
}

/// The magnifier draws the screen larger around the pointer. A finger touches what it sees, the picture stands still
/// while it is down, and after it the magnifier goes on where it touched: on a phone nothing else moves it.
#[test]
fn a_finger_touches_what_the_magnifier_shows_under_it() {
    let (mut comp, mut shell) = desk(Lang::En, (800, 600), 1000);
    let edge = Edge::Top;
    shell.window_role(&mut comp, 1, Role::Panel { edge, size: 24 }, 0x101010);
    let page = popup(&mut shell, &mut comp, (1, 0, 0), (800, 600));
    shell.send(&Request::ConfigureVisual {
        zoom: true,
        zoom_percent: 250,
        filter: ColourFilter::None,
    });
    shell.pump(&mut comp);
    let finger = |comp: &mut Compositor, kind: InputEventKind| comp.inject(&[ev(kind)]);
    let part = |v: u32, of: f64| ((f64::from(v) + 0.25) * 65536.0 / of) as u16;
    let corner = [(799, 599); 16];
    for (x, y) in [(790, 590), (400, 300), (790, 590), (20, 30)]
        .into_iter()
        .chain(corner)
    {
        let there = shown(&mut comp, x, y);
        shell.take();
        let (tx, ty) = (part(x, 800.0), part(y, 600.0));
        let down = InputEventKind::TouchDown {
            slot: 0,
            x: tx,
            y: ty,
        };
        finger(&mut comp, down);
        shell.pump(&mut comp);
        let touched = shell.take().into_iter().find_map(|e| match e {
            Event::TouchDown { surface, x, y, .. } => {
                (surface == page).then_some((x as u32 >> 8, y as u32 >> 8))
            }
            _ => None,
        });
        let (dx, dy) = touched
            .map(|t| (t.0.abs_diff(there.0), t.1.abs_diff(there.1)))
            .unwrap();
        assert!(
            dx <= 1 && dy <= 1,
            "{there:?} is shown, {touched:?} touched"
        );
        assert_eq!(shown(&mut comp, x, y), there, "it stands still");
        finger(&mut comp, InputEventKind::TouchUp { slot: 0 });
    }
    let (x, y) = shown(&mut comp, 799, 599);
    assert!(x > 796 && y > 596, "the far corner is in reach: {x} {y}");
}
