//! An app chooses the pointer image over the content of its own windows
//! (`Request::SetCursorShape`); over title bars and the ground, after the window is gone
//! and while the compositor moves a window, the pointer is the compositor's arrow.

mod common;

use common::*;
use ultar_compositor::backend::Headless;
use ultar_compositor::cursor::{cursor_image_of, hot_spot_px};
use ultar_compositor::{pixels, Compositor, Config, MonotonicClock};
use ultar_hal::{InputEventKind, PointerButton};
use ultar_surface::proto::{CursorShape, ErrorCode, Event, OutputId, Request, Role, SurfaceId};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::ColorRole;

const OUTPUT: OutputId = OutputId(0);

/// One 1:1 output, the pointer drawn.
fn rig() -> Compositor {
    let config = Config {
        cursor: true,
        ..test_config()
    };
    Compositor::new(
        config,
        Box::new(Headless::new(&[(1280, 800)])),
        Box::new(MonotonicClock::default()),
    )
}

/// The shape the composed frame shows at the pointer: the frame equals the scene without
/// a pointer plus exactly one shape's image with its hot spot on the pointer position.
/// The frame is the incrementally composed one, so an image left behind by an earlier
/// position or shape (wrong damage) matches nothing.
fn shown(comp: &mut Compositor) -> CursorShape {
    comp.render_now();
    let frame = comp.frame(OUTPUT).expect("frame").clone();
    comp.state.config.cursor = false;
    let bare = comp.render_reference(OUTPUT).expect("reference");
    comp.state.config.cursor = true;
    assert_ne!(frame, bare, "a pointer is drawn");
    let env = PaintEnv::new(comp.state.config.lang, comp.state.config.theme);
    let fill = ultar_compositor::decor::to_pixel(env.palette().get(ColorRole::Text));
    let outline = ultar_compositor::decor::to_pixel(env.palette().get(ColorRole::Ground));
    let (x, y) = (
        comp.state.pointer.x.floor() as i32,
        comp.state.pointer.y.floor() as i32,
    );
    let matching: Vec<CursorShape> = CursorShape::ALL
        .into_iter()
        .filter(|&shape| {
            let img = cursor_image_of(shape, 1.0, fill, outline).expect("image");
            let (hx, hy) = hot_spot_px(shape, img.width());
            let mut expected = bare.clone();
            let clip = expected.bounds();
            pixels::blend(&mut expected, x - hx, y - hy, &img, img.bounds(), &clip);
            expected == frame
        })
        .collect();
    assert_eq!(matching.len(), 1, "exactly one shape matches: {matching:?}");
    matching[0]
}

fn shown_at(comp: &mut Compositor, x: i32, y: i32) -> CursorShape {
    move_to(comp, f64::from(x), f64::from(y));
    shown(comp)
}

fn set_shape(comp: &mut Compositor, peer: &mut Peer, surface: SurfaceId, shape: CursorShape) {
    peer.send(&Request::SetCursorShape { surface, shape });
    peer.pump(comp);
    assert_eq!(peer.error(), None);
}

fn press(comp: &mut Compositor, pressed: bool) {
    comp.inject(&[ev(InputEventKind::PointerButton {
        button: PointerButton::Primary,
        pressed,
    })]);
}

#[test]
fn the_shape_shows_over_the_content_only() {
    let mut comp = rig();
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0x204060);
    let (frame, content) = (comp.state.windows[0].frame, comp.state.windows[0].content());
    let (cx, cy) = (content.x + content.w / 2, content.y + content.h / 2);
    assert_eq!(shown_at(&mut comp, cx, cy), CursorShape::Default);
    // Asked while the pointer rests on the content: it changes at once, without motion.
    set_shape(&mut comp, &mut app, s, CursorShape::Text);
    assert_eq!(shown(&mut comp), CursorShape::Text);
    // The title bar and the ground keep the arrow.
    assert!(content.y > frame.y, "the window has a title bar");
    assert_eq!(
        shown_at(&mut comp, cx, frame.y + (content.y - frame.y) / 2),
        CursorShape::Default
    );
    assert_eq!(shown_at(&mut comp, 4, 4), CursorShape::Default);
    assert_eq!(
        shown_at(&mut comp, frame.x + frame.w + 40, cy),
        CursorShape::Default
    );
    assert_eq!(shown_at(&mut comp, cx + 30, cy - 20), CursorShape::Text);
    // Every shape is drawn, each as its own image, with its hot spot on the pointer.
    for shape in CursorShape::ALL {
        set_shape(&mut comp, &mut app, s, shape);
        assert_eq!(shown(&mut comp), shape);
        assert_eq!(shown_at(&mut comp, cx, cy), shape);
        assert_eq!(shown_at(&mut comp, cx + 30, cy - 20), shape);
    }
}

