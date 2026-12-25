//! The app's state: pure data, changed only by [`crate::update`].

pub mod app_test;
pub mod developer;
pub mod display;
pub mod flows;
pub mod foreign;
pub mod lines;
pub mod mesh;
pub mod more;
pub mod net;
pub mod security;

use crate::areas::{PageKind, AREAS};
use ultar_bus::messages::account_service::AccountState;
use ultar_bus::messages::device_service::DeviceInfo;
use ultar_bus::messages::settings::PanelInfo;
use ultar_bus::Text;

pub use display::{DisplayEntry, DisplayMode, DisplayState};
pub use more::MoreState;

/// A page below an area page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SubPage {
    /// The area itself.
    #[default]
    None,
    /// Displays > Night light (schedule and warmth).
    NightLight,
    /// The page of one paired device (Settings › Mesh).
    MeshDevice,
    /// The page of one app from another system.
    ForeignApp,
    /// The problem solver of the area (UI plan L6b).
    Troubleshoot,
    /// Assistant › Routines (board *HelperFlows*).
    HelperFlows,
    /// Settings › Assistant › "What the helper knows" (notes and tasks).
    HelperMemory,
    /// Sharing › Developer access: the switch and the allowed keys.
    Developer,
    /// Sharing › "Test your application" (the test mode).
    AppTest,
    /// Notifications › an app: what it may do (index into the installed apps).
    NotifyApp(usize),
    /// Network › Rules per network (with the sign-in at a cable).
    NetRules,
    /// Network › VPN.
    NetVpn,
}

/// A row the search led to: shown highlighted for a short while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlight {
    /// The setting's key.
    pub key: String,
    /// Looks of the app (every half second) it stays highlighted.
    pub ticks: u8,
    /// The page still has to scroll to it and focus its control.
    pub reveal: bool,
}

/// How long a found row stays highlighted, in looks of the app (half seconds).
pub const HIGHLIGHT_TICKS: u8 = 4;

/// State of the Drivers page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DriversState {
    /// Devices as the device daemon reports them.
    pub devices: Vec<DeviceInfo>,
    /// Notices of the daemon.
    pub notices: Vec<Text>,
    /// The daemon answered.
    pub known: bool,
    /// Why the list could not be read.
    pub error: Option<Text>,
    /// Firmware: phase key of the updater, and its last error key.
    pub firmware: Option<(String, Option<String>)>,
    /// A self-test (rescan) is running.
    pub testing: bool,
}

/// `true` for a chipset function without task in the running system: it has no driver and
/// needs none (the device service says so in its reason).
pub fn unneeded(d: &DeviceInfo) -> bool {
    use ultar_bus::messages::device_service::DevicePhase;
    d.phase == DevicePhase::NoDriver
        && d.reason
            .as_ref()
            .is_some_and(|r| r.key.ends_with(".not-needed"))
}

impl DriversState {
    /// Devices without a working driver.
    pub fn without_driver(&self) -> Vec<&DeviceInfo> {
        use ultar_bus::messages::device_service::DevicePhase;
        self.devices
            .iter()
            .filter(|d| matches!(d.phase, DevicePhase::NoDriver | DevicePhase::Failed))
            .filter(|d| !unneeded(d))
            .collect()
    }
}

/// State of the account page: the service's state plus the form.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AccountView {
    /// Last state of the account service (`None`: not reachable).
    pub state: Option<AccountState>,
    /// Why the service could not be reached or refused.
    pub error: Option<Text>,
    /// Typed user name.
    pub user: String,
    /// Typed server address.
    pub server: String,
    /// "Copied" confirmation is showing.
    pub copied: bool,
    /// When the service was last asked while a sign-in with the KM account waits.
    pub asked: Option<std::time::Instant>,
}

