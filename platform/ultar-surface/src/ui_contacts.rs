//! Where the pointer and the fingers are on a surface. The compositor says a position with a
//! motion and with a finger that comes or moves, not with a button, the wheel or a finger that
//! goes up: these act where the pointer or the finger was last. (A finger that went up once
//! counted at the place of the pointer: on a touch screen no button of an app took a tap.)

use super::translate;
use crate::proto::Event;
use ultar_ui::event::Event as UiEvent;
use ultar_ui::Point;

/// Most fingers followed at once.
const MAX_FINGERS: usize = 16;

/// The pointer and the fingers on one surface.
#[derive(Clone, Debug, Default)]
pub struct Contacts {
    pointer: Point,
    fingers: Vec<(u64, Point)>,
    /// The finger the widget tree follows: the one that came while it followed none.
    followed: Option<u64>,
}

impl Contacts {
    /// The toolkit's event for a compositor event (`None`: not one of the hand's or the
    /// keyboard's), at the place where it happens.
    pub fn translate(&mut self, event: &Event) -> Option<UiEvent> {
        let mut translated = translate(event, self.pointer)?;
        match &mut translated {
            UiEvent::PointerMove { pos } => self.pointer = *pos,
            UiEvent::TouchDown { id, pos } => {
                self.followed.get_or_insert(*id);
                self.at(*id, *pos);
            }
            UiEvent::TouchMove { id, pos } => self.at(*id, *pos),
            UiEvent::TouchUp { id, pos } => {
                self.followed = self.followed.filter(|f| f != id);
                if let Some(at) = self.fingers.iter().position(|(f, _)| f == id) {
                    *pos = self.fingers.remove(at).1;
                }
            }
            // the compositor takes every finger away and names none
            UiEvent::TouchCancel { id } => {
                *id = self.followed.take().unwrap_or(*id);
                self.fingers.clear();
            }
            _ => {}
        }
        Some(translated)
    }

    /// Where the pointer is.
    pub fn pointer(&self) -> Point {
        self.pointer
    }

    /// How many fingers are on the surface.
    pub fn fingers(&self) -> usize {
        self.fingers.len()
    }

    fn at(&mut self, id: u64, pos: Point) {
        if let Some(finger) = self.fingers.iter_mut().find(|(f, _)| *f == id) {
            finger.1 = pos;
        } else if self.fingers.len() < MAX_FINGERS {
            self.fingers.push((id, pos));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{SurfaceId, FIXED_ONE};

    const SURFACE: SurfaceId = SurfaceId(1);

    fn down(id: u32, x: i32, y: i32) -> Event {
        Event::TouchDown {
            surface: SURFACE,
            id,
            x: x * FIXED_ONE,
            y: y * FIXED_ONE,
            serial: 1,
        }
    }

    fn up(id: u32) -> Event {
        Event::TouchUp {
            surface: SURFACE,
            id,
        }
    }

    #[test]
    fn a_finger_goes_up_where_it_was_and_not_where_the_pointer_is() {
        let mut c = Contacts::default();
        let at = |x: f32, y: f32| Point::new(x, y);
        c.translate(&down(3, 10, 20)).unwrap();
        c.translate(&down(4, 200, 90)).unwrap();
        let moved = Event::TouchMove {
            surface: SURFACE,
            id: 3,
            x: 30 * FIXED_ONE,
            y: 40 * FIXED_ONE,
        };
        c.translate(&moved).unwrap();
        let first = UiEvent::TouchUp {
            id: 3,
            pos: at(30.0, 40.0),
        };
        assert_eq!(c.translate(&up(3)), Some(first));
        let second = UiEvent::TouchUp {
            id: 4,
            pos: at(200.0, 90.0),
        };
        assert_eq!(c.translate(&up(4)), Some(second));
        assert_eq!(c.fingers(), 0);
        assert_eq!(c.pointer(), at(0.0, 0.0), "the pointer stayed");
    }

    #[test]
    fn a_cancelled_touch_names_the_finger_the_tree_follows() {
        let mut c = Contacts::default();
        let cancel = Event::TouchCancel { surface: SURFACE };
        for finger in [7, 8] {
            c.translate(&down(finger, 1, 1)).unwrap();
        }
        let named = |id| Some(UiEvent::TouchCancel { id });
        assert_eq!(c.fingers(), 2);
        assert_eq!(c.translate(&cancel), named(7));
        assert_eq!(c.fingers(), 0);
        // 7 went away, 8 was never followed, 9 is
        for finger in [7, 8] {
            c.translate(&down(finger, 1, 1)).unwrap();
        }
        c.translate(&up(7)).unwrap();
        c.translate(&down(9, 3, 3)).unwrap();
        assert_eq!(c.translate(&cancel), named(9));
    }

    #[test]
    fn a_button_acts_where_the_pointer_is() {
        let mut c = Contacts::default();
        let motion = Event::PointerMotion {
            surface: SURFACE,
            x: 5 * FIXED_ONE,
            y: 6 * FIXED_ONE,
        };
        c.translate(&motion).unwrap();
        let press = Event::PointerButton {
            surface: SURFACE,
            button: 0x110,
            pressed: true,
            serial: 1,
        };
        let Some(UiEvent::PointerDown { pos, .. }) = c.translate(&press) else {
            panic!("a press");
        };
        assert_eq!(pos, Point::new(5.0, 6.0));
    }
}
