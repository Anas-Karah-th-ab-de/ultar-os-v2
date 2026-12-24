//! What the pointer does without a button: resting it clicks (`accessibility.dwell_click`,
//! `Request::ConfigureDwell`), in the top corner at the start side it opens the overview
//! (`windows.hot_corner`), and the window under it gets the keys (`windows.focus_mode`).

use super::input::BTN_PRIMARY;
use super::State;
use crate::geom::Rect;

/// How far the pointer may drift and still rest, in logical points: a hand that trembles.
const DRIFT: f64 = 6.0;
/// How far the pointer must leave the corner before it opens the overview again.
const LEAVE: i32 = 16;
/// The key of the overview (Super+Tab), as the shell gets it.
const OVERVIEW: u16 = 15;

/// The resting pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Resting {
    /// How long it rests until it clicks, in milliseconds (0: it never does).
    pub dwell_ms: u16,
    /// Where and since when it rests, until it clicked there.
    at: Option<(f64, f64, u64)>,
    /// The corner was used and not left since.
    corner: bool,
}

impl Resting {
    /// When it clicks (`None`: not before it moves again).
    fn due(&self) -> Option<u64> {
        let (.., since) = self.at.filter(|_| self.dwell_ms > 0)?;
        Some(since + u64::from(self.dwell_ms))
    }

    /// The pointer is at `x`, `y` now.
    fn moved(&mut self, x: f64, y: f64, now: u64, before: (f64, f64)) {
        let from = self.at.map_or(before, |(x, y, _)| (x, y));
        if (x - from.0).hypot(y - from.1) > DRIFT {
            self.at = Some((x, y, now));
        }
    }
}

/// Whether the point is in the top corner of `screen` at the start side.
fn in_corner(screen: Rect, rtl: bool, (x, y): (i32, i32), reach: i32) -> bool {
    let from_start = if rtl {
        screen.max_x() - 1 - x
    } else {
        x - screen.x
    };
    (0..=reach).contains(&from_start) && (0..=reach).contains(&(y - screen.y))
}

impl State {
    /// `ConfigureDwell`.
    pub(super) fn set_dwell(&mut self, ms: u16) {
        let resting = &mut self.session.manage.resting;
        (resting.dwell_ms, resting.at) = (ms, None);
    }

    /// The person pressed a button: the pointer does not click for them until it moves.
    pub(super) fn pressed_by_hand(&mut self) {
        self.session.manage.resting.at = None;
    }

    /// The pointer moved from `before`; `free`: no button is held and nothing is dragged.
    pub(super) fn pointer_moved(&mut self, before: (f64, f64), free: bool) {
        let (x, y, now) = (self.pointer.x, self.pointer.y, self.now);
        let resting = &mut self.session.manage.resting;
        if !free {
            resting.at = None;
            return;
        }
        resting.moved(x, y, now, before);
        self.try_corner(x as i32, y as i32);
        self.focus_under_pointer();
    }

    fn try_corner(&mut self, x: i32, y: i32) {
        let Some(screen) = self.layout.primary().map(|o| o.logical_rect()) else {
            return;
        };
        let rtl = self.rtl();
        let used = self.session.manage.resting.corner;
        if used {
            self.session.manage.resting.corner = in_corner(screen, rtl, (x, y), LEAVE);
            return;
        }
        let on = self.config.rules.hot_corner && !self.locked() && self.system_dialog().is_none();
        if on && in_corner(screen, rtl, (x, y), 0) {
            self.session.manage.resting.corner = true;
            self.send_shell_key(OVERVIEW);
        }
    }

    /// The window under the pointer gets the keys; it stays where it is in the pile. Not while
    /// the shell or a system dialog has them.
    fn focus_under_pointer(&mut self) {
        let others = self.locked()
            || self.session.shell.focus.is_some()
            || self.system_dialog().is_some()
            || !self.config.rules.focus_follows;
        let under = self.pointer.focus.map(|f| f.key);
        let Some(key) = under.filter(|k| !others && self.window_index(*k).is_some()) else {
            return;
        };
        if self.focus != Some(key) {
            self.session.user_epoch += 1;
            self.set_focus(Some(key));
        }
    }

    /// Clicks when the pointer has rested long enough.
    pub fn tick_resting(&mut self) {
        let due = self.session.manage.resting.due();
        if due.is_none_or(|at| at > self.now) {
            return;
        }
        self.session.manage.resting.at = None;
        if self.pointer.hidden || self.pointer.held > 0 || self.session.manage.idle.dark {
            return;
        }
        let button = self.mouse_button(BTN_PRIMARY);
        self.button(button, true);
        self.button(button, false);
    }

    pub(super) fn resting_deadline(&self) -> Option<u64> {
        self.session.manage.resting.due()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resting_pointer_clicks_once_and_a_trembling_hand_still_rests() {
        let mut r = Resting {
            dwell_ms: 800,
            ..Resting::default()
        };
        assert_eq!(r.due(), None, "it never moved");
        r.moved(100.0, 100.0, 1000, (0.0, 0.0));
        assert_eq!(r.due(), Some(1800));
        r.moved(103.0, 101.0, 1500, (100.0, 100.0));
        assert_eq!(r.due(), Some(1800), "drift");
        r.moved(140.0, 100.0, 1700, (103.0, 101.0));
        assert_eq!(r.due(), Some(2500), "it went on");
        r.at = None;
        r.moved(141.0, 100.0, 3000, (140.0, 100.0));
        assert_eq!(r.due(), None, "clicked there already");
        r.dwell_ms = 0;
        r.moved(500.0, 100.0, 4000, (141.0, 100.0));
        assert_eq!(r.due(), None);
    }

    #[test]
    fn the_corner_is_at_the_start_side() {
        let screen = Rect::new(0, 0, 1920, 1080);
        assert!(in_corner(screen, false, (0, 0), 0) && !in_corner(screen, true, (0, 0), 0));
        assert!(in_corner(screen, true, (1919, 0), 0) && !in_corner(screen, false, (1919, 0), 0));
        assert!(!in_corner(screen, false, (1, 0), 0) && in_corner(screen, false, (16, 9), 16));
        assert!(!in_corner(screen, false, (0, 1079), 16));
    }
}
