//! What each click does (docs/referenz/CLICKS.md): action → state change + service calls. No
//! drawing here; the [`Outcome`] tells the app what to rebuild.

mod about;
mod account;
mod app_test;
pub mod back;
mod bluetooth;
mod cloud;
mod developer;
mod display;
mod drivers;
mod find;
mod fix;
mod flows;
mod foreign;
mod home;
mod memory;
mod mesh;
pub(crate) mod models;
mod more;
pub mod net;
pub mod net_sign_in;
pub mod net_vpn;
mod network;
pub mod network_ipv6;
pub mod network_share;
mod notify_app;
pub mod pages;
mod panel;
pub mod security;
mod sound;
pub mod users;
pub(crate) mod voice;
mod wifi;

pub use drivers::offered as offered_drivers;
pub use find::{starts_search, tick as tick_highlight, SUGGESTIONS as SEARCH_SUGGESTIONS};

use crate::action::Act;
use crate::areas::{PageKind, AREAS};
use crate::service::{PortError, Ports};
use crate::state::{DialogPurpose, DialogState, State, SubPage};
use crate::view::View;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::Text;
use ultar_ui::event::ActionKind;
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::Tone;

/// What the view must do after an action.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    /// Rebuild the whole window (compact list ↔ page).
    pub rebuild_all: bool,
    /// Rebuild the content pane.
    pub rebuild: bool,
    /// Rebuild the navigation list.
    pub nav: bool,
    /// Open (or close) the dialog of `state.dialog`.
    pub dialog: bool,
    /// A short message.
    pub toast: Option<(Tone, Text)>,
}

impl Outcome {
    fn rebuild() -> Outcome {
        Outcome {
            rebuild: true,
            ..Outcome::default()
        }
    }

    fn toast(tone: Tone, key: &str) -> Outcome {
        Outcome {
            toast: Some((tone, Text::key(key))),
            ..Outcome::default()
        }
    }

    fn error(error: &PortError) -> Outcome {
        Outcome {
            toast: Some((Tone::Danger, error.text())),
            ..Outcome::default()
        }
    }

    fn dialog() -> Outcome {
        Outcome {
            dialog: true,
            ..Outcome::default()
        }
    }
}

/// Everything an action may touch.
pub struct Ctl<'a> {
    /// State.
    pub state: &'a mut State,
    /// Services.
    pub ports: &'a mut Ports,
    /// The widget tree (read values, update in place).
    pub ui: &'a mut Ui,
    /// Handles of the tree.
    pub view: &'a View,
}

/// Loads everything the open page shows.
pub fn load_page(state: &mut State, ports: &mut Ports) {
    if state.page() == crate::areas::PageKind::About {
        state.more.release = ports.os_release.as_deref().and_then(read_release);
        state.more.identity = ports.devices.identity();
    }
    load_panels(state, ports);
    match state.page() {
        PageKind::Display => display::load(state, ports),
        PageKind::Drivers => drivers::load(state, ports),
        PageKind::Account => account::load(state, ports),
        PageKind::Mesh => mesh::open(state, ports),
        PageKind::Foreign => foreign::load(state, ports),
        PageKind::Status(kind) => {
            // a page opened asks for fresh lists (networks, Bluetooth devices)
            state.status.wifi.networks = None;
            state.status.bt_devices.1 = None;
            load_status(state, ports, kind);
            match kind {
                crate::areas::StatusKind::Wifi => wifi::load_known(state, ports),
                crate::areas::StatusKind::Sound => sound::load(state, ports),
                crate::areas::StatusKind::Network => {
                    network::load_trial(state, ports);
                    network_ipv6::load(state, ports);
                    wifi::load_known(state, ports);
                    net::load(state, ports);
                    state.status.lines.hotspot_password = None;
                    network_share::load(state, ports);
                }
                _ => {}
            }
        }
        PageKind::Panel(id) => {
            more::load(state, ports, id);
            if id == cloud::PANEL {
                cloud::load(state, ports);
                voice::load(state, ports);
                models::load(state, ports);
                flows::load(state, ports);
                memory::load(state, ports);
            }
        }
        PageKind::Home => home::load(state, ports),
        PageKind::History => security::load(state, ports),
        PageKind::NoService | PageKind::About => {}
    }
    if state.sub == SubPage::Troubleshoot {
        // the checks read every state of the area, also the ones its page does not show
        load_summary(state, ports);
        if let Ok(audio) = ports.status.audio() {
            state.status.audio = Some(audio);
        }
    }
    pages::load(state, ports);
    report_page(state);
}

