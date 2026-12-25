//! Filling in the fields of a form: a click on a field ticks it, chooses it or asks for its
//! text; the new value is drawn into the field's box with the system's fonts.

use crate::app::App;
use crate::edit::{EditAsk, MAX_FIELD};
use ultar_office::pdfedit::{Change, FieldKind, FormField};
use ultar_ui::text::TextEngine;
use ultar_ui::ui::UiError;

impl App {
    /// A click on a field: a check box or radio button changes at once, a text field asks for
    /// its text, a list for its choice.
    pub(crate) fn field_click(&mut self, i: usize) -> Result<(), UiError> {
        let Some(f) = self.doc.marks.fields.get(i) else {
            return Ok(());
        };
        if f.read_only {
            self.edit.status = Some("pdf.edit.read_only");
            return self.rebuild();
        }
        match f.kind {
            FieldKind::Check => {
                let change = Change::Check {
                    field: f.id,
                    on: !f.on,
                };
                let page = f.page;
                self.commit(vec![change], Some(page));
                self.rebuild()
            }
            FieldKind::Radio => {
                if !f.on {
                    let (change, page) = (Change::Radio { field: f.id }, f.page);
                    self.commit(vec![change], Some(page));
                }
                self.rebuild()
            }
            FieldKind::Choice if f.options.is_empty() => Ok(()),
            FieldKind::Text | FieldKind::Choice => {
                self.edit.ask = Some(EditAsk::Field(i));
                self.rebuild()
            }
        }
    }

    /// The text field's new value.
    pub(crate) fn set_field(&mut self, text: &str) -> Result<(), UiError> {
        let Some(EditAsk::Field(i)) = self.edit.ask.take() else {
            return self.rebuild();
        };
        let Some(f) = self.doc.marks.fields.get(i).cloned() else {
            return self.rebuild();
        };
        let most = f.max_len.unwrap_or(MAX_FIELD).min(MAX_FIELD);
        let mut value: String = text.chars().take(most).collect();
        if !f.multiline {
            value = value.replace(['\n', '\r'], " ");
        }
        self.write_field(&f, value.clone(), &value);
        self.rebuild()
    }

    /// The option chosen in a list.
    pub(crate) fn choose_option(&mut self, option: usize) -> Result<(), UiError> {
        if let Some(EditAsk::Field(i)) = self.edit.ask.take() {
            if let Some(f) = self.doc.marks.fields.get(i).cloned() {
                if let Some(o) = f.options.get(option) {
                    self.write_field(&f, o.value.clone(), &o.shown);
                }
            }
        }
        self.rebuild()
    }

    /// The text engine that draws into fields, made when it is first needed.
    pub(crate) fn field_engine(&mut self) -> Option<&mut TextEngine> {
        if self.edit.engine.is_none() {
            self.edit.engine = TextEngine::new().ok();
        }
        self.edit.engine.as_mut()
    }

    /// Writes `value` into field `f`, drawn as `shown` (nothing when it is the same).
    fn write_field(&mut self, f: &FormField, value: String, shown: &str) {
        if value != f.value {
            let look = match self.field_engine() {
                Some(engine) => crate::look::look(engine, shown, f.size, f.multiline),
                None => Vec::new(),
            };
            let change = Change::Text {
                field: f.id,
                value,
                look,
            };
            self.commit(vec![change], Some(f.page));
        }
    }
}
