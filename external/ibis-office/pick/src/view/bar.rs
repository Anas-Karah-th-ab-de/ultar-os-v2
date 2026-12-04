//! The bar under the folder: for `save` the name field and the format, then "Cancel" and
//! the main button; and the question about a file that is already there.

use super::Built;
use crate::action::Target;
use crate::args::Mode;
use crate::state::State;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, Dialog, Label, Select, Text, TextField,
};

/// The bar.
pub fn build(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let flex = Flex::column()
        .padding(Padding::all(Space::S12))
        .gap(Space::S12);
    let bar = ui.add(main, Card::bar(BarEdge::Top).flex(flex))?;
    if let (Mode::Save(save), Some(_)) = (&s.request.mode, &s.folder) {
        let flex = if compact {
            Flex::column().gap(Space::S8)
        } else {
            Flex::row().gap(Space::S12).cross(CrossAlign::End)
        };
        let row = ui.add(bar, flex)?;
        let field = TextField::new(Label::key("office-pick.name"))
            .text(&s.naming.name)
            .labelled();
        let grow = if compact {
            Sizing::AUTO
        } else {
            Sizing::grow(1)
        };
        let field = ui.add_sized(row, field, grow)?;
        b.name = Some(b.mark(field, Target::Name));
        // one format is no choice
        if save.formats.len() > 1 {
            let options = save.formats.iter().map(|f| Label::data(&f.label)).collect();
            let select =
                Select::new(Label::key("office-pick.format"), options).selected(s.naming.format);
            let id = ui.add(row, select)?;
            b.mark(id, Target::Format);
        }
    }
    let row = ui.add(bar, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    let cancel = ui.add(row, Button::new(Label::key("office-pick.cancel")))?;
    b.mark(cancel, Target::Cancel);
    let primary =
        Button::new(Label::key(crate::update::primary_key(s))).variant(ButtonVariant::Primary);
    let primary = ui.add(row, primary)?;
    b.primary = Some(b.mark(primary, Target::Primary));
    Ok(())
}

/// "Replace?": asked before the path of an existing file is handed out. Escape and the
/// focus are on "Keep".
pub fn replace(ui: &mut Ui, b: &mut Built, s: &State) -> Result<(), UiError> {
    let Some(name) = &s.naming.replace else {
        return Ok(());
    };
    let root = ui.root();
    let title = Label::key_with("office-pick.replace.title", &[("name", name)]);
    let id = ui.add(root, Dialog::new(title).alert())?;
    b.dialog = Some(id);
    let message = Text::new(Label::key("office-pick.replace.message")).color(ColorRole::TextMuted);
    ui.add(id, message)?;
    let row = ui.add(id, Flex::row().gap(Space::S8).main(MainAlign::End))?;
    let keep = ui.add(row, Button::new(Label::key("office-pick.replace.keep")))?;
    b.mark(keep, Target::Keep);
    let yes = Button::new(Label::key("office-pick.replace.yes")).variant(ButtonVariant::Danger);
    let yes = ui.add(row, yes)?;
    b.mark(yes, Target::Replace);
    ui.set_cancel_action(id, Some(keep))?;
    ui.open_dialog(id)?;
    ui.focus(keep)
}
