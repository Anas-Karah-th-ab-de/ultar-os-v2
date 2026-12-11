//! Operation by a remote control: four arrows, OK and Back – no Tab key and no pointer (a TV
//! box). With [`Ui::set_remote`] on,
//!
//! - Up and Down always lead on: a slider, a radio group and an arrangement leave them to the
//!   focus, a table, a tree and a month grid give them up at their edge, and a scroll
//!   container whose content has stops of its own is no stop (the focus scrolls it);
//! - Left and Right operate the focused widget; where it has no use for them, they go to the
//!   nearest stop on that side (from a list to the page beside it, along a row of buttons);
//! - a text field reached with the arrows is only passed: OK begins typing (the on-screen
//!   keyboard shows, and takes the arrows), Back or the keyboard's Enter ends it;
//! - OK also ticks a checkbox (there is no Space).

use super::{Action, Key, Modifiers};
use crate::geom::Rect;
use crate::ui::{NodeId, Ui};
use crate::widgets::{TableCursor, Widget};

/// How much farther a stop beside the row of the focus counts than one in it.
const OFF_ROW: f32 = 3.0;

/// The remote control of a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Remote {
    /// The tree is operated by a remote control.
    pub(crate) on: bool,
    /// The focused text field is only passed: no typing until OK.
    pub(crate) parked: bool,
}

impl Ui {
    /// Whether the keys come from a remote control (see the module: Up and Down always move
    /// the focus, a text field waits for OK). Off: the keys of a keyboard.
    pub fn set_remote(&mut self, on: bool) {
        self.input.remote = Remote { on, parked: false };
    }

    /// `true` when the tree is operated by a remote control.
    pub fn is_remote(&self) -> bool {
        self.input.remote.on
    }

    /// `true` while the focused text field is only passed by the remote control: it takes
    /// no text and wants no on-screen keyboard until OK.
    pub fn text_parked(&self) -> bool {
        self.input.remote.parked
    }

    /// A scroll container that is no stop for a remote control: the focus on a stop inside
    /// scrolls it. One without stops (a text to read) stays a stop, Up and Down scroll it.
    pub(crate) fn remote_skips(&self, id: NodeId) -> bool {
        if !self.input.remote.on || self.nodes[id.index()].widget.is_interactive() {
            return false;
        }
        let mut stack = self.children(id).to_vec();
        while let Some(node) = stack.pop() {
            if self.interactive(node) && !self.is_disabled(node) {
                return true;
            }
            stack.extend_from_slice(self.children(node));
        }
        false
    }

    /// The focus arrived at `id` with an arrow of the remote control: a text field is parked.
    pub(crate) fn remote_arrived(&mut self, id: NodeId) {
        let field = matches!(self.widget(id), Some(Widget::TextField(_)));
        self.input.remote.parked = self.input.remote.on && field;
    }