/// What an open dialog is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogPurpose {
    /// Switch the driver of device row `row` to alternative `alt`.
    DriverSwitch {
        /// Device row.
        row: usize,
        /// Index into its alternatives.
        alt: usize,
    },
    /// Update from a drive: path of the bundle.
    FirmwareUsb,
    /// Change password (old, new, new again).
    ChangePassword,
    /// Delete the account (password).
    DeleteAccount,
    /// Remove device `n` of the account.
    RemoveDevice(usize),
    /// The QR code of the Ultar number, large.
    Qr,
    /// Users: add a user (name, password, password again).
    UserAdd,
    /// Users: remove user `n`.
    UserRemove(usize),
    /// Users: new password for user `n` (password, password again).
    UserPassword(usize),
    /// Users: the name shown for user `n`.
    UserRename(usize),
    /// Users: remove user `n` and delete its files (the second question).
    UserDelete(usize),
    /// This device shows a pairing code.
    MeshPairShow,
    /// The code of a nearby device is typed.
    MeshPairJoin,
    /// "Unpair this device?".
    MeshUnpair,
    /// The key of the cloud model is typed.
    CloudKey,
    /// "Forget the key?".
    CloudClear,
    /// "Forget what the helper did?".
    HelperForget,
    /// The address of a provider of the person's own choice is typed.
    CloudAddress,
    /// "Remove this app from another system?".
    ForeignRemove,
    /// The password of a Wi-Fi network (the network is `status.wifi.joining`).
    WifiJoin,
    /// A hidden Wi-Fi network: name, security, password (`status.wifi.joining`, hidden).
    WifiHidden,
    /// A fixed IPv4 address for wired interface `n` (address, prefix, router, DNS).
    NetIpv4(usize),
    /// A fixed IPv6 address for wired interface `n` (address with prefix, router, DNS).
    NetIpv6(usize),
    /// Name and password of the Wi-Fi for guests.
    NetShare,
    /// "Do this?" before the fix in `State::fix` (problem solver).
    Fix,
    /// "New routine: when does it run?" (the trigger, a folder for the folder trigger).
    FlowTrigger,
    /// "New routine": its name, the time (for the time trigger) and its steps in words.
    FlowSteps,
    /// The routine `n`: trigger and steps, Delete.
    FlowOpen(usize),
    /// Developer access: the line of a public key.
    SshKey,
    /// Network rules: rank and names of the network that is shown.
    NetRuleMore,
    /// Apps: the networks app `n` may use.
    AppNetworks(usize),
    /// The sign-in (802.1X) of `status.lines.more.sign_in`.
    SignIn,
    /// "Remove this tunnel?".
    VpnRemove(usize),
}

impl DialogPurpose {
    /// Whether the question names what it is about by its place in a list. That list stays as it
    /// was asked from until the dialog is closed: "Remove" must not hit what moved there.
    pub fn names_row(self) -> bool {
        use DialogPurpose as P;
        matches!(
            self,
            P::DriverSwitch { .. }
                | P::RemoveDevice(_)
                | P::UserRemove(_)
                | P::UserPassword(_)
                | P::UserRename(_)
                | P::UserDelete(_)
                | P::NetIpv4(_)
                | P::NetIpv6(_)
                | P::FlowOpen(_)
                | P::AppNetworks(_)
                | P::VpnRemove(_)
        )
    }
}

/// An open dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogState {
    /// Purpose.
    pub purpose: DialogPurpose,
    /// Error shown in the dialog (fields differ, refused).
    pub error: Option<Text>,
}

/// What a status page (network, Bluetooth, sound) shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatusView {
    /// `net.state`.
    pub net: Option<ultar_bus::messages::net::NetState>,
    /// `bluetooth.state`.
    pub bluetooth: Option<ultar_bus::messages::bluetooth::BluetoothState>,
    /// `audio.state`.
    pub audio: Option<ultar_bus::messages::audio::AudioState>,
    /// `bluetooth.devices` and the `devices_revision` it was read at (Bluetooth page).
    pub bt_devices: (Vec<ultar_bus::messages::bluetooth::Device>, Option<u32>),
    /// A Bluetooth search ran while the page was open (an empty list after it: "none found").
    pub bt_searched: bool,
    /// The Wi-Fi model shared with the desktop's quick settings (list, saved, password step).
    pub wifi: ultar_netui::Wifi,
    /// Energy, the mobile line and the address on trial.
    pub lines: lines::Lines,
    /// Outputs, microphones and the apps that play (Sound page).
    pub sound: lines::SoundView,
    /// The device mesh (Settings › Mesh).
    pub mesh: mesh::MeshView,
    /// Apps from other systems (Settings › Apps from other systems).
    pub foreign: foreign::ForeignView,
    /// The cloud model (Settings › Assistant; `None`: no such service).
    pub cloud: Option<ultar_bus::messages::llm_cloud::CloudState>,
    /// Voice control (Settings > Assistant; `None`: no such service).
    pub voice: Option<ultar_bus::messages::voice::VoiceState>,
    /// The model packs (Settings > Assistant; `None`: no such service).
    pub models: Option<ultar_bus::messages::model::ModelState>,
    /// What the helper thinks with and did lately (Settings › Assistant).
    pub helper: HelperStatus,
    /// Why the open status page's service could not be read.
    pub error: Option<Text>,
}

