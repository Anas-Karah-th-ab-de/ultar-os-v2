//! "Scan text" (OFFEN-PLAN 5.2b): the text in the selected picture, read by the text recognition
//! service on this device. The dialog is the card every app shows ([`ultar_textscan::Card`]): one
//! line, all of them or a table for the clipboard.

use super::App;
use crate::action::Target;
use crate::fs::pictures::Pictures;
use crate::fs::Loc;
use crate::model::Dialog;
use std::sync::Arc;
use ultar_textscan::card::Press;
use ultar_textscan::{Asked, Card, Reader, Scan, Shot};
use ultar_ui::event::Action;
use ultar_ui::ui::UiError;

/// The longer edge a picture is read at (pixels): the small print of a photographed page is still
/// clear, and the service takes no more anyway.
const EDGE: u32 = 2400;
/// The list of lines is at most so much of the window, and never lower than [`LOW`].
const PART: f32 = 0.45;
const LOW: f32 = 96.0;

/// The text in a picture, and what of it was copied.
#[derive(Default)]
pub(crate) struct PictureText {
    card: Card,
    /// For the clipboard, until the window takes it.
    copied: Vec<String>,
}

impl App {
    /// Who reads the text in pictures (`None`: nobody does on this device).
    pub fn set_text_reader(&mut self, reader: Option<Arc<Reader>>) {
        let scan = Scan::default();
        let scan = if self.inline_work {
            scan.at_once()
        } else {
            scan
        };
        let mut card = Card::new(scan);
        card.set_reader(reader);
        self.between.text.card = card;
    }

    /// The dialog opens, and the picture `loc` is read beside it.
    pub(crate) fn scan_text(&mut self, loc: Loc) {
        let (fs, from) = (Arc::clone(&self.fs), loc.clone());
        self.between.text.card.start(move || {
            let p = Pictures::default().at(&fs, &from, EDGE).ok()?;
            let shot = Shot::from_rgba(p.width, p.height, &p.rgba);
            Some(shot.of_file(from.name().unwrap_or_default()))
        });
        self.state.dialog = Some(Dialog::Text(loc));
    }

    /// Fills the dialog with the text, or puts the text away when another one (or none) is open.
    pub(crate) fn build_text(&mut self) -> Result<(), UiError> {
        let text = matches!(self.state.dialog, Some(Dialog::Text(_)));
        let Some(dialog) = self.built.dialog.filter(|_| text) else {
            self.between.text.card.stop();
            return Ok(());
        };
        let high = (self.ui.size().h * PART).max(LOW);
        let card = &mut self.between.text.card;
        let enter = card.build(&mut self.ui, dialog, high)?;
        let close = card.node(Press::Close);
        if let Some(close) = close {
            self.built.mark(close, Target::DialogCancel);
        }
        self.ui.set_default_action(dialog, Some(enter))?;
        self.ui.set_cancel_action(dialog, close)?;
        self.ui.open_dialog(dialog)
    }

    /// Does what is asked for with the text shown (its "Close" is that of every dialog): the other
    /// actions, and whether the window is built again.
    pub(crate) fn text_actions(
        &mut self,
        actions: Vec<Action>,
    ) -> Result<(Vec<Action>, bool), UiError> {
        let Some(Dialog::Text(loc)) = self.state.dialog.clone() else {
            return Ok((actions, false));
        };
        let (mut others, mut again) = (Vec::new(), false);
        for action in actions {
            match self.between.text.card.pressed(&mut self.ui, &action)? {
                Some(Asked::Copy(text)) => self.between.text.copied.push(text),
                Some(Asked::Again) => {
                    self.scan_text(loc.clone());
                    again = true;
                }
                Some(Asked::Close) | None => others.push(action),
            }
        }
        Ok((others, again))
    }

    /// Whether the answer came: the dialog says something else now.
    pub(crate) fn poll_text(&mut self) -> bool {
        self.between.text.card.poll()
    }

    /// Text for the clipboard, once.
    pub fn take_copied(&mut self) -> Vec<String> {
        std::mem::take(&mut self.between.text.copied)
    }
}
