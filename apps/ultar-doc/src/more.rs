//! "More": the commands the tool bar of a narrow window does not show, as a dialog. On a phone
//! they are taller than the window: then they scroll between the title and "Close".

use crate::app::App;
use crate::commands::{self, Class};
use crate::dialogs::Pick;
use ultar_ui::layout::{Flex, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Scroll};

/// Distance of a dialog from the window's edges, and of its content from its own.
const MARGIN: f32 = Space::S24.points();

impl App {
    /// The height left for the commands of "More" when the dialog is taller than the window
    /// (a phone): without it the last ones and "Close" would be out of reach.
    pub(crate) fn low_window(&mut self) -> Option<f32> {
        self.ui.layout();
        let rows = self.ui.rect(self.nodes.rows?)?;
        let last = self.ui.rect(self.nodes.cancel?)?;
        let over = last.y + last.h + MARGIN - (self.ui.size().h - MARGIN);
        (over > 0.0).then_some((rows.h - over).max(MARGIN))
    }

    /// The commands; `high`: the height left for them in a low window.
    pub(crate) fn more_body(&mut self, dialog: NodeId, high: Option<f32>) -> Result<(), UiError> {
        let sizing = high.map_or(Sizing::AUTO, |h| Sizing::AUTO.with_height(h));
        let rows = Scroll::new().name(Label::key("doc.more"));
        let rows = self.ui.add_sized(dialog, rows, sizing)?;
        self.nodes.rows = Some(rows);
        let row = self.ui.add(rows, Flex::row().gap(Space::S8).wrap())?;
        let more = commands::more(Class::of(self.ui.size().w));
        for cmd in self.offered(more) {
            let id = self.ui.add(
                row,
                Button::new(Label::key(commands::key(cmd))).variant(ButtonVariant::Plain),
            )?;
            self.nodes.picks.push((id, Pick::Command(cmd)));
        }
        Ok(())
    }
}
