//! Dragging data from one window to another (OFFEN-PLAN 3.21, `proto::drag`): the window under
//! the pointer hears the types and the place and says whether it takes a drop; only the one the
//! person lets go over gets the data, once; Escape, the lock and a source that goes end it.

mod common;

use common::*;
use ultar_compositor::geom::Rect;
use ultar_compositor::Compositor;
use ultar_hal::{InputEventKind, PointerButton};
use ultar_surface::proto::{
    CursorShape, DragEvent, ErrorCode, Event, Request, SurfaceId, TransferId,
};

const URIS: &str = "text/uri-list";
const TEXT: &str = "text/plain;charset=utf-8";
const S: SurfaceId = SurfaceId(1);

fn primary(comp: &mut Compositor, pressed: bool) {
    let button = PointerButton::Primary;
    comp.inject(&[ev(InputEventKind::PointerButton { button, pressed })]);
}

/// Two windows of two clients; the places are in A beside B, and in B.
struct Two {
    comp: Compositor,
    a: Peer,
    b: Peer,
    in_a: (f64, f64),
    in_b: (f64, f64),
}

fn two() -> Two {
    two_with(Peer::hello_as)
}

/// As [`two`]; B greets with `hello_b`.
fn two_with(hello_b: fn(&mut Compositor, u32) -> Peer) -> Two {
    let mut comp = compositor(test_config(), &[(1280, 800)]);
    // two apps: each has a user id of its own
    let mut a = Peer::hello_as(&mut comp, 20_001);
    let mut b = hello_b(&mut comp, 20_002);
    a.window(&mut comp, S.0, 0xff0000);
    person_asks(&mut comp);
    b.window(&mut comp, S.0, 0x0000ff);
    // side by side: a press in one raises it over nothing of the other
    for (window, x) in comp.state.windows.iter_mut().zip([20, 660]) {
        window.frame = Rect::new(x, 60, 400, 300);
    }
    let (wa, wb) = (
        comp.state.windows[0].content(),
        comp.state.windows[1].content(),
    );
    let mut t = Two {
        comp,
        a,
        b,
        in_a: (f64::from(wa.x + 5), f64::from(wa.y + 7)),
        in_b: (
            f64::from(wb.x + wb.w / 2) + 0.5,
            f64::from(wb.y + wb.h / 2) + 0.25,
        ),
    };
    t.hear();
    t
}

impl Two {
    /// What both heard since the last call.
    fn hear(&mut self) -> (Vec<Event>, Vec<Event>) {
        self.a.pump(&mut self.comp);
        self.b.pump(&mut self.comp);
        self.a.read();
        (self.a.take(), self.b.take())
    }

    /// The drags among them.
    fn drags(&mut self) -> (Vec<DragEvent>, Vec<DragEvent>) {
        let only = |events: Vec<Event>| {
            let drags = events.into_iter().filter_map(|e| match e {
                Event::Drag(d) => Some(d),
                _ => None,
            });
            drags.collect()
        };
        let (a, b) = self.hear();
        (only(a), only(b))
    }

    /// The person presses in A; the serial A hears.
    fn press(&mut self) -> u32 {
        move_to(&mut self.comp, self.in_a.0, self.in_a.1);
        primary(&mut self.comp, true);
        let (a, _) = self.hear();
        let serial = a.iter().find_map(|e| match e {
            Event::PointerButton {
                serial,
                pressed: true,
                ..
            } => Some(*serial),
            _ => None,
        });
        serial.expect("A hears the press")
    }

    /// A drags from a press it still holds.
    fn start(&mut self) {
        let serial = self.press();
        let mimes = vec![URIS.to_owned(), TEXT.to_owned()];
        self.a.send(&Request::StartDrag { serial, mimes });
        // it has arrived before the pointer goes on
        self.a.pump(&mut self.comp);
    }

    fn over_b(&mut self) {
        move_to(&mut self.comp, self.in_b.0, self.in_b.1);
    }