/// Reads the state of the service a status page shows (its retained topic); the Wi-Fi page
/// also its list of networks while it has none and the radio can list.
pub fn load_status(state: &mut State, ports: &mut Ports, kind: crate::areas::StatusKind) {
    use crate::areas::StatusKind;
    let s = &mut state.status;
    let result = match kind {
        StatusKind::Wifi | StatusKind::Network => ports.status.net().map(|v| s.net = Some(v)),
        StatusKind::Bluetooth => ports.status.bluetooth().map(|v| {
            s.bt_searched |= v.scanning;
            bluetooth::load_devices(&mut s.bt_devices, &v, ports);
            bluetooth::show_rows(s);
            s.bluetooth = Some(v)
        }),
        StatusKind::Sound => ports.status.audio().map(|v| s.audio = Some(v)),
    };
    s.error = result.err().map(|e| e.text());
    if kind == StatusKind::Wifi && s.error.is_none() {
        wifi::follow(state, ports);
    }
}

/// Reads what the compact list of areas says of Wi-Fi, Bluetooth and energy (a service that
/// cannot be read: `None`, the list says it is missing).
pub fn load_summary(state: &mut State, ports: &mut Ports) {
    let s = &mut state.status;
    s.net = ports.status.net().ok();
    s.bluetooth = ports.status.bluetooth().ok();
    s.lines.power = ports.status.power().ok();
    s.lines.modem = ports.status.modem().ok();
}

/// The compact list of areas follows the services; `Some` when its lines changed.
pub fn poll_summary(state: &mut State, ports: &mut Ports) -> Option<Outcome> {
    if !state.compact_list {
        return None;
    }
    let before = state.status.clone();
    load_summary(state, ports);
    (before != state.status).then(|| Outcome {
        nav: true,
        ..Outcome::default()
    })
}

/// One line on standard error (the launcher stores it in the log as `app-settings`) for every page
/// opened: which area, and the key of the error it shows, if any (`ok` otherwise). Never a value.
fn report_page(state: &State) {
    let area = crate::areas::AREAS.get(state.area).map_or("?", |a| a.id);
    let error = match state.page() {
        PageKind::Status(_) => state.status.error.as_ref(),
        PageKind::NoService => None,
        _ => state.panels_error.as_ref(),
    };
    let verdict = match (state.page(), error) {
        (PageKind::NoService, _) => "no_service",
        (_, Some(e)) => e.key.as_str(),
        (_, None) => "ok",
    };
    eprintln!("ultar-settings: page {area} {verdict}");
}

/// Cheap refresh while the app runs: display report and update progress (no list calls).
pub fn load_page_light(state: &mut State, ports: &mut Ports) {
    match state.page() {
        PageKind::Display => display::load(state, ports),
        PageKind::Drivers | PageKind::Panel("updates") => {
            state.drivers.firmware = ports.update.progress()
        }
        PageKind::Status(kind) => {
            load_status(state, ports, kind);
            match kind {
                crate::areas::StatusKind::Sound => sound::follow(state, ports),
                crate::areas::StatusKind::Network => {
                    network_ipv6::load(state, ports);
                    net::follow(state, ports);
                    network_share::load(state, ports);
                }
                _ => {}
            }
        }
        PageKind::Mesh => mesh::load(state, ports),
        PageKind::Panel("accessibility") => more::load(state, ports, "accessibility"),
        // the training counts and the test result change while the person speaks
        PageKind::Panel(id) if id == cloud::PANEL => {
            voice::load(state, ports);
            // the progress of an installation
            models::load(state, ports);
        }
        _ => {}
    }
}

/// Job steps and changes of the apps from other systems while their page is open; `Some`
/// when the page must be redrawn (with the message of a finished job).
pub fn poll_foreign(state: &mut State, ports: &mut Ports) -> Option<Outcome> {
    if state.page() != PageKind::Foreign {
        return None;
    }
    foreign::poll(state, ports)
}

