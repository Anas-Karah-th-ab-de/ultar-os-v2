//! A tree built again in place of another (a shell builds its bar anew for every minute of the
//! clock): what the pointer holds and where it is carry over to the same controls of the new
//! tree. Without it a press that came before the new tree and a release that came after were
//! no click – the press lived only in the old tree (VMware gate, 07.12.: the browser on the
//! bar did not start, the click fell on the turn of the minute).
//!
//! An app has one tree and clears it. There the page waits for the person's hand instead:
//! [`Ui::is_busy`], [`Rebuild`].

use super::{NodeId, Press, Ui};
use crate::widgets::Widget;

/// How long a hand that does nothing more keeps a page as it is (ms). A click is long over by then;
/// a release that never came must not hold the page for good.
const RESTS_MS: u64 = 5_000;

/// A page that is out of date and waits for the person's hand. An app that builds its page anew by
/// itself – a service told something, a reading came, a job ended – marks it here and builds it
/// when [`Rebuild::take`] says so: at once, or at the first turn after the control was let go.
///
/// The buttons of the old page still stand for what was there when they were drawn. So the news
/// wait too ([`Ui::is_busy`] is asked before they are taken), or a button names what it is for by
/// its identity, never by its place: a press on "Delete" of one thing must not hit another.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rebuild(bool);

impl Rebuild {
    /// The page is out of date.
    pub fn want(&mut self) {
        self.0 = true;
    }

    /// The page is out of date when `changed`.
    pub fn want_if(&mut self, changed: bool) {
        self.0 |= changed;
    }

    /// Whether to build the page now: it is out of date, and the person is not in the middle of
    /// something on `ui`. The mark is gone then.
    pub fn take(&mut self, ui: &Ui) -> bool {
        self.0 && !ui.is_busy() && std::mem::take(&mut self.0)
    }
}

impl Ui {
    /// Whether the mouse or a finger holds something: a control, a scroll bar, a list it scrolls,
    /// a button of a toast. A new tree would take it out of the hand, and the release would be no
    /// click.
    pub fn is_held(&self) -> bool {
        let (i, l) = (&self.input, &self.layers);
        let pressed = i.mouse.is_some() || i.finger.is_some() || i.middle.is_some();
        let drawn = l.gestures.grab.is_some() || l.drag.is_some() || l.toast_input.is_pressed();
        (pressed || drawn) && self.now_ms.saturating_sub(i.hand_at) < RESTS_MS
    }

    /// Whether the person is in the middle of something that a new tree would take away: what
    /// [`Ui::is_held`] names, an open menu or the open list of a select. An app that builds its
    /// page anew by itself waits with it until this is over.
    pub fn is_busy(&self) -> bool {
        self.is_held() || self.layers.menu.is_some() || self.input.popup.is_some()
    }

    /// The nodes the pointers hold, hover or are dragging: the ones a new tree has to name
    /// for [`Ui::carry_input`].
    pub fn held_nodes(&self) -> Vec<NodeId> {
        let i = &self.input;
        let g = &self.layers.gestures;
        let presses = [i.mouse, i.finger].into_iter().flatten().map(|p| p.node);
        presses
            .chain(i.hover)
            .chain(i.middle)
            .chain(g.grab.map(|grab| grab.node))
            .chain(g.hold.map(|hold| hold.node))
            .chain(g.last_click.map(|click| click.0))
            .collect()
    }

    /// Takes over the pointer state of `old`, the tree this one replaces: the presses of
    /// mouse and finger, the hovered node, the middle press, a dragged node, a held button,
    /// the last click (double click), the pointer's place and the modifier keys. `same`
    /// names the node of this tree that is the same control as a node of `old`; what it
    /// cannot name is dropped (that control is gone). Keyboard focus, open menus and
    /// dialogs stay as this tree has them.
    pub fn carry_input(&mut self, old: &Ui, same: impl Fn(NodeId) -> Option<NodeId>) {
        self.layout();
        let here = |id: NodeId| same(id).filter(|n| self.slot(*n).is_some());
        let press = |p: Option<Press>| {
            p.and_then(|p| here(p.node).map(|node| Press { node, part: p.part }))
        };
        let (mouse, finger) = (press(old.input.mouse), press(old.input.finger));
        let hover = old.input.hover.and_then(here);
        let hover_part = hover.and(old.input.hover_part);
        let middle = old.input.middle.and_then(here);
        let mut gestures = old.layers.gestures;
        gestures.grab = gestures
            .grab
            .and_then(|g| here(g.node).map(|node| crate::event::Grab { node, ..g }));
        gestures.hold = gestures
            .hold
            .and_then(|h| here(h.node).map(|node| crate::event::Hold { node, ..h }));
        gestures.last_click = gestures
            .last_click
            .and_then(|(node, at, pos)| here(node).map(|n| (n, at, pos)));
        // a revealed password belongs to the field of the old tree (the shell carries the text)
        gestures.reveal = None;
        let input = &mut self.input;
        (input.mouse, input.finger, input.middle) = (mouse, finger, middle);
        (input.hover, input.hover_part) = (hover, hover_part);
        input.touch = old.input.touch;
        input.pointer = old.input.pointer;
        input.hand_at = old.input.hand_at;
        input.modifiers = old.input.modifiers;
        self.layers.gestures = gestures;
        for id in [mouse.map(|p| p.node), finger.map(|p| p.node), hover]
            .into_iter()
            .flatten()
        {
            self.touch(id);
        }
    }

    /// Takes over how far `old`, the tree this one replaces, was scrolled, for the same page with
    /// news in it: both trees have as many scroll containers, in the same order. Otherwise each
    /// starts at its top.
    pub fn carry_scroll(&mut self, old: &Ui) {
        self.layout();
        let scrollers = |ui: &Ui| -> Vec<NodeId> {
            let nodes = ui.order.iter().copied();
            let scrolls = |id: &NodeId| matches!(ui.nodes[id.index()].widget, Widget::Scroll(_));
            nodes.filter(scrolls).collect()
        };
        let (before, now) = (scrollers(old), scrollers(self));
        if before.len() != now.len() {
            return;
        }
        for (from, to) in before.into_iter().zip(now) {
            let offset = old.scroll_offset(from).unwrap_or_default();
            let _ = self.set_scroll_offset(to, offset);
        }
    }
}