#[test]
fn a_destroyed_surface_leaves_the_arrow() {
    let mut comp = rig();
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0x204060);
    let content = comp.state.windows[0].content();
    let (cx, cy) = (content.x + content.w / 2, content.y + content.h / 2);
    set_shape(&mut comp, &mut app, s, CursorShape::Hand);
    assert_eq!(shown_at(&mut comp, cx, cy), CursorShape::Hand);
    app.send(&Request::DestroySurface { surface: s });
    app.pump(&mut comp);
    assert!(comp.state.windows.is_empty());
    // Without any pointer motion.
    assert_eq!(shown(&mut comp), CursorShape::Default);
    assert_eq!(shown_at(&mut comp, cx + 5, cy), CursorShape::Default);
    // A new window on the same place starts with the arrow again.
    app.window(&mut comp, 2, 0x406020);
    let content = comp.state.windows[0].content();
    let (cx, cy) = (content.x + content.w / 2, content.y + content.h / 2);
    assert_eq!(shown_at(&mut comp, cx, cy), CursorShape::Default);
    assert_eq!(app.error(), None);
    // The destroyed surface is an unknown object, like for every other request.
    app.send(&Request::SetCursorShape {
        surface: s,
        shape: CursorShape::Text,
    });
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::UnknownObject));
    assert!(app.closed);
}

#[test]
fn a_surface_without_a_window_has_no_shape() {
    let mut comp = rig();
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0x204060);
    let popup = SurfaceId(2);
    let role = Role::Popup {
        parent: s,
        x: 10,
        y: 10,
    };
    app.send(&Request::CreateSurface {
        surface: popup,
        role,
    });
    app.pump(&mut comp);
    assert_eq!(app.error(), None);
    app.send(&Request::SetCursorShape {
        surface: popup,
        shape: CursorShape::Text,
    });
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::UnknownObject));
    // Another client's surface id names nothing of this client.
    let mut other = Peer::hello(&mut comp);
    other.send(&Request::SetCursorShape {
        surface: s,
        shape: CursorShape::Text,
    });
    other.pump(&mut comp);
    assert_eq!(other.error(), Some(ErrorCode::UnknownObject));
}

#[test]
fn every_window_keeps_its_own_shape() {
    let mut comp = rig();
    let mut a = Peer::hello(&mut comp);
    let mut b = Peer::hello(&mut comp);
    let sa = a.window(&mut comp, 1, 0x800000);
    person_asks(&mut comp);
    let sb = b.window(&mut comp, 1, 0x000080);
    set_shape(&mut comp, &mut a, sa, CursorShape::Text);
    set_shape(&mut comp, &mut b, sb, CursorShape::Crosshair);
    let (ca, cb) = (
        comp.state.windows[0].content(),
        comp.state.windows[1].content(),
    );
    // B opened in front: it is above A where they overlap; A shows at its uncovered corner.
    assert!(!cb.contains(ca.x + 5, ca.y + 7), "a free corner of A");
    assert_eq!(shown_at(&mut comp, ca.x + 5, ca.y + 7), CursorShape::Text);
    let (bx, by) = (cb.x + cb.w / 2, cb.y + cb.h / 2);
    assert!(ca.contains(bx, by), "the windows overlap");
    assert_eq!(shown_at(&mut comp, bx, by), CursorShape::Crosshair);
    assert_eq!(shown_at(&mut comp, ca.x + 5, ca.y + 7), CursorShape::Text);
    // One changing its shape does not touch the other.
    set_shape(&mut comp, &mut a, sa, CursorShape::Default);
    assert_eq!(shown(&mut comp), CursorShape::Default);
    assert_eq!(shown_at(&mut comp, bx, by), CursorShape::Crosshair);
}

#[test]
fn a_press_keeps_the_shape_and_a_move_by_the_compositor_shows_the_arrow() {
    let mut comp = rig();
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0x204060);
    set_shape(&mut comp, &mut app, s, CursorShape::Text);
    let content = comp.state.windows[0].content();
    let (cx, cy) = (content.x + content.w / 2, content.y + content.h / 2);
    assert_eq!(shown_at(&mut comp, cx, cy), CursorShape::Text);
    // Selecting text: the press belongs to the window, also when the pointer leaves it.
    press(&mut comp, true);
    assert_eq!(shown_at(&mut comp, 4, 4), CursorShape::Text);
    press(&mut comp, false);
    assert_eq!(shown(&mut comp), CursorShape::Default);
    // The app asks the compositor to move the window from a press in its content.
    assert_eq!(shown_at(&mut comp, cx, cy), CursorShape::Text);
    app.take();
    press(&mut comp, true);
    app.pump(&mut comp);
    let serial = app
        .events
        .iter()
        .find_map(|e| match e {
            Event::PointerButton {
                pressed: true,
                serial,
                ..
            } => Some(*serial),
            _ => None,
        })
        .expect("the press reached the app");
    app.send(&Request::Move { surface: s, serial });
    app.pump(&mut comp);
    assert_eq!(shown(&mut comp), CursorShape::Default);
    assert_eq!(shown_at(&mut comp, cx + 40, cy + 30), CursorShape::Default);
    press(&mut comp, false);
    assert_eq!(app.error(), None);
    assert_eq!(shown_at(&mut comp, cx + 41, cy + 30), CursorShape::Text);
}
