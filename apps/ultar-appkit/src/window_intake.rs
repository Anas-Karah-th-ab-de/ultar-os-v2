//! What comes in from outside, in the window: the question about a sheet's rows, and the camera
//! while it reads a code.

use super::{Built, Cx};
use crate::incoming::Incoming;
use crate::run::{Act, Bring};
use crate::scan::Shot;
use ultar_ui::layout::{Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Dialog, Label, PixelArea, Text};

/// Most line numbers of rows that do not fit named in the question.
const LINES: usize = 8;

/// What the sheet brings, line by line.
fn said(new: &Incoming) -> Vec<Label> {
    let count = |key: &str, n: usize| Label::key_count(key, "count", n as i64);
    let mut lines = vec![match new.rows.len() {
        0 => Label::key("appkit.run.import.none"),
        n => count("appkit.run.import.new", n),
    }];
    if new.known > 0 {
        lines.push(count("appkit.run.import.known", new.known));
    }
    if !new.unfit.is_empty() {
        let first = new.unfit.iter().take(LINES).map(usize::to_string);
        let mut names = first.collect::<Vec<_>>().join(", ");
        if new.unfit.len() > LINES {
            names.push_str(", …");
        }
        let unfit = [("lines", names.as_str())];
        lines.push(Label::key_with("appkit.run.import.unfit", &unfit));
    }
    if !new.unused.is_empty() {
        let names = new.unused.join(", ");
        let unused = [("columns", names.as_str())];
        lines.push(Label::key_with("appkit.run.import.unused", &unused));
    }
    if new.over > 0 {
        lines.push(count("appkit.run.import.over", new.over));
    }
    lines
}

impl Cx<'_> {
    /// What the sheet brings, and the question whether it is added.
    pub(super) fn incoming(&mut self, new: &Incoming) -> Result<(), UiError> {
        let root = self.ui.root();
        let title = Label::key("appkit.run.import.title");
        let dialog = self.ui.add(root, Dialog::new(title))?;
        self.ui.add(dialog, Text::new(Label::data(&new.file)))?;
        let long = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        for line in said(new) {
            let line = Text::new(line).spec(long).color(ColorRole::TextMuted);
            self.ui.add(dialog, line)?;
        }
        let row = Flex::row().gap(Space::S8).main(MainAlign::End).wrap();
        let row = self.ui.add(dialog, row)?;
        // nothing new: there is only something to read, no question
        let nothing = new.rows.is_empty();
        let leave = match nothing {
            true => Label::key("appkit.run.import.close"),
            false => Label::key("appkit.run.import.leave"),
        };
        let leave = self.button(row, leave, Act::Bring(Bring::Leave), nothing)?;
        let mut meant = leave;
        if !nothing {
            let take = Label::key("appkit.run.import.take");
            meant = self.button(row, take, Act::Bring(Bring::Take), true)?;
        }
        self.ui.set_default_action(dialog, Some(meant))?;
        self.ui.set_cancel_action(dialog, Some(leave))?;
        self.ui.open_dialog(dialog)
    }

    /// The camera instead of the screen's parts: its picture, what to do, and the way back.
    pub(super) fn camera(&mut self) -> Result<(), UiError> {
        let root = self.ui.root();
        let long = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        let hold = Text::new(Label::key("appkit.run.scan.hold")).spec(long);
        self.ui.add(root, hold)?;
        let area = PixelArea::new(Label::key("appkit.run.scan.picture"));
        self.built.picture = Some(self.ui.add_sized(root, area, Sizing::grow(1))?);
        let row = Flex::row().gap(Space::S8).main(MainAlign::End);
        let row = self.ui.add(root, row)?;
        let stop = Label::key("appkit.run.scan.stop");
        self.button(row, stop, Act::Bring(Bring::EndScan), true)?;
        Ok(())
    }
}

/// Shows the camera's picture where the window has a place for it.
pub fn show(ui: &mut Ui, built: &Built, shot: &Shot) -> Result<(), UiError> {
    let Some(node) = built.picture else {
        return Ok(());
    };
    let Some(area) = pixels(ui, node) else {
        return Ok(());
    };
    let ground = ui.env().palette().get(ColorRole::Ground);
    match shot.canvas(area, ground) {
        Some(canvas) => ui.set_picture(node, canvas),
        None => Ok(()),
    }
}

/// The size of `node` in pixels of the screen.
fn pixels(ui: &mut Ui, node: NodeId) -> Option<(u32, u32)> {
    ui.layout();
    let rect = ui.rect(node)?;
    let scale = ui.env().scale;
    let (w, h) = ((rect.w * scale).round(), (rect.h * scale).round());
    (w >= 1.0 && h >= 1.0).then_some((w as u32, h as u32))
}
