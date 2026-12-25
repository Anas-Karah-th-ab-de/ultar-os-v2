//! Keys, pointer and touch on the reader: the shortcuts, wheel and drag scrolling, selecting
//! text, pinch zoom, and the clicks of the widgets.

use crate::app::{App, Drag, Out, PanelMode, Selection};
use crate::keys::{self, Context, Effect};
use crate::layout::Located;
use crate::state::{pinch_percent, px_to_page, Fit};
use crate::touch::Gesture;
use ultar_i18n::numbers::to_western_digits;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::ui::{NodeId, UiError};

/// One line of scrolling in logical points.
const LINE: f32 = 40.0;
/// How far a press must move before it is a selection and not a click (logical points).
const SLOP: f32 = 4.0;

impl App {
    /// What the keyboard is doing now (for the key map and the window's shortcut filter).
    pub fn key_context(&self) -> Context {
        let focus = self.ui.focused();
        // in a dialog Space and the arrows belong to its button or list, not to the page
        let asking = self.ask.is_some() || self.edit.ask.is_some();
        let typing = asking
            || focus.is_some()
                && (focus == self.nodes.finder.search_field
                    || focus == self.nodes.bar.page_field
                    || focus == self.nodes.dialogs.open_field
                    || focus == self.nodes.dialogs.password_field
                    || focus == self.nodes.edit.ask.field);
        Context {
            searching: self.find.open,
            typing,
        }
    }

    /// A key the widgets did not use (or the window handed over before them).
    pub fn key(&mut self, key: Key, modifiers: Modifiers) -> Result<(), UiError> {
        if self.ask.is_some() || self.edit.ask.is_some() || self.hold_key(key, modifiers)? {
            return Ok(());
        }
        let effect = keys::apply(key, modifiers, self.key_context());
        self.effect(effect)
    }

    /// Does what a shortcut names.
    pub fn effect(&mut self, effect: Effect) -> Result<(), UiError> {
        let open = self.doc.state == crate::doc::DocState::Open;
        let line = LINE * self.ui.env().scale;
        let (_, vh) = self.view_px();
        match effect {
            Effect::Open => return self.ask_open(),
            _ if !open => {}
            Effect::None => {}
            Effect::ZoomIn => self.zoom_by(1)?,
            Effect::ZoomOut => self.zoom_by(-1)?,
            Effect::ZoomReset => self.set_fit(Fit::Zoom(100))?,
            Effect::FitWidth => self.set_fit(Fit::Width)?,
            Effect::FitPage => self.set_fit(Fit::Page)?,
            Effect::Rotate => self.rotate()?,
            Effect::Search => self.open_search()?,
            Effect::CloseSearch => self.close_search()?,
            Effect::NextHit => self.step_hit(1)?,
            Effect::PrevHit => self.step_hit(-1)?,
            Effect::Copy => self.copy_selection(),
            Effect::SelectAll => self.select_all()?,
            Effect::ClearSelection if self.edit.tool != crate::edit::Tool::Select => {
                self.cancel_tool()?
            }
            Effect::ClearSelection => self.clear_selection()?,
            Effect::Save => self.save()?,
            Effect::Undo => self.undo_change()?,
            Effect::Night => self.toggle_night()?,
            Effect::Print => self.print_open()?,
            Effect::LineDown => self.scroll_by(0.0, line)?,
            Effect::LineUp => self.scroll_by(0.0, -line)?,
            Effect::LineLeft => self.scroll_by(-line, 0.0)?, // physical
            Effect::LineRight => self.scroll_by(line, 0.0)?, // physical
            Effect::PageDown => self.scroll_by(0.0, vh * 0.9)?,
            Effect::PageUp => self.scroll_by(0.0, -vh * 0.9)?,
            Effect::First => self.goto(0)?,
            Effect::Last => self.goto(self.doc.sizes.len().saturating_sub(1))?,
        }
        Ok(())
    }

    // ---- select and copy ------------------------------------------------------------------

