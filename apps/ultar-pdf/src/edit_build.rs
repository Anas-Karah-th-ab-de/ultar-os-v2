//! The editing's part of the window: the "Edit" and "Night" buttons of the tool bar, the
//! edit bar below it (highlight, note, sign, undo, save – or the hint of the note and sign
//! modes), its questions (a note's text, a field's value, a note to read, leaving unsaved),
//! the clicks on them, and what a press on the page does in the note and sign modes.

use crate::app::App;
use crate::doc::DocState;
use crate::edit::{Drawn, EditAsk, Leaving, Tool, MAX_FIELD, MAX_NOTE};
use crate::hold::Part;
use crate::hold_build::HeldNodes;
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
    pub black: Option<NodeId>,
    /// "Next": picks the next field or annotation, and the buttons of what is picked.
    pub next: Option<NodeId>,
    pub held: HeldNodes,
    pub undo: Option<NodeId>,
    pub save: Option<NodeId>,
    /// "Done" of the sign mode, "Black out" of the mode of that name.
    pub done: Option<NodeId>,
    /// "Discard" / "Cancel" of the modes.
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

/// Longest name shown in a signature field.
const MAX_NAME: usize = 80;
/// How far a finger may move and still tap (logical points).
const TAP_SLOP: f32 = 8.0;

/// Text that breaks into lines.
pub(crate) fn wrapped(label: Label) -> Text {
    Text::new(label).spec(TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap))
}

