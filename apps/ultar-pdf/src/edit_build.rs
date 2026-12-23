//! The editing's part of the window: the "Edit" and "Night" buttons of the tool bar, the
//! edit bar below it (highlight, note, sign, undo, save – or the hint of the note and sign
//! modes), its questions (a note's text, a field's value, a note to read, leaving unsaved),
//! the clicks on them, and what a press on the page does in the note and sign modes.

use crate::app::App;
use crate::doc::DocState;
use crate::edit::{EditAsk, Tool, MAX_FIELD, MAX_NOTE};
use crate::state::px_to_page;
use ultar_office::pdfedit::FieldKind;
use ultar_ui::event::{Action, ActionKind, Event};
use ultar_ui::geom::Point;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, Select, Text, TextField};

/// The editing's nodes.
#[derive(Default)]
pub(crate) struct EditNodes {
    pub toggle: Option<NodeId>,
    pub night: Option<NodeId>,
    pub highlight: Option<NodeId>,
    pub note: Option<NodeId>,
    pub sign: Option<NodeId>,
    /// "Sign digitally" (with the signing service).
    pub digital: Option<NodeId>,
    pub undo: Option<NodeId>,
    pub save: Option<NodeId>,
    /// "Done" of the sign mode.
    pub done: Option<NodeId>,
    /// "Discard" / "Cancel" of the sign and note modes.
    pub discard: Option<NodeId>,
    /// The open question.
    pub ask: AskNodes,
}

/// The nodes of the editing's question.
#[derive(Default)]
pub(crate) struct AskNodes {
    pub dialog: Option<NodeId>,
    pub field: Option<NodeId>,
    /// The options of a list field.
    pub choice: Option<NodeId>,
    /// "Delete" of a note that is shown.
    pub remove: Option<NodeId>,
    pub ok: Option<NodeId>,
    pub cancel: Option<NodeId>,
    /// "Don't save" of the leave question.
    pub drop: Option<NodeId>,
}

/// How far a finger may move and still tap (logical points).
const TAP_SLOP: f32 = 8.0;

/// Text that breaks into lines.
fn wrapped(label: Label) -> Text {
    Text::new(label).spec(TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap))
}

fn plain(key: &str) -> Button {
    Button::new(Label::key(key)).variant(ButtonVariant::Plain)
}

impl App {
    /// "Edit" and "Night" at the end of the tool bar.
    pub(crate) fn build_edit_tools(&mut self, bar: NodeId) -> Result<(), UiError> {
        let open = self.doc.state == DocState::Open;
        let toggle = plain("pdf.edit").toggled(self.edit.bar);
        let night = plain("pdf.night").toggled(self.edit.night);
        let toggle = self.ui.add(bar, toggle)?;
        self.nodes.edit.toggle = Some(toggle);
        self.nodes.edit.night = Some(self.ui.add(bar, night)?);
        self.ui.set_disabled(toggle, !open)
    }

    /// The edit bar (while it is switched on and a document is open).
    pub(crate) fn build_edit_bar(&mut self, root: NodeId) -> Result<(), UiError> {
        if !self.edit.bar || self.doc.state != DocState::Open {
            return Ok(());
        }
        let bar = self.ui.add(
            root,
            Flex::row()
                .wrap()
                .gap(Space::S4)
                .padding(Padding::all(Space::S8))
                .cross(CrossAlign::Center),
        )?;
        match self.edit.tool {
            Tool::Select => self.edit_buttons(bar)?,
            Tool::Note => {
                self.hint(bar, "pdf.edit.note_hint")?;
                self.nodes.edit.discard = Some(self.ui.add(bar, plain("pdf.edit.cancel"))?);
            }
            Tool::Sign => {
                self.hint(bar, "pdf.edit.sign_hint")?;
                let done = self.ui.add(bar, Button::new(Label::key("pdf.edit.done")))?;
                self.ui.set_disabled(done, self.edit.ink.is_empty())?;
                self.nodes.edit.done = Some(done);
                self.nodes.edit.discard = Some(self.ui.add(bar, plain("pdf.edit.discard"))?);
            }
        }
        if let Some(key) = self.edit.status {
            self.hint(bar, key)?;
        }
        Ok(())
    }

    fn hint(&mut self, bar: NodeId, key: &str) -> Result<(), UiError> {
        let text = Text::new(Label::key(key)).color(ColorRole::TextMuted);
        self.ui.add(bar, text)?;
        Ok(())
    }

