//! The dialog of a fixed IPv4 address for one wired interface: address, prefix length,
//! router, two name servers – filled with what the interface has now. Save sends it on
//! trial: the network service takes it back after 15 s unless "Keep" is pressed on the page.

use super::{k, muted, View};
use crate::action::Act;
use crate::state::State;
use ultar_netui::ipv4::IPV4_FIELDS;
use ultar_netui::{Ipv4Field, Ipv4Form};
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Dialog, Label, TextDirection, TextField};

/// Longest text of a field (`255.255.255.255`).
const MAX_ADDRESS: usize = 15;

fn field_key(f: Ipv4Field) -> &'static str {
    match f {
        Ipv4Field::Address => "app.settings.net.ipv4.address",
        Ipv4Field::Prefix => "app.settings.net.ipv4.prefix",
        Ipv4Field::Router => "app.settings.net.ipv4.router",
        Ipv4Field::Dns1 => "app.settings.net.ipv4.dns1",
        Ipv4Field::Dns2 => "app.settings.net.ipv4.dns2",
    }
}

/// Builds and opens the dialog of wired interface `n` below `parent`.
pub(super) fn open(
    ui: &mut Ui,
    state: &State,
    view: &mut View,
    parent: NodeId,
    n: usize,
) -> Result<(), UiError> {
    let Some(link) = state.status.net.as_ref().and_then(|s| s.ethernet.get(n)) else {
        return Ok(());
    };
    let form = Ipv4Form::of(link);
    let dialog = Dialog::new(k("app.settings.net.ipv4.title")).flex(Flex::column().gap(Space::S16));
    let id = ui.add(parent, dialog)?;
    view.dialog = Some(id);
    let text = Label::key_with("app.settings.net.ipv4.text", &[("name", &link.name)]);
    muted(ui, id, text)?;
    for (i, (f, value)) in IPV4_FIELDS.iter().zip(&form.texts).enumerate() {
        let field = TextField::new(k(field_key(*f)))
            .direction(TextDirection::Ltr)
            .labelled()
            .max_len(MAX_ADDRESS)
            .text(value);
        let field = ui.add(id, field)?;
        view.page.add(field, Act::DialogField(i));
        view.dialog_fields.push(field);
    }
    let row = ui.add(id, Flex::row().gap(Space::S8).main(MainAlign::End).wrap())?;
    let cancel = ui.add(row, Button::new(k("app.settings.cancel")))?;
    view.page.add(cancel, Act::DialogCancel);
    let save = Button::new(k("app.settings.net.ipv4.save")).variant(ButtonVariant::Primary);
    let ok = ui.add(row, save)?;
    view.page.add(ok, Act::DialogOk);
    ui.set_default_action(id, Some(ok))?;
    ui.set_cancel_action(id, Some(cancel))?;
    ui.open_dialog(id)?;
    match view.dialog_fields.first() {
        Some(f) => ui.focus(*f),
        None => Ok(()),
    }
}