pub(crate) fn plain(key: &str) -> Button {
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
                self.ui.set_disabled(done, self.edit.drawn.ink.is_empty())?;
                self.nodes.edit.done = Some(done);
                self.nodes.edit.discard = Some(self.ui.add(bar, plain("pdf.edit.discard"))?);
            }
            Tool::Black => self.black_buttons(bar)?,
        }
        // a picked annotation says how it is moved, until there is something to tell
        let held = self.edit.held.as_ref();
        let how = held.filter(|h| h.movable()).map(|h| match h.resizable() {
            true => "pdf.held.hint",
            false => "pdf.held.hint_move",
        });
        if let Some(key) = self.saving_said().or(self.edit.status).or(how) {
            self.hint(bar, key)?;
        }
        Ok(())
    }

    pub(crate) fn hint(&mut self, bar: NodeId, key: &str) -> Result<(), UiError> {
        let text = Text::new(self.status_label(key)).color(ColorRole::TextMuted);
        self.ui.add(bar, text)?;
        Ok(())
    }

    /// The tools, or – while something is picked – what can be done with it; then the way to
    /// the next field or annotation, "undo" and "save".
    fn edit_buttons(&mut self, bar: NodeId) -> Result<(), UiError> {
        let busy = self.edit.busy();
        if self.edit.held.is_some() {
            self.held_buttons(bar)?;
        } else {
            self.tool_buttons(bar, busy)?;
        }
        let things = self.has_things();
        let ui = &mut self.ui;
        let next = ui.add(bar, plain("pdf.held.next"))?;
        ui.set_disabled(next, !things)?;
        let undo = ui.add(bar, plain("pdf.edit.undo"))?;
        let save = Button::new(Label::key("pdf.edit.save")).variant(ButtonVariant::Primary);
        let save = ui.add(bar, save)?;
        ui.set_disabled(undo, busy || self.edit.steps.is_empty())?;
        ui.set_disabled(save, busy || !self.edit.dirty())?;
        let n = &mut self.nodes.edit;
        (n.next, n.undo, n.save) = (Some(next), Some(undo), Some(save));
        Ok(())
    }

    fn tool_buttons(&mut self, bar: NodeId, busy: bool) -> Result<(), UiError> {
        let ui = &mut self.ui;
        let n = &mut self.nodes.edit;
        n.highlight = Some(ui.add(bar, plain("pdf.edit.highlight"))?);
        n.note = Some(ui.add(bar, plain("pdf.edit.note"))?);
        n.sign = Some(ui.add(bar, plain("pdf.edit.sign"))?);
        if self.system.signer.is_some() {
            n.digital = Some(ui.add(bar, plain("pdf.edit.digital"))?);
        }
        n.black = Some(ui.add(bar, plain("pdf.black"))?);
        let tools = [n.highlight, n.note, n.sign, n.digital, n.black];
        for id in tools.into_iter().flatten() {
            ui.set_disabled(id, busy)?;
        }
        Ok(())
    }

    /// The editing's question, if one is open.
    pub(crate) fn build_edit_dialog(&mut self) -> Result<(), UiError> {
        let Some(ask) = self.edit.ask.clone() else {
            return Ok(());
        };
        let root = self.ui.root();
        let dialog = self.ui.add(root, Dialog::new(self.ask_title(&ask)))?;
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
            EditAsk::Signature(_) => (Some("pdf.edit.cancel"), "pdf.edit.digital"),
            EditAsk::Black => (Some("pdf.edit.cancel"), "pdf.black"),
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
        let ok = Button::new(Label::key(ok)).variant(ask.look());
        let ok = *self.nodes.edit.ask.ok.insert(self.ui.add(row, ok)?);
        // Enter alone takes nothing out of the document: "Cancel" has the focus then
        let safe = self.nodes.edit.ask.cancel.filter(|_| ask == EditAsk::Black);
        self.ui.set_default_action(dialog, safe.or(Some(ok)))?;
        self.ui.open_dialog(dialog)?;
        self.ui.focus(focus.or(safe).unwrap_or(ok))
    }

    fn ask_title(&self, ask: &EditAsk) -> Label {
        let marks = &self.doc.marks;
        let named = |name: Option<&String>, key: &str| match name.filter(|n| !n.is_empty()) {
            Some(n) => Label::name(n),
            None => Label::key(key),
        };
        match ask {
            EditAsk::Note { .. } | EditAsk::ShowNote(_) => Label::key("pdf.edit.note"),
            EditAsk::Field(i) => {
                let field = marks.fields.get(*i);
                named(field.map(|f| &f.name), "pdf.edit.field")
            }
            EditAsk::Signature(id) => {
                let field = marks.signatures.iter().find(|s| s.id == *id);
                named(field.map(|s| &s.name), "pdf.sign.field")
            }
            EditAsk::Leave => Label::key("pdf.edit.leave"),
            EditAsk::Black => Label::key("pdf.black.ask"),
        }
    }

    fn dialog_body(&mut self, dialog: NodeId, ask: &EditAsk) -> Result<Option<NodeId>, UiError> {
        let (key, text, most) = match ask {
            EditAsk::Note { .. } => ("pdf.edit.note_text", String::new(), MAX_NOTE),
            EditAsk::Signature(_) => {
                self.ui
                    .add(dialog, wrapped(Label::key("pdf.sign.field_hint")))?;
                ("pdf.sign.name", String::new(), MAX_NAME)
            }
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
            EditAsk::Black => return self.only_asked(dialog, "pdf.black.ask_hint"),
            EditAsk::Leave => return self.only_asked(dialog, "pdf.edit.leave_hint"),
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
            self.edit.leave = Leaving::Stay;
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
                Some(EditAsk::Signature(_)) => self.sign_field(&typed)?,
                Some(EditAsk::Black) => self.black_out()?,
                Some(EditAsk::Leave) => {
                    self.edit.ask = None;
                    self.save_now()?;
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
            let to = std::mem::take(&mut self.edit.leave);
            self.go(to)?;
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
            self.edit.drawn = Drawn::default();
            self.hold_none();
            self.rebuild()?;
        } else if node == n.next {
            self.hold_next()?;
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
        } else if node == n.black {
            self.black_tool()?;
        } else if node == n.undo {
            self.undo_change()?;
        } else if node == n.save {
            self.save()?;
        } else if node == n.done && self.edit.tool == Tool::Black {
            self.edit.ask = Some(EditAsk::Black);
            self.rebuild()?;
        } else if node == n.done {
            self.sign_done()?;
        } else if node == n.discard {
            self.cancel_tool()?;
        } else {
            return self.held_click(node);
        }
        Ok(true)
    }

    /// A press on the page in the note or sign mode, on what is picked, or on a field, a
    /// note or (with the edit bar) another annotation; `true` when it was taken (no text
    /// selection starts).
    pub(crate) fn edit_press(&mut self, pos: Point) -> Result<bool, UiError> {
        if self.edit.tool == Tool::Select {
            if let Some(part) = self.part_at(pos, false) {
                self.hold_grab(pos, part, None);
                return Ok(true);
            }
        }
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
            Tool::Black => self.black_press(page, p),
            Tool::Select => self.select_press(pos, page, p),
        }
    }

    /// A press on a page without a tool.
    fn select_press(&mut self, pos: Point, page: usize, p: (f32, f32)) -> Result<bool, UiError> {
        let inside = |r: &[f32; 4]| p.0 >= r[0] && p.0 <= r[2] && p.1 >= r[1] && p.1 <= r[3];
        let marks = &self.doc.marks;
        let mut fields = marks.fields.iter();
        if let Some(i) = fields.position(|f| f.page == page && inside(&f.rect)) {
            self.field_click(i)?;
            return Ok(true);
        }
        let mut signatures = marks.signatures.iter();
        if let Some(s) = signatures.find(|s| s.page == page && inside(&s.rect)) {
            let id = s.id;
            self.signature_click(id)?;
            return Ok(true);
        }
        let mut notes = marks.notes.iter();
        let note = notes.position(|n| n.page == page && inside(&n.rect));
        if self.edit.bar && self.hold_at(page, p) {
            self.hold_grab(pos, Part::Body, None);
            self.draw()?;
            return Ok(true);
        }
        if let Some(i) = note {
            self.edit.ask = Some(EditAsk::ShowNote(i));
            self.rebuild()?;
            return Ok(true);
        }
        if self.hold_none() {
            self.rebuild()?;
        }
        Ok(false)
    }

    /// The pointer (or finger) moved while drawing.
    pub(crate) fn edit_drag(&mut self, pos: Point) -> Result<bool, UiError> {
        if self.hold_drag(pos)? {
            return Ok(true);
        }
        if self.edit.tool == Tool::Black {
            return self.black_drag(pos);
        }
        if self.edit.tool != Tool::Sign || !self.edit.drawn.busy {
            return Ok(false);
        }
        let Some(page) = self.edit.drawn.ink.last().map(|s| s.0) else {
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
        if self.hold_release()? {
            return Ok(true);
        }
        if self.edit.tool == Tool::Black {
            return self.black_release();
        }
        if self.edit.tool != Tool::Sign {
            return Ok(false);
        }
        let first = self.edit.drawn.busy && self.edit.drawn.ink.len() == 1;
        self.edit.drawn.busy = false;
        if first {
            self.rebuild()?;
        }
        Ok(true)
    }

    /// A finger on the page: where something is drawn it draws (and does not pan), on what is picked it
    /// moves that; elsewhere a tap that did not move opens a field or a note, picks an
    /// annotation or places a note. `true` when it was taken.
    pub(crate) fn edit_touch(&mut self, event: &Event) -> Result<bool, UiError> {
        let sign = matches!(self.edit.tool, Tool::Sign | Tool::Black);
        if let Some(taken) = self.held_touch(event)? {
            return Ok(taken);
        }
        match *event {
            Event::TouchDown { id, pos } => {
                self.edit.tap = Some((id, (pos.x, pos.y)));
                if sign && !self.edit.drawn.busy {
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
                if tap && self.edit_press(pos)? {
                    self.hold_release()?;
                    return Ok(true);
                }
                Ok(false)
            }
            _ => Ok(sign),
        }
    }

    /// A finger that holds what is picked, or takes hold of it; `None`: this is about
    /// something else.
    fn held_touch(&mut self, event: &Event) -> Result<Option<bool>, UiError> {
        let grab = self.edit.held.as_ref().and_then(|h| h.grab);
        let holds = grab.and_then(|g| g.finger);
        match *event {
            // a second finger does nothing meanwhile
            Event::TouchDown { .. } if holds.is_some() => Ok(Some(true)),
            Event::TouchDown { id, pos } if self.edit.tool == Tool::Select => {
                let Some(part) = self.part_at(pos, true) else {
                    return Ok(None);
                };
                self.hold_grab(pos, part, Some(id));
                Ok(Some(true))
            }
            Event::TouchMove { id, pos } if holds == Some(id) => self.hold_drag(pos).map(Some),
            Event::TouchUp { id, .. } if holds == Some(id) => self.hold_release().map(Some),
            Event::TouchCancel { .. } if holds.is_some() => {
                self.hold_cancel()?;
                Ok(Some(true))
            }
            Event::TouchMove { .. } | Event::TouchUp { .. } if holds.is_some() => Ok(Some(true)),
            _ => Ok(None),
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
    pub(crate) fn point_on(&mut self, page: usize, pos: Point) -> Option<(f32, f32)> {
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
