//! The networks an app may use (draft board *SettingsAppNetworks*, OFFEN-PLAN 8.2b, 3.18 "only the home
//! network"), beside its network permission on the Apps page: every one, only those without a data
//! limit, only chosen ones, none. Offered where the kernel holds apps to it.

use super::{k, muted, View};
use crate::action::{Act, NetAct};
use crate::service::system::AppEntry;
use crate::state::State;
use ultar_bus::messages::net::AppNetworks;
use ultar_ui::layout::{Flex, MainAlign};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Checkbox, Dialog, Label, Select};

/// The permission the choice belongs to.
pub const PERMISSION: &str = "network";
/// Place of "only chosen ones" among the options.
pub const ONLY: usize = 2;

const OPTIONS: [&str; 4] = [
    "app.settings.apps.networks.any",
    "app.settings.apps.networks.unmetered",
    "app.settings.apps.networks.only",
    "app.settings.apps.networks.blocked",
];

/// What the app may use, when its row offers the choice: the network is granted and the
/// kernel holds it to a rule.
pub(super) fn offered(
    state: &State,
    app: &AppEntry,
    permission: &(String, bool),
) -> Option<AppNetworks> {
    let network = permission.0 == PERMISSION && permission.1;
    state.status.lines.more.of_app(&app.id).filter(|_| network)
}

/// The choice for app `n`.
pub(super) fn select(networks: &AppNetworks, app_name: &str) -> Select {
    let chosen = match networks {
        AppNetworks::Any => 0,
        AppNetworks::Unmetered => 1,
        AppNetworks::Only(_) => ONLY,
        AppNetworks::Blocked => 3,
    };
    let name = Label::key_with("app.settings.apps.networks.name", &[("app", app_name)]);
    let options = OPTIONS.iter().map(|o| k(o)).collect();
    Select::new(name, options).selected(chosen).fit()
}

/// The line under the app's name while only chosen networks are allowed.
pub(super) fn line(networks: &AppNetworks, tr: &ultar_i18n::Translator) -> Option<Label> {
    let AppNetworks::Only(list) = networks else {
        return None;
    };
    let names: Vec<String> = list
        .iter()
        .map(|n| super::net_rules::name(n).resolve(tr).into_owned())
        .collect();
    let names = names.join(" · ");
    Some(Label::key_with(
        "app.settings.apps.networks.line",
        &[("names", &names)],
    ))
}

/// Builds and opens the dialog "only these networks" of app `n`.
pub(super) fn open(
    ui: &mut Ui,
    state: &State,
    view: &mut View,
    parent: NodeId,
    n: usize,
) -> Result<(), UiError> {
    let Some(app) = state.more.apps.get(n) else {
        return Ok(());
    };
    let app = super::names::app_text(ui.translator(), &app.id);
    let title = Label::key_with("app.settings.apps.networks.title", &[("app", &app)]);
    let dialog = Dialog::new(title).flex(Flex::column().gap(Space::S16));
    let id = ui.add(parent, dialog)?;
    view.dialog = Some(id);
    muted(ui, id, k("app.settings.apps.networks.text"))?;
    let picked = &state.status.lines.more.picked;
    for (i, network) in super::net_rules::networks(state).iter().enumerate() {
        let name = super::net_rules::name(network);
        let tick = ui.add(id, Checkbox::new(name, picked.contains(network)))?;
        view.page.add(tick, Act::Net(NetAct::AppPick(i)));
    }
    if let Some(error) = state.dialog.as_ref().and_then(|d| d.error.as_ref()) {
        let label = crate::i18n::label(error, ui.translator());
        let bar = ultar_ui::widgets::InfoBar::new(ultar_ui::widgets::Tone::Danger, label);
        ui.add(id, bar)?;
    }
    let row = ui.add(id, Flex::row().gap(Space::S8).main(MainAlign::End).wrap())?;
    let cancel = ui.add(row, Button::new(k("app.settings.cancel")))?;
    view.page.add(cancel, Act::DialogCancel);
    let save = Button::new(k("app.settings.net.save")).variant(ButtonVariant::Primary);
    let ok = ui.add(row, save)?;
    view.page.add(ok, Act::DialogOk);
    ui.set_default_action(id, Some(ok))?;
    ui.set_cancel_action(id, Some(cancel))?;
    ui.open_dialog(id)
}
