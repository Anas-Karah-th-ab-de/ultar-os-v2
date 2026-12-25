//! "More": the commands the tool bar of a narrow window does not show, as a dialog. On a phone
//! they are taller than the window: then they scroll between the title and "Close".

use crate::app::App;
use crate::commands::{self, Class};
use crate::dialogs::Pick;
use ultar_ui::layout::Flex;
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, Scroll};

impl App {
    pub(crate) fn more_body(&mut self, dialog: NodeId) -> Result<(), UiError> {
        // (a dialog is never taller than its window: what scrolls in it gives way)
        let rows = Scroll::new().name(Label::key("doc.more"));
        let rows = self.ui.add(dialog, rows)?;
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
