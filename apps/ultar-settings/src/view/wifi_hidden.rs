//! The dialog of a hidden network (a network that does not send its name): the name, the
//! security (WPA2, WPA3 or none), the password, "save and connect automatically", Cancel and
//! Connect. What is missing or failed is said at its field; the typed texts stay. The
//! password lives only in its field until the one `net.join_hidden` call.

use super::wifi::security_key;
use super::wifi_join::MAX_PASSWORD;
use super::{k, muted, View};
use crate::action::Act;
use crate::state::State;
use ultar_netui::wifi::MAX_SSID;
use ultar_netui::HIDDEN_SECURITY;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Checkbox, Dialog, Label, Select, TextDirection, TextField,
};

/// Builds and opens the dialog below `parent` (nothing without a hidden-network step).
pub(super) fn open(
    ui: &mut Ui,
    state: &State,
    view: &mut View,
    parent: NodeId,
) -> Result<(), UiError> {
    let Some(j) = state.status.wifi.joining.clone().filter(|j| j.hidden) else {
        return Ok(());
    };
    let dialog = Dialog::new(k("app.settings.wifi.hidden")).flex(Flex::column().gap(Space::S16));
    let id = ui.add(parent, dialog)?;
    view.dialog = Some(id);
    muted(ui, id, k("app.settings.wifi.hidden.text"))?;
    let name = TextField::new(k("app.settings.wifi.hidden.name"))
        .direction(TextDirection::Ltr)
        .labelled()
        .max_len(MAX_SSID)
        .text(&j.ssid);
    let name = ui.add(id, name)?;
    view.page.add(name, Act::DialogField(0));
    view.dialog_fields.push(name);
    let names = HIDDEN_SECURITY
        .iter()
        .map(|s| k(security_key(*s)))
        .collect();
    let chosen = HIDDEN_SECURITY
        .iter()
        .position(|s| *s == j.security)
        .unwrap_or(0);
    let select = Select::new(k("app.settings.wifi.security"), names).selected(chosen);
    let select = ui.add(id, select)?;
    view.page.add(select, Act::WifiHiddenSecurity);
    let password = TextField::password(k("app.settings.wifi.join.password"))
        .labelled()
        .max_len(MAX_PASSWORD);
    let password = ui.add(id, password)?;
    view.page.add(password, Act::DialogField(1));
    view.dialog_fields.push(password);
    let at = usize::from(j.type_again());
    let reason = j.failed.map(|o| Label::key(super::wifi::join_error_key(o)));
    ui.set_error(view.dialog_fields[at], reason)?;
    let remember = Checkbox::new(k("app.settings.wifi.join.remember"), j.remember)
        .sublabel(k("app.settings.wifi.join.remember.sub"));
    let remember = ui.add(id, remember)?;
    view.page.add(remember, Act::WifiRemember);
    let row = ui.add(id, Flex::row().gap(Space::S8).main(MainAlign::End).wrap())?;
    let cancel = ui.add(row, Button::new(k("app.settings.cancel")))?;
    view.page.add(cancel, Act::DialogCancel);
    let ok = Button::new(k("app.settings.wifi.connect")).variant(ButtonVariant::Primary);
    let ok = ui.add(row, ok)?;
    view.page.add(ok, Act::DialogOk);
    ui.set_loading(ok, j.busy)?;
    ui.set_default_action(id, Some(ok))?;
    ui.set_cancel_action(id, Some(cancel))?;
    ui.open_dialog(id)?;
    ui.focus(name)
}
