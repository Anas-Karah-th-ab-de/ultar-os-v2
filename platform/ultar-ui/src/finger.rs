//! One finger in an app that draws a picture itself and knows the pointer alone (the text of the
//! editor, the terminal's output, a web page): a tap is a click, the picture goes with a finger
//! that moves, and one that rested first marks as the held button does, or opens the menu.

use crate::event::{Event, PointerButton};
use crate::geom::Point;
use crate::tokens::{motion, size};
use std::time::{Duration, Instant};

/// How long a finger rests until it does more than tap.
pub const HOLD: Duration = Duration::from_millis(motion::LONG_PRESS as u64);

/// What a finger does that rested.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Rested {
    /// It marks from where it rested, as the held button does.
    #[default]
    Marks,
    /// It opens the menu there, as the second button does.
    OpensMenu,
}

/// What a finger did, in the pointer's words.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// What the pointer would have done.
    Pointer(Event),
    /// The picture goes with the finger.
    Rolls {
        /// Where the finger came down.
        at: Point,
        /// To the right (logical points).
        dx: f32,
        /// Downwards.
        dy: f32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    /// It has not moved yet.
    Rests,
    /// The picture goes with it.
    Rolls,
    /// It marks.
    Marks,
    /// It did what it was for, or a second finger came.
    Nothing,
}

#[derive(Clone, Copy, Debug)]
struct Down {
    id: u64,
    from: Point,
    last: Point,
    since: Instant,
    does: Does,
}

/// The finger on the picture.
#[derive(Clone, Copy, Debug)]
pub struct Finger {
    rested: Rested,
    /// How far one turn of the wheel moves the picture (logical points).
    turn: f32,
    down: Option<Down>,
}

impl Default for Finger {
    fn default() -> Finger {
        Finger::new(Rested::default())
    }
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= size::TOUCH_SLOP
}

/// The pointer comes to `pos` and `button` is pressed and let go.
fn click(pos: Point, button: PointerButton) -> Vec<Act> {
    let events = [
        Event::PointerMove { pos },
        Event::PointerDown { pos, button },
        Event::PointerUp { pos, button },
    ];
    events.map(Act::Pointer).to_vec()
}

fn let_go(pos: Point) -> Act {
    let button = PointerButton::Primary;
    Act::Pointer(Event::PointerUp { pos, button })
}

impl Finger {
    /// A finger that does `rested` once it rested.
    pub fn new(rested: Rested) -> Finger {
        Finger {
            rested,
            turn: size::SCROLL_LINE,
            down: None,
        }
    }

    /// How far one turn of the wheel moves the picture (logical points): what the picture needs
    /// to go exactly as far as the finger.
    pub fn set_turn(&mut self, points: f32) {
        self.turn = points.max(1.0);
    }

    /// The pointer's event for `act`: a wheel knows up and down alone.
    pub fn event(&self, act: Act) -> Event {
        match act {
            Act::Pointer(event) => event,
            Act::Rolls { at, dy, .. } => Event::Scroll {
                pos: at,
                lines: -dy / self.turn,
            },
        }
    }

    /// What one touch event means. An app follows a finger from where it came down on its
    /// picture; one that came down elsewhere is not told here.
    pub fn touch(&mut self, event: &Event, now: Instant) -> Vec<Act> {
        let mut acts = self.rests(now);
        match *event {
            Event::TouchDown { id, pos } => acts.extend(self.came(id, pos, now)),
            Event::TouchMove { id, pos } => acts.extend(self.moved(id, pos, now)),
            Event::TouchUp { id, pos } => acts.extend(self.lifted(id, pos)),
            Event::TouchCancel { .. } => {
                let down = self.down.take().filter(|d| d.does == Does::Marks);
                acts.extend(down.map(|d| let_go(d.last)));
            }
            _ => {}
        }
        acts
    }

    /// What a finger that still rests does by now: the menu. The toolkit counts a finger's
    /// rest itself and wakes the window for it ([`crate::ui::Ui::next_wake`]).
    pub fn rests(&mut self, now: Instant) -> Vec<Act> {
        let menu = self.rested == Rested::OpensMenu;
        let Some(down) = self.down.as_mut().filter(|_| menu) else {
            return Vec::new();
        };
        if down.does != Does::Rests || now.saturating_duration_since(down.since) < HOLD {
            return Vec::new();
        }
        down.does = Does::Nothing;
        click(down.from, PointerButton::Secondary)
    }

    fn came(&mut self, id: u64, pos: Point, now: Instant) -> Option<Act> {
        if let Some(down) = self.down.as_mut() {
            // a second finger: what the first one did ends here
            let did = std::mem::replace(&mut down.does, Does::Nothing);
            return (did == Does::Marks).then(|| let_go(down.last));
        }
        self.down = Some(Down {
            id,
            from: pos,
            last: pos,
            since: now,
            does: Does::Rests,
        });
        None
    }

    fn moved(&mut self, id: u64, pos: Point, now: Instant) -> Vec<Act> {
        let Some(down) = self.down.as_mut().filter(|d| d.id == id) else {
            return Vec::new();
        };
        let mut acts = Vec::new();
        if down.does == Does::Rests {
            if near(down.from, pos) {
                return acts;
            }
            down.does = Does::Rolls;
            if now.saturating_duration_since(down.since) >= HOLD {
                let (pos, button) = (down.from, PointerButton::Primary);
                acts.push(Act::Pointer(Event::PointerDown { pos, button }));
                down.does = Does::Marks;
            }
        }
        let last = std::mem::replace(&mut down.last, pos);
        let (dx, dy) = (pos.x - last.x, pos.y - last.y);
        match down.does {
            Does::Rolls => acts.push(Act::Rolls {
                at: down.from,
                dx,
                dy,
            }),
            Does::Marks => acts.push(Act::Pointer(Event::PointerMove { pos })),
            Does::Rests | Does::Nothing => {}
        }
        acts
    }