    fn edit_buttons(&mut self, bar: NodeId) -> Result<(), UiError> {
        let busy = self.edit.busy();
        let ui = &mut self.ui;
        let n = &mut self.nodes.edit;
        n.highlight = Some(ui.add(bar, plain("pdf.edit.highlight"))?);
        n.note = Some(ui.add(bar, plain("pdf.edit.note"))?);
        n.sign = Some(ui.add(bar, plain("pdf.edit.sign"))?);
        n.digital = None;
        if self.edit.writing.signer.is_some() {
            n.digital = Some(ui.add(bar, plain("pdf.edit.digital"))?);
        }
        let undo = ui.add(bar, plain("pdf.edit.undo"))?;
        let save = ui.add(bar, Button::new(Label::key("pdf.edit.save")))?;
        for id in [n.highlight, n.note, n.sign, n.digital]
            .into_iter()
            .flatten()
        {
            ui.set_disabled(id, busy)?;
        }
        ui.set_disabled(undo, busy || self.edit.undo.is_empty())?;
        ui.set_disabled(save, busy || !self.edit.dirty())?;
        n.undo = Some(undo);
        n.save = Some(save);
        Ok(())
    }

    /// The editing's question, if one is open.
    pub(crate) fn build_edit_dialog(&mut self) -> Result<(), UiError> {
        let Some(ask) = self.edit.ask.clone() else {
            return Ok(());
        };
        let root = self.ui.root();
        let title = match &ask {
            EditAsk::Note { .. } | EditAsk::ShowNote(_) => Label::key("pdf.edit.note"),
            EditAsk::Field(i) => match self.doc.marks.fields.get(*i) {
                Some(f) if !f.name.is_empty() => Label::data(&f.name),
                _ => Label::key("pdf.edit.field"),
            },
            EditAsk::Leave => Label::key("pdf.edit.leave"),
        };
        let dialog = self.ui.add(root, Dialog::new(title))?;
        self.nodes.edit.ask.dialog = Some(dialog);
        let focus = self.dialog_body(dialog, &ask)?;
        let row = self.ui.add(
            dialog,
            Flex::row().wrap().gap(Space::S8).main(MainAlign::End),
        )?;
        let (cancel, ok) = match ask {
            EditAsk::ShowNote(_) => (None, "pdf.edit.close"),
            EditAsk::Leave => (Some("pdf.edit.cancel"), "pdf.edit.save"),
            EditAsk::Note { .. } => (Some("pdf.edit.cancel"), "pdf.edit.add"),
            EditAsk::Field(_) => (Some("pdf.edit.cancel"), "pdf.edit.apply"),
        };
        if let Some(c) = cancel {
            self.nodes.edit.ask.cancel = Some(self.ui.add(row, plain(c))?);
        }
        if ask == EditAsk::Leave {
            self.nodes.edit.ask.drop = Some(self.ui.add(row, plain("pdf.edit.drop"))?);
        }
        if let EditAsk::ShowNote(i) = ask {
            let kept = self.doc.marks.notes.get(i).is_none_or(|n| n.id.is_none());
            let remove = self.ui.add(row, plain("pdf.edit.remove"))?;
            self.ui.set_disabled(remove, kept || self.edit.busy())?;
            self.nodes.edit.ask.remove = Some(remove);
        }
        let ok = self.ui.add(row, Button::new(Label::key(ok)))?;
        self.nodes.edit.ask.ok = Some(ok);
        self.ui.set_default_action(dialog, Some(ok))?;
        self.ui.open_dialog(dialog)?;
        self.ui.focus(focus.unwrap_or(ok))
    }

