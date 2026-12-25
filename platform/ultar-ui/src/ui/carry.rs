//! A tree built again in place of another (a shell builds its bar anew for every minute of the
//! clock): what the pointer holds and where it is carry over to the same controls of the new
//! tree. Without it a press that came before the new tree and a release that came after were
//! no click – the press lived only in the old tree (VMware gate, 07.12.: the browser on the
//! bar did not start, the click fell on the turn of the minute).

use super::{NodeId, Press, Ui};

impl Ui {
    /// Whether the mouse or a finger holds a control. An app that builds its page anew by itself
    /// (a list that fills while the person looks at it) waits with it until the control is let
    /// go: the press would go with the old page, and the release would be no click.
    pub fn is_held(&self) -> bool {
        let i = &self.input;
        let pressed = i.mouse.is_some() || i.finger.is_some() || i.middle.is_some();
        pressed || self.layers.gestures.grab.is_some()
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
        input.modifiers = old.input.modifiers;
        self.layers.gestures = gestures;
        for id in [mouse.map(|p| p.node), finger.map(|p| p.node), hover]
            .into_iter()
            .flatten()
        {
            self.touch(id);
        }
    }
}