    fn content_b(&self) -> Rect {
        let b = self.comp.state.hit_test(self.in_b.0, self.in_b.1);
        b.expect("B lies there").2
    }

    fn accept(&mut self, accept: bool) {
        self.b.send(&Request::AcceptDrag { surface: S, accept });
        self.b.pump(&mut self.comp);
    }

    fn cursor(&mut self) -> CursorShape {
        self.comp.state.sync_cursor_shape();
        self.comp.state.session.cursor.shown()
    }
}

#[test]
fn the_window_under_the_pointer_hears_types_and_place_and_answers() {
    let mut t = two();
    t.start();
    let (a, b) = t.drags();
    // the source's own window is one of the windows the drag may go to
    let mimes = vec![URIS.to_owned(), TEXT.to_owned()];
    let own = DragEvent::Enter {
        surface: S,
        x: 5 * 256,
        y: 7 * 256,
        mimes: mimes.clone(),
        own_app: true,
    };
    assert_eq!((a, b), (vec![own], Vec::new()));
    t.over_b();
    let (a, b) = t.hear();
    assert!(a.contains(&Event::Drag(DragEvent::Leave { surface: S })));
    let c = t.content_b();
    let enter = DragEvent::Enter {
        surface: S,
        x: (c.w / 2) * 256 + 128,
        y: (c.h / 2) * 256 + 64,
        mimes,
        own_app: false,
    };
    assert!(b.contains(&Event::Drag(enter)), "{b:?}");
    let quiet = |e: &Event| matches!(e, Event::Data { .. } | Event::PointerMotion { .. });
    assert!(!b.iter().any(quiet), "no data, no pointer: {b:?}");
    assert_eq!(t.cursor(), CursorShape::Default, "B said nothing yet");
    // it takes it: the source hears that somebody does, and the pointer shows it
    t.accept(true);
    t.accept(true);
    assert_eq!(t.drags().0, vec![DragEvent::Taken { taken: true }]);
    assert_eq!(t.cursor(), CursorShape::Move);
    let (x, y) = t.in_b;
    move_to(&mut t.comp, x + 1.0, y);
    let (_, b) = t.drags();
    assert!(
        matches!(b[..], [DragEvent::Motion { x, .. }] if x == (c.w / 2 + 1) * 256 + 128),
        "{b:?}"
    );
    // not here, says it over another part of itself
    t.accept(false);
    assert_eq!(t.drags().0, vec![DragEvent::Taken { taken: false }]);
    assert_eq!(t.cursor(), CursorShape::NotAllowed);
}

#[test]
fn the_drop_goes_to_the_window_let_go_over_and_is_read_once() {
    let mut t = two();
    t.start();
    t.over_b();
    t.accept(true);
    t.hear();
    primary(&mut t.comp, false);
    let (a, b) = t.hear();
    assert!(a.contains(&Event::Drag(DragEvent::Ended { dropped: true })));
    assert!(
        b.iter()
            .any(|e| matches!(e, Event::DropOffer { surface: S, mimes, .. } if mimes[0] == URIS)),
        "{b:?}"
    );
    t.b.send(&Request::ReadDrop {
        mime: URIS.to_owned(),
    });
    t.b.pump(&mut t.comp);
    let (a, _) = t.hear();
    // the source can tell the drop from a paste of its clipboard: the number comes first
    let read = a.iter().find_map(|e| match e {
        Event::Drag(DragEvent::Read { transfer }) => Some(*transfer),
        _ => None,
    });
    let transfer: TransferId = read.expect("the source hears who asks");
    let mime = URIS.to_owned();
    let asked = Event::SendRequest { transfer, mime };
    let place = |e: &Event| a.iter().position(|x| x == e);
    let named = place(&Event::Drag(DragEvent::Read { transfer }));
    assert!(named < place(&asked) && place(&asked).is_some(), "{a:?}");
    let data = b"files://documents/a.txt\r\n".to_vec();
    t.a.send(&Request::SendData {
        transfer,
        data: data.clone(),
        last: true,
    });
    let (_, b) = t.hear();
    let last = true;
    assert!(b.contains(&Event::Data {
        transfer,
        data,
        last
    }));
    // once: a second read gets nothing, and the source hears nothing of it
    t.b.send(&Request::ReadDrop {
        mime: TEXT.to_owned(),
    });
    let (a, b) = t.hear();
    let nothing = |e: &Event| matches!(e, Event::TransferCancelled { .. });
    assert!(b.iter().any(nothing), "{b:?}");
    assert_eq!(a, Vec::new());
    assert!(t.b.error().is_none());
}