/// What the Network page waits for: an address taken back by the service; `Some` when the
/// page must be redrawn.
pub fn poll_trial(state: &mut State, ports: &mut Ports) -> Option<Outcome> {
    network::poll_trial(state, ports)
}

/// The person's answer in the system dialog before forgetting what the helper keeps, once it
/// is there.
pub fn poll_forget(c: &mut Ctl<'_>) -> Option<Outcome> {
    memory::poll(c)
}

/// The answer of a running Wi-Fi join, once it is there.
pub fn poll_join(c: &mut Ctl<'_>) -> Option<Outcome> {
    wifi::poll_join(c)
}

/// The microphone's level on the Sound page, drawn in place (no rebuild); the watch ends
/// when another page is open.
pub fn poll_level(c: &mut Ctl<'_>) {
    sound::poll_level(c);
}

/// The waiting sign-in with the KM account while the account page is open; `Some` when the
/// page must be redrawn.
pub fn poll_account(state: &mut State, ports: &mut Ports) -> Option<Outcome> {
    if state.page() != PageKind::Account {
        return None;
    }
    account::poll(state, ports)
}

/// A pairing the camera read from a QR code (`settings://mesh/pair?…`): it waits on the mesh
/// page for its device and opens the dialog there; the person confirms.
pub fn offer_pairing(state: &mut State, join: ultar_bus::messages::mesh::PairJoin) {
    mesh::offer(state, join, std::time::Instant::now());
}

/// The waiting pairing of [`offer_pairing`] at `now`; `Some` when the page must be redrawn.
pub fn poll_pairing(state: &mut State, now: std::time::Instant) -> Option<Outcome> {
    mesh::poll_offer(state, now)
}

/// A network the camera read from a QR code (`settings://wifi/join?…`): the dialog of its page
/// asks the person.
pub fn offer_network(state: &mut State, net: &ultar_bus::messages::net::NetCode) -> Outcome {
    wifi::offer(state, net)
}

/// The answer of the picker for the setting that waits for one; `Some` when the page must
/// be redrawn.
pub fn poll_picker(state: &mut State, ports: &mut Ports) -> Option<Outcome> {
    let answers = ports.picker.picked();
    if ports.picker.failed() {
        return Some(Outcome::toast(
            Tone::Danger,
            "app.settings.place.unavailable",
        ));
    }
    if answers.is_empty() {
        return None;
    }
    let setting = panel::picked(state, ports, &answers);
    let picture = users::picked(state, ports, &answers);
    let inbox = mesh::picked(state, ports, &answers);
    let folder = flows::picked(state, ports, &answers);
    let network = net::picked(state, ports, &answers);
    // the later answer counts, a toast of an earlier one is kept when it has none
    [setting, picture, inbox, folder, network]
        .into_iter()
        .flatten()
        .reduce(|earlier, mut later| {
            later.toast = later.toast.or(earlier.toast);
            later
        })
}

/// Reads every settingsd panel (generic pages, search, Displays).
pub fn load_panels(state: &mut State, ports: &mut Ports) {
    match ports.settings.list(None) {
        Ok(mut panels) => {
            crate::wired::offer_what_works(&mut panels);
            state.display.apply_panels(&panels);
            state.panels = panels;
            state.panels_error = None;
            // a chosen place on a drive is shown by the drive's name
            if crate::view::place::on_another_drive(&state.panels, &state.more.drives) {
                state.more.drives = ports.system.drives().unwrap_or_default();
            }
        }
        Err(e) => {
            state.panels_error = Some(e.text());
            state.display.settings_known = false;
        }
    }
}