    /// Offers the selected text on the clipboard (Ctrl+C).
    pub fn copy_selection(&mut self) {
        if let Some(text) = self.selected_text().filter(|t| !t.is_empty()) {
            self.out.push(Out::Copy(text));
        }
    }

    fn select_all(&mut self) -> Result<(), UiError> {
        let Some(text) = self.doc.text(self.view.page).filter(|t| !t.is_empty()) else {
            return Ok(());
        };
        self.pick.selection = Some(Selection {
            page: self.view.page,
            first: 0,
            last: text.words.len() - 1,
        });
        self.draw()
    }

    fn clear_selection(&mut self) -> Result<(), UiError> {
        if self.pick.selection.take().is_some() {
            self.draw()?;
        }
        Ok(())
    }

    // ---- pointer --------------------------------------------------------------------------

    /// A pointer event of the window (press, release, wheel, move with a button held).
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        if self.ask.is_some()
            || self.edit.ask.is_some()
            || self.doc.state != crate::doc::DocState::Open
        {
            return Ok(());
        }
        match event {
            Event::Scroll { pos, lines } => self.on_wheel(pos, lines),
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } => self.on_down(pos),
            Event::PointerMove { pos } => self.on_move(pos),
            Event::PointerUp {
                button: PointerButton::Primary,
                ..
            } => self.on_up(),
            _ => Ok(()),
        }
    }

    /// `pos` (window points) in the device pixels of `node`'s picture.
    fn in_node(&mut self, node: Option<NodeId>, pos: Point) -> Option<(f32, f32)> {
        self.ui.layout();
        let r = self.ui.rect(node?)?;
        let s = self.ui.env().scale;
        Some(((pos.x - r.x) * s, (pos.y - r.y) * s))
    }

    fn inside(&mut self, node: Option<NodeId>, pos: Point) -> bool {
        self.ui.layout();
        node.and_then(|n| self.ui.rect(n))
            .is_some_and(|r| r.contains(pos))
    }

    fn on_wheel(&mut self, pos: Point, lines: f32) -> Result<(), UiError> {
        let step = lines * LINE * self.ui.env().scale;
        if self.inside(self.nodes.page, pos) {
            return self.scroll_by(0.0, step);
        }
        if self.inside(self.nodes.side.thumbs, pos) {
            let h = self.view_h_of(self.nodes.side.thumbs);
            self.rail.scroll = (self.rail.scroll + step).clamp(0.0, self.rail.thumbs.max_scroll(h));
            self.update_wants();
            return self.draw();
        }
        Ok(())
    }

    fn view_h_of(&mut self, node: Option<NodeId>) -> f32 {
        self.ui.layout();
        let s = self.ui.env().scale;
        node.and_then(|n| self.ui.rect(n)).map_or(0.0, |r| r.h * s)
    }

    fn on_down(&mut self, pos: Point) -> Result<(), UiError> {
        if self.inside(self.nodes.side.thumbs, pos) {
            return self.click_thumb(pos);
        }
        if !self.inside(self.nodes.page, pos) {
            return Ok(());
        }
        if self.edit_press(pos)? {
            return Ok(());
        }
        let had = self.pick.selection.take().is_some();
        let (x, y) = self.in_node(self.nodes.page, pos).unwrap_or((0.0, 0.0));
        self.pick.drag = self.word_at(x, y).map(|(page, word)| Drag {
            page,
            anchor: word,
            start: (pos.x, pos.y),
            moved: false,
        });
        if had {
            self.draw()?;
        }
        Ok(())
    }

    fn click_thumb(&mut self, pos: Point) -> Result<(), UiError> {
        let Some((x, y)) = self.in_node(self.nodes.side.thumbs, pos) else {
            return Ok(());
        };
        let w = self.rail.thumbs.content_w;
        if let Some(Located { page, .. }) = self.rail.thumbs.locate(x, y, w, self.rail.scroll, 0.0)
        {
            return self.goto(page);
        }
        Ok(())
    }

    /// The page and the word under (or nearest to) a point of the page area (device pixels).
    fn word_at(&mut self, x: f32, y: f32) -> Option<(usize, usize)> {
        let (vw, _) = self.view_px();
        let at = self
            .view
            .layout
            .locate(x, y, vw, self.view.scroll, self.view.scroll_x)?;
        let size = self.doc.sizes.get(at.page).copied()?;
        let text = self.doc.text(at.page)?;
        let p = px_to_page((at.x, at.y), size, self.view.scale, self.view.rot);
        text.nearest_word(p).map(|w| (at.page, w))
    }

    fn on_move(&mut self, pos: Point) -> Result<(), UiError> {
        if self.edit_drag(pos)? {
            return Ok(());
        }
        let Some(mut drag) = self.pick.drag else {
            return Ok(());
        };
        let s = self.ui.env().scale;
        let moved = drag.moved || (pos.x - drag.start.0).hypot(pos.y - drag.start.1) * s > SLOP * s;
        drag.moved = moved;
        self.pick.drag = Some(drag);
        if !moved {
            return Ok(());
        }
        let (x, y) = self.in_node(self.nodes.page, pos).unwrap_or((0.0, 0.0));
        let Some(word) = self.drag_word(drag.page, x, y) else {
            return Ok(());
        };
        self.pick.selection = Some(Selection {
            page: drag.page,
            first: drag.anchor.min(word),
            last: drag.anchor.max(word),
        });
        self.draw()
    }

    /// The word the drag has reached: on its page the nearest one, above or below the page the
    /// first or the last.
    fn drag_word(&mut self, page: usize, x: f32, y: f32) -> Option<usize> {
        let row = self.view.layout.rows.get(page).copied()?;
        let text = self.doc.text(page)?;
        let cy = self.view.scroll + y;
        if cy < row.y {
            return Some(0);
        }
        if cy > row.y + row.h {
            return text.words.len().checked_sub(1);
        }
        let (vw, _) = self.view_px();
        let left = self.view.layout.origin_x(page, vw, self.view.scroll_x); // physical
        let size = self.doc.sizes.get(page).copied()?;
        let p = px_to_page((x - left, cy - row.y), size, self.view.scale, self.view.rot); // physical
        text.nearest_word(p)
    }

    /// The press ends: what was selected stays, a press without a drag selected nothing.
    fn on_up(&mut self) -> Result<(), UiError> {
        self.pick.drag = None;
        self.edit_release().map(|_| ())
    }

    // ---- touch ----------------------------------------------------------------------------

    /// A touch event on the page area: one finger pans, two fingers pinch.
    pub fn touch(&mut self, event: Event) -> Result<(), UiError> {
        if self.ask.is_some()
            || self.edit.ask.is_some()
            || self.doc.state != crate::doc::DocState::Open
        {
            return Ok(());
        }
        if let Event::TouchDown { pos, .. } = event {
            if !self.inside(self.nodes.page, pos) {
                return Ok(());
            }
        }
        if self.edit_touch(&event)? {
            return Ok(());
        }
        let s = self.ui.env().scale;
        match self.pick.touches.handle(&event) {
            Some(Gesture::Pan { dx, dy }) => self.scroll_by(-dx * s, -dy * s),
            Some(Gesture::PinchStart) => {
                self.pick.pinch_from = self.zoom_percent();
                Ok(())
            }
            Some(Gesture::PinchMove { start, dist }) => {
                let to = pinch_percent(self.pick.pinch_from, start, dist);
                if to == self.zoom_percent() {
                    return Ok(());
                }
                self.set_fit(Fit::Zoom(to))
            }
            Some(Gesture::PinchEnd) | None => Ok(()),
        }
    }

    // ---- the widgets ----------------------------------------------------------------------

    /// The actions the widget tree reported (clicks, typed text, chosen list items).
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for a in actions {
            self.action(a)?;
        }
        Ok(())
    }

    fn action(&mut self, a: Action) -> Result<(), UiError> {
        if self.edit_action(&a)? || self.print_action(&a)? {
            return Ok(());
        }
        let node = Some(a.node);
        let n = &self.nodes;
        let clicked = matches!(a.kind, ActionKind::Activated);
        let entered = matches!(a.kind, ActionKind::Submitted);
        if node == n.dialogs.dialog && matches!(a.kind, ActionKind::Closed) {
            self.ask = None;
            return self.rebuild();
        }
        if clicked && (node == n.bar.open || node == n.dialogs.empty_open) {
            return self.ask_open();
        }
        if clicked && self.text_click(a.node)? {
            return Ok(());
        }
        let n = &self.nodes;
        if clicked && node == n.bar.find {
            return self.open_search();
        }
        if clicked && node == n.bar.zoom_out {
            return self.zoom_by(-1);
        }
        if clicked && node == n.bar.zoom_in {
            return self.zoom_by(1);
        }
        if clicked && node == n.bar.fit_width {
            return self.set_fit(Fit::Width);
        }
        if clicked && node == n.bar.fit_page {
            return self.set_fit(Fit::Page);
        }
        if clicked && node == n.bar.rotate {
            return self.rotate();
        }
        self.action_more(a, clicked, entered)
    }

    fn action_more(&mut self, a: Action, clicked: bool, entered: bool) -> Result<(), UiError> {
        let node = Some(a.node);
        let n = &self.nodes;
        let typed = self.ui.text(a.node).map(str::to_owned).unwrap_or_default();
        if entered && node == n.bar.page_field {
            return self.go_to_field(&typed);
        }
        if matches!(a.kind, ActionKind::TextChanged) && node == n.finder.search_field {
            return self.start_search(&typed);
        }
        if entered && node == n.finder.search_field {
            return self.step_hit(1);
        }
        if clicked && node == n.finder.search_next {
            return self.step_hit(1);
        }
        if clicked && node == n.finder.search_prev {
            return self.step_hit(-1);
        }
        if clicked && node == n.finder.search_close {
            return self.close_search();
        }
        if clicked && (node == n.side.pages_tab || node == n.side.outline_tab) {
            self.rail.mode = if node == n.side.pages_tab {
                PanelMode::Pages
            } else {
                PanelMode::Outline
            };
            return self.rebuild();
        }
        if let (ActionKind::Selected(i), true) = (a.kind, node == n.side.outline) {
            let page = self.doc.outline.get(i).map(|o| o.page);
            return page.map_or(Ok(()), |p| self.goto(p));
        }
        self.action_dialog(a, clicked, entered)
    }

    fn action_dialog(&mut self, a: Action, clicked: bool, entered: bool) -> Result<(), UiError> {
        let node = Some(a.node);
        let n = &self.nodes;
        if (clicked && (node == n.dialogs.open_cancel || node == n.dialogs.password_cancel))
            || matches!(a.kind, ActionKind::Closed) && node == n.dialogs.dialog
        {
            self.ask = None;
            return self.rebuild();
        }
        if (clicked && node == n.dialogs.open_ok) || (entered && node == n.dialogs.open_field) {
            let entry = n
                .dialogs
                .open_field
                .and_then(|f| self.ui.text(f).ok())
                .unwrap_or("")
                .to_owned();
            return self.open_entry(&entry);
        }
        if (clicked && node == n.dialogs.password_ok)
            || (entered && node == n.dialogs.password_field)
        {
            let pw = n
                .dialogs
                .password_field
                .and_then(|f| self.ui.text(f).ok())
                .unwrap_or("")
                .to_owned();
            return self.retry_password(&pw);
        }
        if let (ActionKind::Selected(i), true) = (a.kind, node == n.dialogs.recents) {
            let entry = self.recents.entries.get(i).cloned();
            return entry.map_or(Ok(()), |e| self.open_entry(&e));
        }
        Ok(())
    }

    /// The page number typed in the field (digits of any script), clamped to the document.
    fn go_to_field(&mut self, typed: &str) -> Result<(), UiError> {
        let n = self.doc.sizes.len();
        match to_western_digits(typed.trim()).parse::<usize>() {
            Ok(p) if n > 0 => self.goto(p.clamp(1, n) - 1),
            _ => self.sync_chrome(),
        }
    }
}