#[test]
fn a_drop_whose_time_or_source_is_over_gives_nothing_and_ends_nobody() {
    for late in [true, false] {
        let mut t = two();
        t.start();
        t.over_b();
        primary(&mut t.comp, false);
        t.hear();
        if late {
            t.comp.state.now += 60_000;
            t.comp.state.tick_transfers();
        } else {
            let of_a = t.comp.state.hit_test(t.in_a.0, t.in_a.1);
            let source = of_a.expect("A lies there").0.client;
            t.comp.state.remove_client(source);
        }
        t.b.send(&Request::ReadDrop {
            mime: URIS.to_owned(),
        });
        let (_, b) = t.hear();
        let nothing = |e: &Event| matches!(e, Event::TransferCancelled { .. });
        assert!(b.iter().any(nothing), "late {late}: {b:?}");
        assert!(t.b.error().is_none());
    }
}

#[test]
fn a_second_process_of_the_same_app_hears_that_the_data_is_its_own() {
    let mut t = two();
    let mut second = Peer::hello_as(&mut t.comp, 20_001);
    person_asks(&mut t.comp);
    second.window(&mut t.comp, 9, 0x00ff00);
    if let Some(window) = t.comp.state.windows.last_mut() {
        window.frame = Rect::new(20, 420, 400, 300);
    }
    t.start();
    move_to(&mut t.comp, 200.0, 600.0);
    second.pump(&mut t.comp);
    let own = second.take().into_iter().find_map(|e| match e {
        Event::Drag(DragEvent::Enter { own_app, .. }) => Some(own_app),
        _ => None,
    });
    assert_eq!(own, Some(true), "one app, two processes");
}

#[test]
fn a_window_that_does_not_know_of_drags_is_still_offered_the_drop() {
    let mut t = two();
    t.start();
    t.over_b();
    primary(&mut t.comp, false);
    let (_, b) = t.hear();
    assert!(b.iter().any(|e| matches!(e, Event::DropOffer { .. })));
}

/// An app from before the drags: its library ends at an event it does not know.
#[test]
fn an_app_from_before_the_drags_hears_only_the_drop() {
    let mut t = two_with(Peer::hello_older);
    t.start();
    t.over_b();
    let (_, mut b) = t.hear();
    primary(&mut t.comp, false);
    b.extend(t.hear().1);
    assert!(b.iter().any(|e| matches!(e, Event::DropOffer { .. })));
    assert!(!b.iter().any(|e| matches!(e, Event::Drag(_))), "{b:?}");
}

#[test]
fn a_refused_drop_and_escape_and_the_lock_give_nobody_anything() {
    let mut t = two();
    let ended = DragEvent::Ended { dropped: false };
    let left = DragEvent::Leave { surface: S };
    t.start();
    t.over_b();
    t.accept(false);
    t.hear();
    primary(&mut t.comp, false);
    let (a, b) = t.hear();
    assert!(a.contains(&Event::Drag(ended.clone())));
    assert!(b.contains(&Event::Drag(left.clone())));
    assert!(!b.iter().any(|e| matches!(e, Event::DropOffer { .. })));
    // Escape while the button is still held: over, and letting go drops nothing
    t.start();
    t.over_b();
    t.accept(true);
    t.hear();
    key(&mut t.comp, 1, true);
    let (a, b) = t.hear();
    assert!(a.contains(&Event::Drag(ended.clone())));
    assert!(b.contains(&Event::Drag(left.clone())));
    let escape = |e: &Event| matches!(e, Event::Key { code: 1, .. });
    assert!(!a.iter().chain(&b).any(escape), "the key was the drag's");
    key(&mut t.comp, 1, false);
    primary(&mut t.comp, false);
    let (a, b) = t.hear();
    let heard = a.iter().chain(&b);
    let drop = |e: &&Event| matches!(e, Event::DropOffer { .. } | Event::Drag(_));
    assert_eq!(heard.filter(drop).count(), 0);
    // and a click afterwards is a click again
    t.press();
    primary(&mut t.comp, false);
    assert!(t.a.error().is_none() && t.b.error().is_none());
}

