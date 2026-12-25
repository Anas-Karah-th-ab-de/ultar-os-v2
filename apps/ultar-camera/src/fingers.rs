//! Fingers on the camera's picture. One finger is the pointer: it drags a corner of the sheet and
//! taps the last picture. Two fingers that move apart or together change the zoom; what the
//! first of them had taken hold of is let go.

use ultar_ui::event::{Event, PointerButton};
use ultar_ui::Point;

/// How far the fingers must move apart or together for one step of the zoom.
const STEP: f32 = 1.35;
/// Fingers closer than this (points) have no distance to compare with.
const NEAR: f32 = 24.0;

/// What the fingers did.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Did {
    /// What a pointer does.
    Pointer(Event),
    /// Apart (`true`: closer) or together.
    Zoom(bool),
}

/// The fingers that are down, first first.
#[derive(Default)]
pub struct Fingers {
    down: Vec<(u64, Point)>,
    /// Their distance at the last step of the zoom; `Some` until all are lifted.
    apart: Option<f32>,
}

fn distance(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

impl Fingers {
    /// What one touch event means, if anything.
    pub fn touch(&mut self, event: Event) -> Option<Did> {
        let button = PointerButton::Primary;
        match event {
            Event::TouchDown { id, pos } => {
                self.down.push((id, pos));
                match self.down.as_slice() {
                    [_] => Some(Did::Pointer(Event::PointerDown { pos, button })),
                    [(_, a), (_, b)] => {
                        self.apart = Some(distance(*a, *b));
                        // off the window: whatever was held is let go, nothing is tapped
                        let pos = Point::new(-1.0, -1.0);
                        Some(Did::Pointer(Event::PointerUp { pos, button }))
                    }
                    _ => None,
                }
            }
            Event::TouchMove { id, pos } => {
                let finger = self.down.iter_mut().find(|(f, _)| *f == id)?;
                finger.1 = pos;
                match self.apart {
                    Some(from) => self.pinched(from),
                    None => Some(Did::Pointer(Event::PointerMove { pos })),
                }
            }
            Event::TouchUp { id, pos } => {
                let up = Event::PointerUp { pos, button };
                self.lift(id).then_some(Did::Pointer(up))
            }
            Event::TouchCancel { id } => {
                let pos = Point::new(-1.0, -1.0);
                let up = Event::PointerUp { pos, button };
                self.lift(id).then_some(Did::Pointer(up))
            }
            _ => None,
        }
    }

    /// Takes a finger away; `true` when it was the pointer.
    fn lift(&mut self, id: u64) -> bool {
        let (pointer, before) = (self.apart.is_none(), self.down.len());
        self.down.retain(|(f, _)| *f != id);
        if self.down.is_empty() {
            self.apart = None;
        }
        pointer && self.down.len() < before
    }

    /// Two fingers moved: a step of the zoom when they are far enough from where they were.
    fn pinched(&mut self, from: f32) -> Option<Did> {
        let [(_, a), (_, b), ..] = self.down.as_slice() else {
            return None;
        };
        let (from, to) = (from.max(NEAR), distance(*a, *b).max(NEAR));
        let closer = to >= from * STEP;
        if closer || to * STEP <= from {
            self.apart = Some(to);
            return Some(Did::Zoom(closer));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> Point {
        Point::new(x, 50.0)
    }

    #[test]
    fn one_finger_is_the_pointer() {
        let mut f = Fingers::default();
        let button = PointerButton::Primary;
        let down = f.touch(Event::TouchDown {
            id: 7,
            pos: at(10.0),
        });
        let pos = at(10.0);
        assert_eq!(down, Some(Did::Pointer(Event::PointerDown { pos, button })));
        let pos = at(20.0);
        let moved = f.touch(Event::TouchMove { id: 7, pos });
        assert_eq!(moved, Some(Did::Pointer(Event::PointerMove { pos })));
        let up = f.touch(Event::TouchUp { id: 7, pos });
        assert_eq!(up, Some(Did::Pointer(Event::PointerUp { pos, button })));
        assert_eq!(f.touch(Event::TouchMove { id: 7, pos }), None, "lifted");
    }

    #[test]
    fn two_fingers_zoom_and_let_go_of_what_the_first_held() {
        let mut f = Fingers::default();
        f.touch(Event::TouchDown {
            id: 1,
            pos: at(100.0),
        });
        let second = f.touch(Event::TouchDown {
            id: 2,
            pos: at(200.0),
        });
        let Some(Did::Pointer(Event::PointerUp { pos, .. })) = second else {
            panic!("{second:?}");
        };
        assert!(pos.x < 0.0, "nothing is tapped");
        let mut to = |id, x| f.touch(Event::TouchMove { id, pos: at(x) });
        assert_eq!(to(2, 220.0), None, "not far enough");
        assert_eq!(to(2, 240.0), Some(Did::Zoom(true)));
        assert_eq!(to(2, 250.0), None, "from the new distance on");
        assert_eq!(to(1, 60.0), Some(Did::Zoom(true)));
        assert_eq!(to(2, 180.0), Some(Did::Zoom(false)));
        // one finger lifted: the other does not become a pointer in the middle of it
        assert_eq!(
            f.touch(Event::TouchUp {
                id: 1,
                pos: at(60.0)
            }),
            None
        );
        let pos = at(300.0);
        assert_eq!(f.touch(Event::TouchMove { id: 2, pos }), None);
        assert_eq!(f.touch(Event::TouchCancel { id: 2 }), None);
        // all lifted: the next one is the pointer again
        let down = f.touch(Event::TouchDown { id: 3, pos });
        assert!(matches!(
            down,
            Some(Did::Pointer(Event::PointerDown { .. }))
        ));
    }
}