/// Handles one toolkit action of `node`.
pub fn handle(c: &mut Ctl<'_>, node: NodeId, kind: ActionKind) -> Outcome {
    if Some(node) == c.view.nav {
        return from_sidebar(c, kind);
    }
    let Some(act) = c.view.act(node) else {
        return Outcome::default();
    };
    match act {
        Act::Search => find::field(c, node, kind),
        Act::Area(area) if kind == ActionKind::Activated => Outcome {
            // opened from the content pane (a search result): the sidebar marks it
            nav: c.view.page.act(node).is_some(),
            ..open_area(c.state, c.ports, area)
        },
        Act::Back => {
            c.state.compact_list = true;
            load_summary(c.state, c.ports);
            Outcome {
                rebuild_all: true,
                ..Outcome::default()
            }
        }
        Act::PanelItem(i) => panel::row(c, i, node, kind),
        Act::PanelItemClear(i) if kind == ActionKind::Activated => panel::clear(c, i),
        Act::DialogOk | Act::DialogCancel | Act::DialogAlt | Act::DialogField(_) => {
            dialog(c, act, kind)
        }
        a if display::owns(a) => display::handle(c, a, node, kind),
        a if drivers::owns(a) => drivers::handle(c, a, kind),
        a if more::owns(a) => more::handle(c, a, kind),
        a if security::owns(a) => security::handle(c, a, kind),
        a if users::owns(a) => users::handle(c, a, kind),
        a if account::owns(a) => account::handle(c, a, node, kind),
        a if bluetooth::owns(a) => bluetooth::handle(c, a, kind),
        a if wifi::owns(a) => wifi::handle(c, a, kind),
        a if network::owns(a) => network::handle(c, a, kind),
        a if network_ipv6::owns(a) => network_ipv6::handle(c, a, kind),
        Act::Net(a) => net::handle(c, a, kind),
        a if network_share::owns(a) => network_share::handle(c, a, kind),
        a if sound::owns(a) => sound::handle(c, a, kind),
        a if mesh::owns(a) => mesh::handle(c, a, kind),
        a if flows::owns(a) => flows::handle(c, a, kind),
        a if about::owns(a) => about::handle(c, a, kind),
        a if foreign::owns(a) => foreign::handle(c, a, kind),
        a if cloud::owns(a) => cloud::handle(c, a, kind),
        a if voice::owns(a) => voice::handle(c, a, kind),
        a if models::owns(a) => models::handle(c, a, kind),
        a if memory::owns(a) => memory::handle(c, a, node, kind),
        a if home::owns(a) => home::handle(c, a, kind),
        a if find::owns(a) => find::handle(c, a, kind),
        a if fix::owns(a) => fix::handle(c, a, kind),
        a if pages::owns(a) => pages::handle(c, a, kind),
        a if developer::owns(a) => developer::handle(c, a, kind),
        a if app_test::owns(a) => app_test::handle(c, a, node, kind),
        a if notify_app::owns(a) => notify_app::handle(c, a, kind),
        _ => Outcome::default(),
    }
}

/// An item of the sidebar was chosen; the list marked it itself.
fn from_sidebar(c: &mut Ctl<'_>, kind: ActionKind) -> Outcome {
    let ActionKind::Selected(i) = kind else {
        return Outcome::default();
    };
    match c.view.nav_areas.get(i) {
        Some(&area) => Outcome {
            nav: false,
            ..open_area(c.state, c.ports, area)
        },
        None => Outcome::default(),
    }
}

/// Opens an area (sidebar click, search result, link of a page, address); the sidebar marks it,
/// whoever asked.
pub fn open_area(state: &mut State, ports: &mut Ports, area: usize) -> Outcome {
    if area >= AREAS.len() {
        return Outcome::default();
    }
    let was_list = state.compact_list;
    let other = state.area != area;
    if other {
        state.prev_area = Some(state.area);
    }
    state.area = area;
    state.sub = SubPage::None;
    state.dialog = None;
    state.compact_list = false;
    find::opened(state);
    load_page(state, ports);
    Outcome {
        rebuild_all: was_list,
        rebuild: true,
        nav: other,
        ..Outcome::default()
    }
}

/// Stores one setting; on refusal the page is rebuilt from the stored values.
pub(crate) fn set(c: &mut Ctl<'_>, key: &str, value: SettingValue) -> Outcome {
    match c.ports.settings.set(key, value) {
        Ok(()) => Outcome::default(),
        Err(e) => {
            load_panels(c.state, c.ports);
            Outcome {
                rebuild: true,
                ..Outcome::error(&e)
            }
        }
    }
}