#[test]
fn a_drag_whose_press_is_over_starts_nothing_and_keeps_the_client() {
    let mut t = two();
    let serial = t.press();
    primary(&mut t.comp, false);
    let mimes = vec![TEXT.to_owned()];
    t.a.send(&Request::StartDrag { serial, mimes });
    let (a, _) = t.drags();
    assert_eq!(a, vec![DragEvent::Ended { dropped: false }]);
    t.over_b();
    assert_eq!(t.drags().1, Vec::new());
    assert!(t.a.error().is_none(), "a quick hand is no offence");
    // nor from a press another window holds
    let (x, y) = t.in_b;
    move_to(&mut t.comp, x, y);
    primary(&mut t.comp, true);
    let mimes = vec![TEXT.to_owned()];
    t.a.send(&Request::StartDrag { serial, mimes });
    let (a, b) = t.drags();
    assert_eq!(a, vec![DragEvent::Ended { dropped: false }]);
    assert_eq!(b, Vec::new());
}

#[test]
fn source_and_target_may_go_at_any_time() {
    // the source goes: the window under the pointer has no drag any more
    let mut t = two();
    t.start();
    t.over_b();
    t.hear();
    let of_a = t.comp.state.hit_test(t.in_a.0, t.in_a.1);
    t.comp
        .state
        .remove_client(of_a.expect("A lies there").0.client);
    let (_, b) = t.drags();
    assert_eq!(b, vec![DragEvent::Leave { surface: S }]);
    primary(&mut t.comp, false);
    assert_eq!(t.drags().1, Vec::new());
    // the target goes: what is under it is next
    let mut t = two();
    t.start();
    t.over_b();
    t.accept(true);
    t.hear();
    t.b.send(&Request::DestroySurface { surface: S });
    let (a, _) = t.drags();
    assert_eq!(a, vec![DragEvent::Taken { taken: false }]);
    let (x, y) = t.in_b;
    move_to(&mut t.comp, x + 1.0, y);
    let (_, b) = t.drags();
    assert_eq!(b, Vec::new());
    primary(&mut t.comp, false);
    t.hear();
}

#[test]
fn counter_check_a_third_window_neither_hears_nor_answers_nor_reads() {
    let mut t = two();
    let mut c = Peer::hello_as(&mut t.comp, 20_003);
    let other = SurfaceId(3);
    c.window(&mut t.comp, other.0, 0x00ff00);
    if let Some(third) = t.comp.state.windows.last_mut() {
        third.frame = Rect::new(20, 420, 400, 300);
    }
    t.start();
    t.over_b();
    t.hear();
    c.pump(&mut t.comp);
    let drags = |events: &[Event]| events.iter().any(|e| matches!(e, Event::Drag(_)));
    assert!(!drags(&c.take()));
    // its yes does not count, for its own surface or another's number
    for surface in [other, S] {
        let accept = true;
        c.send(&Request::AcceptDrag { surface, accept });
    }
    c.pump(&mut t.comp);
    assert_eq!(t.drags().0, Vec::new());
    primary(&mut t.comp, false);
    t.hear();
    c.send(&Request::ReadDrop {
        mime: URIS.to_owned(),
    });
    c.pump(&mut t.comp);
    assert_eq!(c.error(), Some(ErrorCode::Permission));
}
