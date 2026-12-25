//! What a save here would lose of the opened file (OFFEN-PLAN 9.14): a view of its own, shown
//! once when the workbook opens – before anything is written – and again from the bar while it
//! holds. Content and look stand apart, then what stays, the original among it.

use crate::app::SheetApp;
use crate::file;
use ultar_ui::layout::{Flex, MainAlign, Padding};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Badge, Button, ButtonVariant, Dialog, Label, Scroll, Text, Tone};

/// The parts that carry content; every other one is about how the workbook looks or is ordered.
const CONTENT: [&str; 13] = [
    "charts",
    "pictures",
    "comments",
    "macros",
    "pivot_tables",
    "tables",
    "objects",
    "other_files",
    "validation",
    "links",
    "protection",
    "array_formulas",
    "names",
];

impl SheetApp {
    /// Says once, when a workbook is opened, what a save here would lose.
    pub(crate) fn warn_lossy(&mut self) {
        if !self.core.book.lossy.is_empty() {
            self.ask = Some(crate::ask::Ask::Lossy);
        }
    }

    /// Builds the view over the window; in a low one its middle scrolls.
    pub(crate) fn show_losses(&mut self) -> Result<(), UiError> {
        let name = self.core.book.name();
        let name = name.unwrap_or_else(|| self.t("sheet.untitled"));
        let root = self.ui.root();
        let title = Label::key("sheet.lossy.title");
        let dialog = self.ui.add(root, Dialog::new(title))?;
        // (the bar of what scrolls stands beside it, not on it)
        let beside = Padding {
            end: Some(Space::S12),
            ..Padding::NONE
        };
        let rows = Flex::column().gap(Space::S16).padding(beside);
        let body = self.ui.add(dialog, Scroll::new().flex(rows))?;
        let intro = Label::key_seen("sheet.lossy.intro", &[("name", &name)]);
        self.ui.add(body, muted(intro))?;
        let lossy = self.core.book.lossy.iter().copied();
        let (content, look): (Vec<_>, Vec<_>) = lossy.partition(|k| CONTENT.contains(k));
        self.lost_group(body, "sheet.lossy.content", &content)?;
        self.lost_group(body, "sheet.lossy.look", &look)?;
        self.what_stays(body, &name)?;
        let row = self.ui.add(dialog, Flex::row().main(MainAlign::End))?;
        let ok = Button::new(Label::key("sheet.lossy.ok")).variant(ButtonVariant::Primary);
        let ok = self.ui.add(row, ok)?;
        self.nodes.dialog_ok = Some(ok);
        self.ui.set_default_action(dialog, Some(ok))?;
        self.ui.set_cancel_action(dialog, Some(ok))?;
        self.ui.open_dialog(dialog)
    }

    /// The parts of one group, each in its frame, under their heading.
    fn lost_group(&mut self, body: NodeId, title: &str, parts: &[&str]) -> Result<(), UiError> {
        if parts.is_empty() {
            return Ok(());
        }
        let group = self.heading(body, title)?;
        let row = self.ui.add(group, Flex::row().wrap().gap(Space::S8))?;
        for part in parts {
            let label = Label::key(format!("sheet.lossy.{part}"));
            self.ui.add(row, Badge::new(label).tone(Tone::Warning))?;
        }
        Ok(())
    }

    /// What a save keeps, and where the original is.
    fn what_stays(&mut self, body: NodeId, name: &str) -> Result<(), UiError> {
        let group = self.heading(body, "sheet.lossy.stays")?;
        self.ui
            .add(group, muted(Label::key("sheet.lossy.stays.cells")))?;
        let original = if self.core.book.needs_new_file() {
            Label::key("sheet.lossy.stays.file")
        } else {
            let copy = file::original_of(std::path::Path::new(name));
            let copy = copy.to_string_lossy();
            Label::key_seen("sheet.lossy.stays.copy", &[("copy", &copy)])
        };
        self.ui.add(group, muted(original))?;
        Ok(())
    }

    fn heading(&mut self, body: NodeId, title: &str) -> Result<NodeId, UiError> {
        let group = self.ui.add(body, Flex::column().gap(Space::S8))?;
        let bold = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
        self.ui
            .add(group, Text::new(Label::key(title)).spec(bold))?;
        Ok(group)
    }
}

fn muted(label: Label) -> Text {
    let long = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
    Text::new(label).color(ColorRole::TextMuted).spec(long)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_office::xlsx::FEATURES;

    #[test]
    fn every_group_names_parts_there_are() {
        assert!(CONTENT.iter().all(|k| FEATURES.contains(k)), "{CONTENT:?}");
        let look: Vec<_> = FEATURES.iter().filter(|k| !CONTENT.contains(k)).collect();
        let named = [
            "merged_cells",
            "conditional",
            "filter",
            "hidden",
            "outline",
            "rich_text",
            "borders",
            "fonts",
            "print_setup",
        ];
        assert_eq!(look, named.iter().collect::<Vec<_>>());
    }
}