/// Opens a dialog.
pub(crate) fn ask(state: &mut State, purpose: DialogPurpose) -> Outcome {
    state.dialog = Some(DialogState {
        purpose,
        error: None,
    });
    Outcome::dialog()
}

/// Closes the dialog.
pub(crate) fn close(state: &mut State) -> Outcome {
    state.dialog = None;
    Outcome::dialog()
}

/// The texts typed into the open dialog's fields.
pub(crate) fn fields(c: &Ctl<'_>) -> Vec<String> {
    c.view
        .dialog_fields
        .iter()
        .map(|f| c.ui.text(*f).map(str::to_owned).unwrap_or_default())
        .collect()
}

fn dialog(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if kind != ActionKind::Activated && kind != ActionKind::Submitted {
        return Outcome::default();
    }
    let Some(purpose) = c.state.dialog.as_ref().map(|d| d.purpose) else {
        return Outcome::default();
    };
    match purpose {
        DialogPurpose::WifiJoin => return wifi::dialog(c, act, kind),
        DialogPurpose::WifiHidden => return wifi::hidden_dialog(c, act, kind),
        DialogPurpose::NetIpv4(n) => return network::ipv4_dialog(c, n, act, kind),
        DialogPurpose::Fix => return fix::dialog(c, act, kind),
        DialogPurpose::SignIn => return net_sign_in::dialog(c, act, kind),
        _ => {}
    }
    if act == Act::DialogCancel || kind == ActionKind::Closed {
        // the list beside the dialog shows the choice that was not made
        if let DialogPurpose::DriverSwitch { .. } | DialogPurpose::AppNetworks(_) = purpose {
            let out = close(c.state);
            return Outcome {
                rebuild: true,
                ..out
            };
        }
        return close(c.state);
    }
    if matches!(act, Act::DialogField(_)) && kind != ActionKind::Submitted {
        return Outcome::default();
    }
    if act == Act::DialogAlt {
        return users::alt(c.state, purpose);
    }
    match purpose {
        DialogPurpose::DriverSwitch { row, alt } => drivers::switch(c, row, alt),
        DialogPurpose::FirmwareUsb => drivers::usb(c),
        DialogPurpose::Qr => close(c.state),
        DialogPurpose::UserAdd
        | DialogPurpose::UserRemove(_)
        | DialogPurpose::UserPassword(_)
        | DialogPurpose::UserRename(_)
        | DialogPurpose::UserDelete(_) => users::dialog_ok(c, purpose),
        DialogPurpose::MeshPairShow | DialogPurpose::MeshPairJoin | DialogPurpose::MeshUnpair => {
            mesh::dialog_ok(c, purpose)
        }
        DialogPurpose::CloudKey
        | DialogPurpose::CloudClear
        | DialogPurpose::CloudAddress
        | DialogPurpose::HelperForget => cloud::dialog_ok(c, purpose),
        DialogPurpose::ChangePassword
        | DialogPurpose::DeleteAccount
        | DialogPurpose::RemoveDevice(_) => account::dialog_ok(c, purpose),
        DialogPurpose::ForeignRemove => foreign::dialog_ok(c),
        DialogPurpose::FlowTrigger | DialogPurpose::FlowSteps | DialogPurpose::FlowOpen(_) => {
            flows::dialog_ok(c, purpose)
        }
        page => pages::dialog_ok(c, page),
    }
}

/// A dialog stays open and shows `key` as its error.
pub(crate) fn dialog_error(state: &mut State, text: Text) -> Outcome {
    if let Some(d) = state.dialog.as_mut() {
        d.error = Some(text);
    }
    Outcome::dialog()
}

/// `VERSION_ID` and `BUILD_ID` (or "—") of an os-release file (at most 4 KiB read).
pub fn read_release(path: &std::path::Path) -> Option<(String, String)> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(4096)
        .read_to_string(&mut text)
        .ok()?;
    let version = ultar_brand::release::field(&text, "VERSION_ID")?.to_owned();
    // Without BUILD_ID the page says "not known" (never a bare dash, rule R5).
    let build = ultar_brand::release::field(&text, "BUILD_ID")
        .unwrap_or_default()
        .to_owned();
    Some((version, build))
}