    fn lifted(&mut self, id: u64, pos: Point) -> Vec<Act> {
        let Some(down) = self.down.take_if(|d| d.id == id) else {
            return Vec::new();
        };
        match down.does {
            Does::Rests => click(down.from, PointerButton::Primary),
            Does::Marks => vec![let_go(pos)],
            Does::Rolls | Does::Nothing => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32) -> Point {
        Point::new(x, y)
    }

    fn down(id: u64, pos: Point) -> Event {
        Event::TouchDown { id, pos }
    }

    fn to(id: u64, pos: Point) -> Event {
        Event::TouchMove { id, pos }
    }

    fn up(id: u64, pos: Point) -> Event {
        Event::TouchUp { id, pos }
    }

    fn events(acts: Vec<Act>) -> Vec<Event> {
        let f = Finger::default();
        acts.into_iter().map(|act| f.event(act)).collect()
    }

    fn clicked(pos: Point, button: PointerButton) -> Vec<Event> {
        events(click(pos, button))
    }

    #[test]
    fn a_tap_is_a_click_where_the_finger_came_down() {
        let (mut f, now) = (Finger::default(), Instant::now());
        assert_eq!(f.touch(&down(4, p(10.0, 20.0)), now), []);
        assert_eq!(f.touch(&to(4, p(13.0, 22.0)), now), [], "it trembles");
        let tap = events(f.touch(&up(4, p(13.0, 22.0)), now));
        assert_eq!(tap, clicked(p(10.0, 20.0), PointerButton::Primary));
        assert_eq!(f.touch(&to(4, p(50.0, 90.0)), now), [], "it is gone");
    }

    #[test]
    fn the_picture_goes_with_a_finger_that_moves() {
        let (mut f, now) = (Finger::default(), Instant::now());
        let at = p(100.0, 300.0);
        f.touch(&down(0, at), now);
        // all of the way counts, also what it took to tell a move from a tap
        let (dx, dy) = (-4.0, -48.0);
        let rolls = f.touch(&to(0, p(96.0, 252.0)), now);
        assert_eq!(rolls, [Act::Rolls { at, dx, dy }]);
        // upwards: towards the end; as many turns of the wheel as the picture needs for the way
        for (turn, lines) in [(48.0, 1.0), (96.0, 0.5)] {
            f.set_turn(turn);
            assert_eq!(f.event(rolls[0]), Event::Scroll { pos: at, lines });
        }
        let back = f.touch(&to(0, p(96.0, 264.0)), now);
        let (dx, dy) = (0.0, 12.0);
        assert_eq!(back, [Act::Rolls { at, dx, dy }]);
        assert_eq!(f.touch(&up(0, p(96.0, 264.0)), now), [], "no click");
    }

    #[test]
    fn a_finger_that_rested_marks_as_the_held_button_does() {
        let (mut f, now) = (Finger::new(Rested::Marks), Instant::now());
        let (from, end, button) = (p(5.0, 5.0), p(90.0, 7.0), PointerButton::Primary);
        f.touch(&down(1, from), now);
        assert_eq!(f.rests(now + HOLD), [], "nothing before it moves");
        let marks = events(f.touch(&to(1, end), now + HOLD));
        let press = Event::PointerDown { pos: from, button };
        assert_eq!(marks, [press, Event::PointerMove { pos: end }]);
        let done = events(f.touch(&up(1, end), now + HOLD));
        assert_eq!(done, [Event::PointerUp { pos: end, button }]);
    }

    #[test]
    fn a_finger_that_rests_opens_the_menu_once() {
        let (mut f, now) = (Finger::new(Rested::OpensMenu), Instant::now());
        let at = p(5.0, 5.0);
        f.touch(&down(1, at), now);
        assert_eq!(f.rests(now + HOLD / 2), []);
        let menu = clicked(at, PointerButton::Secondary);
        assert_eq!(events(f.rests(now + HOLD)), menu);
        assert_eq!(f.rests(now + 2 * HOLD), [], "once");
        assert_eq!(f.touch(&to(1, p(90.0, 90.0)), now + 2 * HOLD), []);
        assert_eq!(f.touch(&up(1, at), now + 2 * HOLD), [], "and no click");
        // nobody looked in between: the menu comes with the finger's next word
        f.touch(&down(2, at), now);
        assert_eq!(events(f.touch(&up(2, at), now + HOLD)), menu);
    }

    #[test]
    fn a_second_finger_and_a_cancel_end_what_the_first_one_did() {
        let (mut f, now) = (Finger::default(), Instant::now());
        let (from, end, button) = (p(5.0, 5.0), p(90.0, 7.0), PointerButton::Primary);
        f.touch(&down(1, from), now);
        f.touch(&to(1, end), now + HOLD);
        let second = events(f.touch(&down(2, from), now + HOLD));
        assert_eq!(second, [Event::PointerUp { pos: end, button }]);
        for event in [to(1, from), to(2, end), up(2, end), up(1, from)] {
            assert_eq!(f.touch(&event, now + HOLD), [], "{event:?}");
        }
        f.touch(&down(3, from), now);
        f.touch(&to(3, end), now + HOLD);
        let ended = events(f.touch(&Event::TouchCancel { id: 0 }, now + HOLD));
        assert_eq!(ended, [Event::PointerUp { pos: end, button }]);
        // a finger that only rested when it was taken away taps nothing
        f.touch(&down(4, from), now);
        assert_eq!(f.touch(&Event::TouchCancel { id: 4 }, now), []);
        assert_eq!(f.touch(&up(4, from), now), []);
    }
}