/// What the helper thinks with and did lately.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HelperStatus {
    /// What the helper thinks with right now (`None`: no helper).
    pub brain: Option<ultar_bus::messages::agent::Brain>,
    /// What the helper did lately (`None`: no helper).
    pub activity: Option<ultar_bus::messages::agent::Activity>,
    /// The helper's routines (Settings › Assistant › Routines).
    pub flows: flows::FlowsView,
    /// The notes and tasks the helper keeps (`None`: no helper, or not read yet).
    pub memory: Option<ultar_bus::messages::agent_memory::MemoryList>,
    /// The entry being changed on "What the helper knows": its list, number and the words
    /// typed so far.
    pub editing: Option<(ultar_bus::messages::agent_memory::MemoryKind, u32, String)>,
    /// What waits for the person's answer in the system dialog: one entry (list and number), or
    /// `None` inside for every note and task.
    pub forgetting: Option<Option<(ultar_bus::messages::agent_memory::MemoryKind, u32)>>,
    /// The ring of "What the helper knows" the person looks at (`None`: all).
    pub ring: Option<usize>,
}

/// The whole app.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    /// Index into [`AREAS`] of the open area.
    pub area: usize,
    /// Page below the area.
    pub sub: SubPage,
    /// Text in the sidebar search field.
    pub query: String,
    /// Displays page.
    pub display: DisplayState,
    /// Drivers page.
    pub drivers: DriversState,
    /// Account page.
    pub account: AccountView,
    /// Network, Bluetooth and sound pages: what the service reported, or why it could not be read.
    pub status: StatusView,
    /// About, Users, Apps and Storage pages: what the system and their services reported.
    pub more: MoreState,
    /// Panels of settingsd (for generic pages and search).
    pub panels: Vec<PanelInfo>,
    /// Why settingsd could not be read.
    pub panels_error: Option<Text>,
    /// settingsd cannot write what was changed (`settings.write_state`).
    pub unsaved: bool,
    /// The open dialog.
    pub dialog: Option<DialogState>,
    /// A short message for the user (toast).
    pub toast: Option<Text>,
    /// The area open before this one (account page: back).
    pub prev_area: Option<usize>,
    /// The surface is phone-sized (set by the app from the toolkit's size class).
    pub compact: bool,
    /// Compact size class: the list of areas is shown instead of an area page.
    pub compact_list: bool,
    /// A rebuild of the content pane is needed.
    pub dirty: bool,
    /// A file or folder is being chosen in Files for this setting.
    pub pick: Option<PendingPick>,
    /// The content pane shows the results of the search text (typed since the last page
    /// was opened).
    pub results: bool,
    /// The row the search led to.
    pub highlight: Option<Highlight>,
    /// The fix of the problem solver waiting for "Yes" in its dialog.
    pub fix: Option<crate::troubleshoot::Fix>,
}

/// A place the person is choosing in Files right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPick {
    /// The ticket of the request (the answer carries it).
    pub ticket: String,
    /// The setting it is for.
    pub key: String,
    /// The setting is a list: the place is added to it.
    pub list: bool,
}

impl State {
    /// The page the open area shows.
    pub fn page(&self) -> PageKind {
        AREAS.get(self.area).map_or(PageKind::NoService, |a| a.page)
    }

    /// The settingsd panel whose rows the open page shows: its own, or for a page of a service
    /// the one with its settings.
    pub fn open_panel(&self) -> Option<&'static str> {
        crate::areas::panel_of(self.page())
    }

    /// The settingsd panel `id`, if listed.
    pub fn panel(&self, id: &str) -> Option<&PanelInfo> {
        self.panels.iter().find(|p| p.id == id)
    }

    /// The developer option "show planned settings" is on (UI-UMBAU B4).
    pub fn show_planned(&self) -> bool {
        crate::wired::show_planned(&self.panels)
    }

    /// The rows of panel `id` its page shows (see [`crate::wired::shown_rows`]).
    pub fn shown_rows(&self, id: &str) -> Vec<(usize, &ultar_bus::messages::settings::ItemInfo)> {
        self.panel(id).map_or_else(Vec::new, |p| {
            crate::wired::shown_rows(p, self.show_planned())
        })
    }

    /// The time zone the device's clock goes by, as the page "Date & time" shows it.
    pub fn time_zone(&self) -> Option<&str> {
        use ultar_bus::messages::settings::SettingValue;
        let items = &self.panel("date_time")?.items;
        let zone = items.iter().find(|i| i.key == "datetime.timezone.name")?;
        match &zone.value {
            SettingValue::Text(name) if !name.is_empty() => Some(name),
            _ => None,
        }
    }

    /// The kind the Users page proposes for a new user (`users.new_kind`); an invalid
    /// or missing value means the schema default, standard.
    pub fn new_user_kind(&self) -> ultar_bus::messages::account_local::UserKind {
        use ultar_bus::messages::account_local::UserKind;
        use ultar_bus::messages::settings::SettingValue;
        let value = self
            .panel("users")
            .and_then(|p| p.items.iter().find(|i| i.key == "users.new_kind"))
            .map(|i| &i.value);
        match value {
            Some(SettingValue::Text(t)) if t == "administrator" => UserKind::Administrator,
            _ => UserKind::Standard,
        }
    }
}
