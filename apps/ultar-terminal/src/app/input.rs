//! Keys, the pointer over the output and the actions of the widget tree.

use super::Terminal;
use crate::links;
use crate::profile::Scheme;
use ultar_textview::Pos;
use ultar_ui::event::{Action, ActionKind, Event, Key, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::ui::{NodeId, UiError};

impl Terminal {
    /// A key that came to the terminal (history, scrolling, tabs, search, copy, size).
    pub fn key(&mut self, event: Event) -> Result<(), UiError> {
        let Event::Key { key, modifiers: m } = event else {
            return Ok(());
        };
        let shift_ctrl = m.ctrl && m.shift;
        match key {
            Key::Char('t' | 'T') if shift_ctrl => return self.new_tab(),
            Key::Char('w' | 'W') if shift_ctrl => return self.close_tab(self.active),
            Key::Char('f' | 'F') if shift_ctrl => return self.set_finding(true),
            Key::Char('c' | 'C') if shift_ctrl => self.copy(),
            Key::Char('c' | 'C') if m.ctrl => self.stop(),
            Key::Char('l' | 'L') if m.ctrl => {
                self.tab_mut().lines.clear();
                self.selection = None;
                return self.draw();
            }
            Key::Char('=' | '+') if m.ctrl => return self.zoom(Some(true)),
            Key::Char('-') if m.ctrl => return self.zoom(Some(false)),
            Key::Char('0') if m.ctrl => return self.zoom(None),
            Key::Tab if m.ctrl => {
                let n = self.tabs.len();
                let next = if m.shift {
                    (self.active + n - 1) % n
                } else {
                    (self.active + 1) % n
                };
                return self.show_tab(next);
            }
            Key::PageDown if m.ctrl => {
                return self.show_tab((self.active + 1) % self.tabs.len());
            }
            Key::PageUp if m.ctrl => {
                let n = self.tabs.len();
                return self.show_tab((self.active + n - 1) % n);
            }
            Key::Escape if self.finder.open => return self.set_finding(false),
            Key::ArrowUp | Key::ArrowDown if !m.command() => {
                return self.walk_history(key == Key::ArrowUp)
            }
            Key::PageUp | Key::PageDown => {
                let rows = self.rows();
                let step = rows.saturating_sub(1).max(1) as isize;
                self.scroll(if key == Key::PageUp { -step } else { step })?;
            }
            _ => {}
        }
        Ok(())
    }

    fn walk_history(&mut self, back: bool) -> Result<(), UiError> {
        let tab = &mut self.tabs[self.active];
        let n = tab.shell.history.len();
        if n == 0 {
            return Ok(());
        }
        let next = match (tab.walk, back) {
            (None, true) => Some(n - 1),
            (None, false) => None,
            (Some(i), true) => Some(i.saturating_sub(1)),
            (Some(i), false) if i + 1 < n => Some(i + 1),
            (Some(_), false) => None,
        };
        tab.walk = next;
        let text = next
            .map_or("", |i| tab.shell.history[i].as_str())
            .to_owned();
        if let Some(f) = self.nodes.field {
            self.ui.set_text(f, &text)?;
        }
        Ok(())
    }

    fn scroll(&mut self, lines: isize) -> Result<(), UiError> {
        let rows = self.rows();
        let tab = &mut self.tabs[self.active];
        let total = tab.lines.len();
        self.view.first = tab.first;
        self.view.scroll(lines, total, rows);
        tab.first = self.view.first;
        tab.follow = tab.first + rows >= total;
        self.draw()
    }

    /// How far one turn of the wheel moves the output, in points.
    pub fn wheel_turn(&mut self) -> f32 {
        self.view.set_env(self.output_env());
        self.view.wheel_turn()
    }

    /// The place in the shown tab's text under `pos` (window points), if it is over the output.
    fn text_at(&mut self, pos: Point) -> Option<Pos> {
        let rect = self.ui.rect(self.nodes.output?)?;
        if !rect.contains(pos) {
            return None;
        }
        let (w, _) = self.size()?;
        let s = self.ui.env().scale;
        let (x, y) = ((pos.x - rect.x) * s, (pos.y - rect.y) * s);
        self.view.set_env(self.output_env());
        let tab = &self.tabs[self.active];
        self.view.first = tab.first;
        if tab.lines.is_empty() {
            return None;
        }
        Some(self.view.hit(w, x, y, &tab.lines))
    }

    /// A pointer event: the wheel over the output scrolls it; a drag over it marks text; a
    /// Ctrl+click on a link opens it.
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        match event {
            Event::Scroll { pos, lines } => {
                let over = self
                    .nodes
                    .output
                    .and_then(|n| self.ui.rect(n))
                    .is_some_and(|r| r.contains(pos));
                if over {
                    let by = self.view.wheel(lines);
                    self.scroll(by)?;
                }
            }
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } => {
                if let Some(at) = self.text_at(pos) {
                    self.drag = Some((at, false));
                }
            }
            Event::PointerMove { pos } => {
                if let (Some((anchor, _)), Some(at)) = (self.drag, self.text_at(pos)) {
                    if at != anchor {
                        self.drag = Some((anchor, true));
                        let had = self.selection.is_some();
                        self.selection = Some((anchor, at));
                        if had {
                            self.draw()?;
                        } else {
                            self.keep_typed();
                            self.rebuild()?;
                        }
                    }
                }
            }
            Event::PointerUp {
                button: PointerButton::Primary,
                ..
            } => return self.release(),
            _ => {}
        }
        Ok(())
    }

    /// The button went up over the output: a drag keeps its mark; a Ctrl+click on a link
    /// opens it; any other click ends the mark.
    fn release(&mut self) -> Result<(), UiError> {
        let Some((anchor, moved)) = self.drag.take() else {
            return Ok(());
        };
        if moved {
            return Ok(());
        }
        if self.ui.modifiers().ctrl {
            if let Some(l) = links::link_at_pos(&self.tabs[self.active].lines, anchor) {
                return self.open_link(&l);
            }
        }
        if self.selection.take().is_some() {
            self.keep_typed();
            self.rebuild()?;
        }
        Ok(())
    }

    /// The actions of the widget tree.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for a in actions {
            let n = &self.nodes;
            let is = |x: Option<NodeId>| x == Some(a.node);
            let field = is(n.field);
            let run = is(n.run);
            match a.kind {
                ActionKind::Submitted if field => self.submit_field()?,
                ActionKind::Activated if run && self.busy() => self.stop(),
                ActionKind::Activated if run => self.submit_field()?,
                ActionKind::Selected(i) if is(n.tabs) => self.show_tab(i)?,
                ActionKind::Selected(i) if is(n.profile) => {
                    if let Some(s) = Scheme::ALL.get(i) {
                        self.set_profile(*s)?;
                    }
                }
                ActionKind::Activated if is(n.new_tab) => self.new_tab()?,
                ActionKind::Activated if is(n.find_open) => {
                    let open = !self.finder.open;
                    self.set_finding(open)?;
                }
                ActionKind::Activated if is(n.copy) => self.copy(),
                ActionKind::Activated if is(n.find_close) => self.set_finding(false)?,
                ActionKind::Activated if is(n.find_next) => self.find_step(true)?,
                ActionKind::Activated if is(n.find_prev) => self.find_step(false)?,
                ActionKind::Submitted if is(n.find_field) => self.find_step(true)?,
                ActionKind::TextChanged if is(n.find_field) => {
                    let q = self
                        .nodes
                        .find_field
                        .and_then(|f| self.ui.text(f).ok())
                        .unwrap_or_default()
                        .to_owned();
                    self.find(&q)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn submit_field(&mut self) -> Result<(), UiError> {
        let line = self
            .nodes
            .field
            .and_then(|f| self.ui.text(f).ok())
            .unwrap_or_default()
            .to_owned();
        self.submit(&line)
    }
}
