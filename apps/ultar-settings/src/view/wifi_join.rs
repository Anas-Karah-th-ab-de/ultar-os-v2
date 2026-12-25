//! The password dialog of a Wi-Fi network: which network, the password (shown while its
//! button is held), "save and connect automatically", Cancel and Connect. A try that failed
//! shows its reason at the field; when the password was the cause the button says "Type
//! again". The password lives only in the field until the one `net.join` call. A network a
//! scanned code names is asked about here too: with its password in the field, or – an open
//! one – without a field, and then Cancel has the focus.

use super::{k, muted, View};
use crate::action::Act;
use crate::state::State;
use ultar_bus::messages::net::WifiSecurity;
use ultar_netui::wifi::shown_name;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Checkbox, Dialog, InfoBar, Label, TextField, Tone,
};

/// Longest password (64 hex digits).
pub const MAX_PASSWORD: usize = 64;

/// Builds and opens the dialog below `parent` (nothing without a password step).
pub(super) fn open(
    ui: &mut Ui,
    state: &State,
    view: &mut View,
    parent: NodeId,
) -> Result<(), UiError> {
    let Some(j) = state.status.wifi.joining.clone() else {
        return Ok(());
    };
    let name = shown_name(&j.ssid);
    let dialog =
        Dialog::new(k("app.settings.wifi.join.title")).flex(Flex::column().gap(Space::S16));
    let id = ui.add(parent, dialog)?;
    view.dialog = Some(id);
    let open = j.security == WifiSecurity::Open;
    let text = match (open, j.offered) {
        (true, _) => "app.settings.wifi.join.open",
        (false, true) => "app.settings.wifi.join.code",
        (false, false) => "app.settings.wifi.join.text",
    };
    muted(ui, id, Label::key_with(text, &[("name", &name)]))?;
    let reason = j.failed.map(|o| Label::key(super::wifi::join_error_key(o)));
    if open {
        if let Some(reason) = reason {
            ui.add(id, InfoBar::new(Tone::Danger, reason))?;
        }
    } else {
        let field = TextField::password(k("app.settings.wifi.join.password"))
            .labelled()
            .max_len(MAX_PASSWORD);
        let field = ui.add(id, field)?;
        view.page.add(field, Act::DialogField(0));
        view.dialog_fields.push(field);
        ui.set_error(field, reason)?;
    }
    let remember = Checkbox::new(k("app.settings.wifi.join.remember"), j.remember)
        .sublabel(k("app.settings.wifi.join.remember.sub"));
    let remember = ui.add(id, remember)?;
    view.page.add(remember, Act::WifiRemember);
    let row = ui.add(id, Flex::row().gap(Space::S8).main(MainAlign::End).wrap())?;
    let cancel = ui.add(row, Button::new(k("app.settings.cancel")))?;
    view.page.add(cancel, Act::DialogCancel);
    let ok = if j.type_again() {
        "app.settings.wifi.join.again"
    } else {
        "app.settings.wifi.connect"
    };
    let ok = ui.add(row, Button::new(k(ok)).variant(ButtonVariant::Primary))?;
    view.page.add(ok, Act::DialogOk);
    // a join that runs (it takes seconds) shows on the button; the dialog stays usable
    ui.set_loading(ok, j.busy)?;
    ui.set_default_action(id, Some(ok))?;
    ui.set_cancel_action(id, Some(cancel))?;
    ui.open_dialog(id)?;
    ui.focus(view.dialog_fields.first().copied().unwrap_or(cancel))
}