    /// The keys a remote control changes; `None` leaves the key to the usual order.
    pub(crate) fn remote_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        out: &mut Vec<Action>,
    ) -> Option<bool> {
        if modifiers.command() || modifiers.shift {
            return None;
        }
        let focus = self.input.focus.filter(|id| !self.is_disabled(*id));
        let is = |ui: &Ui, wanted: fn(&Widget) -> bool| {
            focus.and_then(|id| ui.widget(id)).is_some_and(wanted)
        };
        if let Some(id) = focus.filter(|_| is(self, |w| matches!(w, Widget::TextField(_)))) {
            if let Some(done) = self.remote_field_key(id, key) {
                return Some(done);
            }
        }
        let checkbox = is(self, |w| matches!(w, Widget::Checkbox(_)));
        match (key, focus) {
            (Key::ArrowUp | Key::ArrowDown, _) => {
                let down = key == Key::ArrowDown;
                focus
                    .is_none_or(|id| self.gives_up(id, down))
                    .then(|| self.move_focus(down, false))
            }
            (Key::ArrowLeft | Key::ArrowRight, Some(id)) if !self.takes_sideways(id) => {
                Some(self.focus_beside(id, key == Key::ArrowRight))
            }
            (Key::Enter, Some(id)) if checkbox => {
                self.activate(id, None, out);
                self.set_focus(Some(id), true);
                Some(true)
            }
            _ => None,
        }
    }

    /// A text field under a remote control: passed until OK, typed in until Back or Enter.
    fn remote_field_key(&mut self, id: NodeId, key: Key) -> Option<bool> {
        let parked = self.input.remote.parked;
        match key {
            Key::Enter if parked => {
                self.input.remote.parked = false;
                self.touch(id);
                Some(true)
            }
            Key::ArrowUp | Key::ArrowDown if parked => {
                Some(self.move_focus(key == Key::ArrowDown, false))
            }
            Key::ArrowLeft | Key::ArrowRight if parked => {
                Some(self.focus_beside(id, key == Key::ArrowRight))
            }
            // a keyboard that is there after all: typing begins with its first key
            Key::Char(_) | Key::Space | Key::Backspace | Key::Delete if parked => {
                self.input.remote.parked = false;
                None
            }
            Key::Escape if !parked => {
                self.input.remote.parked = true;
                self.set_focus(Some(id), true);
                self.touch(id);
                Some(true)
            }
            // the field takes its Enter (it submits), then the typing is over
            Key::Enter => {
                self.input.remote.parked = true;
                self.touch(id);
                None
            }
            _ => None,
        }
    }

    /// `true` when the widget has no use for Up or Down (any more): the key of the remote
    /// control moves the focus on.
    fn gives_up(&self, id: NodeId, down: bool) -> bool {
        match self.widget(id) {
            Some(Widget::Slider(_) | Widget::RadioGroup(_) | Widget::Arrangement(_)) => true,
            Some(Widget::Table(table)) => match (table.cursor, down) {
                (TableCursor::Header(_), false) => true,
                (TableCursor::Header(_), true) => table.rows.is_empty(),
                (TableCursor::Rows, true) => {
                    let last = table.rows.len().saturating_sub(1);
                    table.rows.is_empty() || table.selected.is_some_and(|row| row >= last)
                }
                (TableCursor::Rows, false) => {
                    table.columns.is_empty() && table.selected.is_none_or(|row| row == 0)
                }
            },
            Some(Widget::Tree(tree)) => {
                let visible = tree.visible();
                let edge = if down {
                    visible.last()
                } else {
                    visible.first()
                };
                match tree.selected {
                    Some(selected) => edge.is_none_or(|e| *e == selected),
                    None => !down || visible.is_empty(),
                }
            }
            Some(Widget::DayGrid(grid)) => {
                let key = if down { Key::ArrowDown } else { Key::ArrowUp };
                grid.step(key, true).is_none()
            }
            _ => false,
        }
    }

    /// `true` when the widget uses Left and Right itself.
    fn takes_sideways(&self, id: NodeId) -> bool {
        match self.widget(id) {
            Some(Widget::Table(table)) => matches!(table.cursor, TableCursor::Header(_)),
            Some(
                Widget::Slider(_)
                | Widget::RadioGroup(_)
                | Widget::Tabs(_)
                | Widget::Arrangement(_)
                | Widget::Tree(_)
                | Widget::DayGrid(_)
                | Widget::TextField(_),
            ) => true,
            _ => false,
        }
    }

    /// Moves the focus to the nearest stop left or right of `id`: one in its row first, else
    /// the one nearest above or below it. `false`: nothing lies on that side.
    fn focus_beside(&mut self, id: NodeId, right: bool) -> bool {
        let Some(from) = self.rect(id) else {
            return false;
        };
        let stops: Vec<NodeId> = self.focusable().filter(|other| *other != id).collect();
        let mut best: Option<(f32, NodeId)> = None;
        for other in stops {
            let Some(distance) = self.rect(other).and_then(|r| beside(from, r, right)) else {
                continue;
            };
            if best.is_none_or(|(least, _)| distance < least) {
                best = Some((distance, other));
            }
        }
        let Some((_, target)) = best else {
            return false;
        };
        self.set_focus(Some(target), true);
        self.remote_arrived(target);
        true
    }
}

/// How far `to` lies beside `from` on the side asked for (`None`: it does not lie there).
fn beside(from: Rect, to: Rect, right: bool) -> Option<f32> {
    let gap = if right {
        to.x - (from.x + from.w)
    } else {
        from.x - (to.x + to.w)
    };
    if gap < -0.5 {
        return None;
    }
    let above = from.y - (to.y + to.h);
    let below = to.y - (from.y + from.h);
    Some(gap.max(0.0) + OFF_ROW * above.max(below).max(0.0))
}