    fn dialog_body(&mut self, dialog: NodeId, ask: &EditAsk) -> Result<Option<NodeId>, UiError> {
        let (key, text, most) = match ask {
            EditAsk::Note { .. } => ("pdf.edit.note_text", String::new(), MAX_NOTE),
            EditAsk::Field(i) => {
                let f = self.doc.marks.fields.get(*i);
                if let Some(f) = f.filter(|f| f.kind == FieldKind::Choice) {
                    let now = f.options.iter().position(|o| o.value == f.value);
                    let names = f.options.iter().map(|o| Label::data(&o.shown)).collect();
                    let select = Select::new(Label::key("pdf.edit.field_text"), names)
                        .selected(now.unwrap_or(0));
                    let select = self.ui.add(dialog, select)?;
                    self.nodes.edit.ask.choice = Some(select);
                    return Ok(Some(select));
                }
                let most = f
                    .and_then(|f| f.max_len)
                    .unwrap_or(MAX_FIELD)
                    .min(MAX_FIELD);
                (
                    "pdf.edit.field_text",
                    f.map(|f| f.value.clone()).unwrap_or_default(),
                    most,
                )
            }
            EditAsk::ShowNote(i) => {
                let text = self
                    .doc
                    .marks
                    .notes
                    .get(*i)
                    .map(|n| n.text.clone())
                    .unwrap_or_default();
                self.ui.add(dialog, wrapped(Label::data(&text)))?;
                return Ok(None);
            }
            EditAsk::Leave => {
                self.ui
                    .add(dialog, wrapped(Label::key("pdf.edit.leave_hint")))?;
                return Ok(None);
            }
        };
        let field = TextField::new(Label::key(key))
            .labelled()
            .max_len(most)
            .text(&text);
        let field = self.ui.add(dialog, field)?;
        self.nodes.edit.ask.field = Some(field);
        Ok(Some(field))
    }

    /// A click of the editing's widgets; `false`: not one of them.
    pub(crate) fn edit_action(&mut self, a: &Action) -> Result<bool, UiError> {
        let node = Some(a.node);
        let n = &self.nodes.edit.ask;
        let clicked = matches!(a.kind, ActionKind::Activated);
        if node == n.dialog && matches!(a.kind, ActionKind::Closed) || clicked && node == n.cancel {
            self.edit.ask = None;
            self.edit.close_after_save = false;
            self.rebuild()?;
            return Ok(true);
        }
        let entered = matches!(a.kind, ActionKind::Submitted) && node == n.field;
        if (clicked && node == n.ok) || entered {
            let typed = n
                .field
                .and_then(|f| self.ui.text(f).ok())
                .unwrap_or("")
                .to_owned();
            let chosen = n.choice.and_then(|c| self.ui.selected(c).ok());
            match self.edit.ask {
                Some(EditAsk::Field(_)) if chosen.is_some() => {
                    self.choose_option(chosen.unwrap_or(0))?
                }
                Some(EditAsk::Note { .. }) => self.add_note(&typed)?,
                Some(EditAsk::Field(_)) => self.set_field(&typed)?,
                Some(EditAsk::Leave) => {
                    self.edit.ask = None;
                    self.edit.close_after_save = true;
                    self.save()?;
                }
                _ => {
                    self.edit.ask = None;
                    self.rebuild()?;
                }
            }
            return Ok(true);
        }
        if clicked && node.is_some() && node == n.remove {
            self.remove_note()?;
            return Ok(true);
        }
        if clicked && node == n.drop {
            self.edit.ask = None;
            self.out.push(crate::app::Out::Close);
            return Ok(true);
        }
        if !clicked {
            return Ok(false);
        }
        self.edit_click(node)
    }

