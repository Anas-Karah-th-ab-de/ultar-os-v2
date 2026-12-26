//! The accessibility tree for a reader outside the process (the screen reader, the helper;
//! `ultar-surface`, `proto::tree`): a number for each node that can travel, whether a node is
//! in view, where the caret stands, and operating a node.

use super::access::MENU_PARTS;
use super::{A11yNode, NodeId, Ui};
use crate::event::{Action, ActionKind, Event, PointerButton};
use crate::geom::{Point, Rect};
use crate::widgets::Widget;

impl NodeId {
    /// The handle as a number, for a reader in another process.
    pub fn to_bits(self) -> u64 {
        self.0
    }
}

impl Ui {
    /// The node with the number `bits` ([`NodeId::to_bits`]); `None` when it is gone.
    pub fn node_from_bits(&self, bits: u64) -> Option<NodeId> {
        let id = NodeId(bits);
        self.slot(id).map(|_| id)
    }

    /// `true` when some of the node is shown: not scrolled away, not outside the surface.
    /// Menus and toasts float above the tree and are never clipped by it.
    pub fn a11y_in_view(&self, node: &A11yNode) -> bool {
        let floating = node.part.is_some_and(|part| part >= MENU_PARTS);
        let surface = Rect::new(0.0, 0.0, self.size().w, self.size().h);
        let clip = match self.clip_rect(node.id).filter(|_| !floating) {
            Some(clip) => clip.intersect(&surface),
            None => surface,
        };
        let seen = node.rect.intersect(&clip);
        seen.w > 0.0 && seen.h > 0.0
    }

    /// The selection of a node in characters of its value (a line of a picture: of its name);
    /// both ends are the caret when nothing is selected. `None`: no caret there, or a
    /// password field, which says nothing about its content.
    pub fn a11y_caret(&self, node: &A11yNode) -> Option<(usize, usize)> {
        match (self.widget(node.id)?, node.part) {
            (Widget::TextField(field), None) if !field.is_password() => {
                let (from, to) = field
                    .selection()
                    .unwrap_or_else(|| (field.caret(), field.caret()));
                let characters = |byte: usize| {
                    let text = field.content();
                    text.get(..byte).map_or(0, |before| before.chars().count())
                };
                Some((characters(from), characters(to)))
            }
            (Widget::PixelArea(picture), Some(part)) => {
                let (line, from, to) = picture.text.as_ref()?.caret?;
                (line == part).then_some((from, to))
            }
            _ => None,
        }
    }

    /// Gives a node the keyboard focus for the screen reader (a part: the widget it belongs
    /// to). Nothing happens when the node is gone or takes no focus.
    pub fn a11y_focus(&mut self, id: NodeId) -> bool {
        self.focus_with_ring(id).is_ok()
    }

    /// Scrolls a node (a part of it) into view. The actions wait in [`Ui::take_actions`].
    pub fn a11y_show(&mut self, id: NodeId, part: Option<usize>) {
        let mut out = Vec::new();
        self.layout();
        if let Some(rect) = self.a11y_rect(id, part) {
            self.reveal_rect(id, rect, &mut out);
        }
        self.queue(out);
    }

    /// Operates a node (a part of it) for the screen reader, exactly as a click in its middle
    /// would: what the pointer cannot operate now – disabled, behind an open dialog – stays
    /// as it is. The node is scrolled into view first. The actions wait in
    /// [`Ui::take_actions`], as those of the clock do.
    pub fn a11y_press(&mut self, id: NodeId, part: Option<usize>) {
        self.a11y_show(id, part);
        let Some(rect) = self.a11y_rect(id, part).filter(|_| !self.is_disabled(id)) else {
            return;
        };
        let pos = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        if !self.floats(id, part) && self.hit(pos).is_none_or(|hit| !self.same_target(hit, id)) {
            return;
        }
        let button = PointerButton::Primary;
        // The pointer itself never moved: hover goes back to where it was.
        let back = match self.input.pointer {
            Some(pos) => Event::PointerMove { pos },
            None => Event::PointerLeave,
        };
        let mut out = Vec::new();
        for event in [
            Event::PointerDown { pos, button },
            Event::PointerUp { pos, button },
            back,
        ] {
            out.extend(self.handle(event).actions);
        }
        if let Some(line) = part.filter(|line| self.presses(id, *line)) {
            let kind = ActionKind::Selected(line);
            out.push(Action { node: id, kind });
        }
        self.queue(out);
    }

    /// Line `line` of picture `id` can be pressed (`PictureText::press`).
    fn presses(&self, id: NodeId, line: usize) -> bool {
        let Some(Widget::PixelArea(picture)) = self.widget(id) else {
            return false;
        };
        let text = picture.text.as_ref();
        text.is_some_and(|t| t.press && line < t.lines.len())
    }

    /// The part stands above the tree: a command of an open menu, a toast's button, an option
    /// of the open list.
    fn floats(&self, id: NodeId, part: Option<usize>) -> bool {
        let Some(part) = part else {
            return false;
        };
        part >= MENU_PARTS || self.is_open(id)
    }

    /// `hit` is `id`, inside it or around it (the text of a row stands for the row's switch).
    fn same_target(&self, hit: NodeId, id: NodeId) -> bool {
        self.is_inside(hit, id) || self.is_inside(id, hit)
    }

    /// Where a node or a part of it is now.
    fn a11y_rect(&mut self, id: NodeId, part: Option<usize>) -> Option<Rect> {
        if part.is_none() {
            return self.rect(id);
        }
        let nodes = self.a11y_tree();
        let node = nodes.iter().find(|n| n.id == id && n.part == part)?;
        Some(node.rect)
    }
}
