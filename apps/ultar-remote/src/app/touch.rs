//! Fingers on the picture (a tablet has no mouse): a tap is a click, a finger that moves
//! drags, a long press is the right button, two fingers turn the wheel. A finger on the
//! toolbar belongs to the widget tree. After the first touch of the picture the toolbar also
//! has the button for the on-screen keyboard.

use super::{Phase, RemoteApp};
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh_view::{Button as Pad, RemoteInput};
use ultar_ui::event::Event;
use ultar_ui::tokens::size::SCROLL_LINE;
use ultar_ui::ui::UiError;
use ultar_ui::Point;

/// A finger that went farther than this (points) drags.
const SLOP: f32 = 8.0;
/// A finger that rests this long is the right button.
pub const LONG_PRESS: Duration = Duration::from_millis(500);

/// What the first finger does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    /// It rests: a tap when it goes up soon.
    Rests,
    /// It holds the main button.
    Drags,
    /// A second finger came: they turn the wheel.
    Wheels,
    /// It was the right button; what follows until it goes up means nothing.
    Done,
}

/// The first finger on the picture.
#[derive(Clone, Copy, Debug)]
pub(super) struct Finger {
    id: u64,
    from: Point,
    at: Point,
    since: Instant,
    does: Does,
    /// Points the fingers moved that made no whole notch yet.
    rest: f32,
}

impl RemoteApp {
    /// The on-screen keyboard types for the other device now.
    pub fn typing(&self) -> bool {
        self.phase == Phase::Running && self.mouse.keyboard
    }

    /// The keyboard button of the toolbar.
    pub(super) fn toggle_keyboard(&mut self) -> Result<(), UiError> {
        self.mouse.keyboard = !self.mouse.keyboard;
        self.rebuild()
    }

    /// A touch of the window: over the picture it goes to the other device.
    pub fn touch(&mut self, event: Event, now: Instant) -> Result<(), UiError> {
        if self.phase != Phase::Running {
            return Ok(());
        }
        match event {
            Event::TouchDown { id, pos } => self.finger_down(id, pos, now),
            Event::TouchMove { id, pos } => self.finger_moves(id, pos),
            Event::TouchUp { id, .. } => self.finger_up(id),
            Event::TouchCancel { .. } => {
                if let Some(id) = self.mouse.finger.map(|f| f.id) {
                    self.mouse.finger = self.mouse.finger.filter(|f| f.does == Does::Drags);
                    self.finger_up(id);
                }
            }
            _ => {}
        }
        // (not for a finger on the toolbar: its press must not be lost)
        if self.mouse.finger.is_some() && !self.mouse.touched {
            self.mouse.touched = true;
            return self.rebuild();
        }
        Ok(())
    }

    /// A finger that rests long enough is the right button.
    pub(super) fn finger_rests(&mut self, now: Instant) {
        let resting = self.mouse.finger.filter(|f| f.does == Does::Rests);
        let Some(f) = resting.filter(|f| now.duration_since(f.since) >= LONG_PRESS) else {
            return;
        };
        self.mouse.finger = Some(Finger {
            does: Does::Done,
            ..f
        });
        self.press_at(f.from, Pad::Right, true); // physical
        self.press_at(f.from, Pad::Right, false); // physical
    }

    fn finger_down(&mut self, id: u64, pos: Point, now: Instant) {
        if let Some(f) = self.mouse.finger.as_mut() {
            if f.does == Does::Rests {
                f.does = Does::Wheels;
            }
            return;
        }
        // one that closed a menu of the toolbar does only that
        if self.takes_keys() && self.remote_at(pos, false).is_some() {
            self.mouse.finger = Some(Finger {
                id,
                from: pos,
                at: pos,
                since: now,
                does: Does::Rests,
                rest: 0.0,
            });
        }
    }

    fn finger_moves(&mut self, id: u64, pos: Point) {
        let Some(mut f) = self.mouse.finger.filter(|f| f.id == id) else {
            return;
        };
        let far = (pos.x - f.from.x).hypot(pos.y - f.from.y) > SLOP;
        if f.does == Does::Rests && far {
            f.does = Does::Drags;
            self.press_at(f.from, Pad::Left, true); // physical
        }
        if f.does == Does::Drags {
            self.mouse.pending = self.remote_at(pos, true);
        } else if f.does == Does::Wheels {
            // the page follows the fingers: up means further down
            f.rest += f.at.y - pos.y;
            let notches = (f.rest / SCROLL_LINE).trunc().clamp(-100.0, 100.0);
            f.rest -= notches * SCROLL_LINE;
            let lines = notches as i16;
            if let Some((x, y)) = self.remote_at(f.from, true).filter(|_| lines != 0) {
                self.send(RemoteInput::Wheel { x, y, lines });
            }
        }
        f.at = pos;
        self.mouse.finger = Some(f);
    }

    fn finger_up(&mut self, id: u64) {
        let Some(f) = self.mouse.finger.filter(|f| f.id == id) else {
            return;
        };
        self.mouse.finger = None;
        match f.does {
            Does::Rests => {
                self.press_at(f.from, Pad::Left, true); // physical
                self.press_at(f.from, Pad::Left, false); // physical
            }
            Does::Drags => self.press_at(f.at, Pad::Left, false), // physical
            Does::Wheels | Does::Done => {}
        }
    }

    fn press_at(&mut self, pos: Point, button: Pad, down: bool) {
        if let Some((x, y)) = self.remote_at(pos, true) {
            self.send(RemoteInput::Button { x, y, button, down });
        }
    }
}