    /// A click of the tool bar's "Edit" and "Night" or of the edit bar; `false`: none of them.
    fn edit_click(&mut self, node: Option<NodeId>) -> Result<bool, UiError> {
        let n = &self.nodes.edit;
        if node.is_none() {
            return Ok(false);
        }
        if node == n.toggle {
            self.edit.bar = !self.edit.bar;
            self.edit.tool = Tool::Select;
            self.edit.ink.clear();
            self.rebuild()?;
        } else if node == n.night {
            self.toggle_night()?;
        } else if node == n.highlight && self.pick.selection.is_none() {
            self.edit.status = Some("pdf.edit.select_first");
            self.rebuild()?;
        } else if node == n.highlight {
            self.highlight()?;
        } else if node == n.note {
            self.note_tool()?;
        } else if node == n.sign {
            self.sign_tool()?;
        } else if node == n.digital {
            self.digital_sign()?;
        } else if node == n.undo {
            self.undo_change()?;
        } else if node == n.save {
            self.save()?;
        } else if node == n.done {
            self.sign_done()?;
        } else if node == n.discard {
            self.cancel_tool()?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// A press on the page in the note or sign mode, or on a field or a note; `true` when it
    /// was taken (no text selection starts).
    pub(crate) fn edit_press(&mut self, pos: Point) -> Result<bool, UiError> {
        let Some((page, p)) = self.point_under(pos) else {
            return Ok(false);
        };
        match self.edit.tool {
            Tool::Sign => {
                self.stroke_start(page, p);
                self.draw()?;
                Ok(true)
            }
            Tool::Note => {
                self.edit.ask = Some(EditAsk::Note { page, at: p });
                self.rebuild()?;
                Ok(true)
            }
            Tool::Select => {
                let inside =
                    |r: &[f32; 4]| p.0 >= r[0] && p.0 <= r[2] && p.1 >= r[1] && p.1 <= r[3];
                let marks = &self.doc.marks;
                if let Some(i) = marks
                    .fields
                    .iter()
                    .position(|f| f.page == page && inside(&f.rect))
                {
                    self.field_click(i)?;
                    return Ok(true);
                }
                if let Some(i) = marks
                    .notes
                    .iter()
                    .position(|n| n.page == page && inside(&n.rect))
                {
                    self.edit.ask = Some(EditAsk::ShowNote(i));
                    self.rebuild()?;
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }

    /// The pointer (or finger) moved while drawing.
    pub(crate) fn edit_drag(&mut self, pos: Point) -> Result<bool, UiError> {
        if self.edit.tool != Tool::Sign || !self.edit.drawing {
            return Ok(false);
        }
        let Some(page) = self.edit.ink.last().map(|s| s.0) else {
            return Ok(true);
        };
        if let Some(p) = self.point_on(page, pos) {
            self.stroke_to(p);
            self.draw()?;
        }
        Ok(true)
    }

    /// The press ended: a stroke ends (the "Done" button is enabled with the first one).
    pub(crate) fn edit_release(&mut self) -> Result<bool, UiError> {
        if self.edit.tool != Tool::Sign {
            return Ok(false);
        }
        let first = self.edit.drawing && self.edit.ink.len() == 1;
        self.edit.drawing = false;
        if first {
            self.rebuild()?;
        }
        Ok(true)
    }

    /// A finger on the page: in sign mode it draws (and does not pan); elsewhere a tap that
    /// did not move opens a field or a note, or places a note. `true` when it was taken.
    pub(crate) fn edit_touch(&mut self, event: &Event) -> Result<bool, UiError> {
        let sign = self.edit.tool == Tool::Sign;
        match *event {
            Event::TouchDown { id, pos } => {
                self.edit.tap = Some((id, (pos.x, pos.y)));
                if sign && !self.edit.drawing {
                    return self.edit_press(pos);
                }
                Ok(sign)
            }
            Event::TouchMove { id, pos } => {
                let far = self.edit.tap.is_some_and(|(t, at)| {
                    t == id && (pos.x - at.0).hypot(pos.y - at.1) > TAP_SLOP
                });
                if far {
                    self.edit.tap = None;
                }
                if sign {
                    return self.edit_drag(pos);
                }
                Ok(false)
            }
            Event::TouchUp { id, pos } => {
                let tap = self.edit.tap.take().is_some_and(|(t, _)| t == id);
                if sign {
                    return self.edit_release();
                }
                if tap {
                    return self.edit_press(pos);
                }
                Ok(false)
            }
            _ => Ok(sign),
        }
    }

    /// The page under a window point and the point on it (reader coordinates).
    fn point_under(&mut self, pos: Point) -> Option<(usize, (f32, f32))> {
        let (x, y) = self.page_px(pos)?;
        let (vw, _) = self.view_px();
        let at = self
            .view
            .layout
            .locate(x, y, vw, self.view.scroll, self.view.scroll_x)?;
        let size = self.doc.sizes.get(at.page).copied()?;
        Some((
            at.page,
            px_to_page((at.x, at.y), size, self.view.scale, self.view.rot),
        ))
    }

    /// A window point on `page` (also beside it, while a stroke goes on).
    fn point_on(&mut self, page: usize, pos: Point) -> Option<(f32, f32)> {
        let (x, y) = self.page_px(pos)?;
        let row = self.view.layout.rows.get(page).copied()?;
        let (vw, _) = self.view_px();
        let ox = self.view.layout.origin_x(page, vw, self.view.scroll_x);
        let size = self.doc.sizes.get(page).copied()?;
        let p = px_to_page(
            (x - ox, self.view.scroll + y - row.y),
            size,
            self.view.scale,
            self.view.rot,
        );
        Some((p.0.clamp(0.0, size.0), p.1.clamp(0.0, size.1)))
    }

    /// A window point in the device pixels of the page area.
    fn page_px(&mut self, pos: Point) -> Option<(f32, f32)> {
        self.ui.layout();
        let r = self.ui.rect(self.nodes.page?)?;
        if !r.contains(pos) {
            return None;
        }
        let s = self.ui.env().scale;
        Some(((pos.x - r.x) * s, (pos.y - r.y) * s))
    }
}
