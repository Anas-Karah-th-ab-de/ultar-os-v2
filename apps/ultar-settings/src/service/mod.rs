//! The services behind the app, as ports (traits) – the only place with bus calls is
//! [`bus`]. Tests and the conformance suite drive the app through [`fake`].

pub mod app_test;
pub mod asking;
pub mod bus;
pub mod cloud;
pub mod connect;
pub mod errors;
pub mod fake;
pub mod flows;
pub mod foreign;
pub mod ident;
pub mod memory;
pub mod mesh;
pub mod models;
pub mod net;
pub mod picker;
pub mod ssh;
pub mod system;
/// The updater's contract (`ultar_bus::messages::update`, before 1.4 a copy in this app).
pub use ultar_bus::messages::update as update_contract;
#[cfg(test)]
mod update_contract_tests;
pub mod voice;

use ultar_bus::messages::account_service::{AccountService, AccountState};
use ultar_bus::messages::audio::AudioState;
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::device_service::{DeviceInfo, ListReply};
use ultar_bus::messages::display_service::{DetectReply, Output};
use ultar_bus::messages::net::NetState;
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::settings::{PanelInfo, SettingValue};
use ultar_bus::messages::settings_history::{HistoryEntry, UndoOutcome};
use ultar_bus::Text;

/// Why a service call did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortError {
    /// The service is not running or this app may not call it.
    Unavailable,
    /// The service refused, with the reason for the user.
    Refused(Text),
    /// The call failed on the way (timeout, broken connection, bad answer).
    Failed,
}

impl PortError {
    /// The text for the user.
    pub fn text(&self) -> Text {
        match self {
            PortError::Unavailable => Text::key("app.settings.error.unavailable"),
            PortError::Refused(reason) => reason.clone(),
            PortError::Failed => Text::key("app.settings.error.failed"),
        }
    }
}

impl std::fmt::Display for PortError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text().key)
    }
}

impl std::error::Error for PortError {}

/// Result of a port call.
pub type PortResult<T> = Result<T, PortError>;

/// `settingsd`.
pub trait SettingsPort {
    /// Panels and items (one panel or all).
    fn list(&mut self, panel: Option<&str>) -> PortResult<Vec<PanelInfo>>;
    /// Changes one setting (risky ones start the 15 s confirm-or-revert in the service).
    fn set(&mut self, key: &str, value: SettingValue) -> PortResult<()>;
    /// `true` when settings changed since the last call (another app, a revert).
    fn changed(&mut self) -> bool {
        false
    }
    /// `true` when a language pack came or went since the last call (`launcher.locales`).
    fn locales_changed(&mut self) -> bool {
        false
    }
    /// The value of one setting, also one the service derives and lists in no panel (the
    /// theme in effect); `None` when the service has none.
    fn get(&mut self, _key: &str) -> PortResult<Option<SettingValue>> {
        Ok(None)
    }
    /// `settings.history`: the changes, newest first.
    fn history(&mut self) -> PortResult<Vec<HistoryEntry>> {
        Err(PortError::Unavailable)
    }
    /// `settings.undo`: sets the value from before change `id` again.
    fn undo(&mut self, _id: u64) -> PortResult<UndoOutcome> {
        Err(PortError::Unavailable)
    }
    /// `settings.write_state`: changed values could not be written to the disk (they are in
    /// effect and the service keeps trying).
    fn unsaved(&mut self) -> bool {
        false
    }
    /// `reader.state`: the screen reader and whether it has a voice.
    fn reader(&mut self) -> PortResult<ultar_bus::messages::reader::ReaderState> {
        Err(PortError::Unavailable)
    }
    /// `security.state`: what the start of this boot proved.
    fn security(&mut self) -> PortResult<SecurityFacts> {
        Err(PortError::Unavailable)
    }
}

/// The display service.
pub trait DisplayPort {
    /// The connected displays (last `display.outputs`).
    fn outputs(&mut self) -> PortResult<Vec<Output>>;
    /// Shows the numbers on the displays (ids in number order).
    fn identify(&mut self, order: Vec<String>) -> PortResult<u32>;
    /// Looks for displays again.
    fn detect(&mut self) -> PortResult<DetectReply>;
}

/// The device daemon.
pub trait DevicesPort {
    /// Devices with drivers.
    fn list(&mut self) -> PortResult<ListReply>;
    /// Switches the driver of a device.
    fn switch(&mut self, address: &str, driver: &str, version: &str) -> PortResult<DeviceInfo>;
    /// Returns to the previous driver.
    fn rollback(&mut self, address: &str) -> PortResult<DeviceInfo>;
    /// Probes every device again (self-test); the devices afterwards.
    fn rescan(&mut self) -> PortResult<Vec<DeviceInfo>>;
    /// The device identity (About); "not available" when the service is missing or refuses.
    fn identity(&mut self) -> ident::Identity;
}

/// The updater (firmware and system updates).
pub trait UpdatePort {
    /// Starts a check; the result arrives as progress.
    fn check(&mut self) -> PortResult<()>;
    /// Starts the download of the release found by the check (also over a metered network:
    /// the person asked for it); the course arrives as progress.
    fn download(&mut self) -> PortResult<()>;
    /// Installs the downloaded release into the other slot; a restart then starts it.
    fn apply(&mut self) -> PortResult<()>;
    /// Installs an update bundle from a drive (signature checked by the service).
    fn offline(&mut self, path: &str) -> PortResult<()>;
    /// The last progress: phase key, error key.
    fn progress(&mut self) -> Option<(String, Option<String>)>;
}

/// A change asked of the account service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountRequest {
    /// Sign in.
    SignIn {
        /// User name.
        user: String,
        /// Password.
        password: String,
    },
    /// Sign in with the KM account (company portal); an older account (name and password,
    /// both optional) is attached once.
    PortalStart {
        /// User name of the older account.
        user: String,
        /// Its password.
        password: String,
    },
    /// Stop the waiting sign-in with the KM account.
    PortalCancel,
    /// Sign this device out.
    SignOut,
    /// Change the server (signed out only).
    SetServer(String),
    /// Switch a service.
    SetService(AccountService, bool),
    /// Change the password.
    ChangePassword {
        /// Old password.
        old: String,
        /// New password.
        new: String,
    },
    /// Delete the account.
    Delete(String),
    /// Sign another device out.
    DeviceSignOut(String),
    /// Remove a device.
    DeviceRemove(String),
}

/// The account service.
pub trait AccountPort {
    /// The current state.
    fn state(&mut self) -> PortResult<AccountState>;
    /// Asks for a change; the new state.
    fn request(&mut self, request: AccountRequest) -> PortResult<AccountState>;
}

/// State of the network, Bluetooth, sound and power services (their retained topics
/// `net.state`, `bluetooth.state`, `audio.state`, `power.state`): the Wi-Fi, Network,
/// Bluetooth and Sound pages and the one-line states of the list of areas.
pub trait StatusPort: connect::ConnectPort {
    /// The network service's state.
    fn net(&mut self) -> PortResult<NetState>;
    /// The Bluetooth service's state.
    fn bluetooth(&mut self) -> PortResult<BluetoothState>;
    /// The sound service's state.
    fn audio(&mut self) -> PortResult<AudioState>;
    /// The power service's state (`power.state`: battery or mains; the list of areas).
    fn power(&mut self) -> PortResult<ultar_bus::messages::power::PowerState> {
        Err(PortError::Unavailable)
    }
    /// `modem.summary`: SIM, network, signal and mobile data (never call data).
    fn modem(&mut self) -> PortResult<ultar_bus::messages::modem::ModemSummary> {
        Err(PortError::Unavailable)
    }
    /// `bluetooth.devices`: paired and found devices (Bluetooth page).
    fn bt_devices(&mut self) -> PortResult<Vec<ultar_bus::messages::bluetooth::Device>> {
        Err(PortError::Unavailable)
    }
    /// `bluetooth.scan` / `bluetooth.pair` (Bluetooth page).
    fn bt_call(&mut self, _call: BtCall) -> PortResult<()> {
        Err(PortError::Unavailable)
    }
}

/// A change asked of the Bluetooth service from its page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BtCall {
    /// Look for devices (on) or stop.
    Scan(bool),
    /// Pair with a found device (by id).
    Pair(String),
    /// Connect (`true`) or disconnect a paired device (by id).
    Connect(String, bool),
    /// Remove a paired device (by id).
    Forget(String),
    /// `bluetooth.set`: the radio on or off (the switch of the page, the problem solver).
    Power(bool),
}

/// Saving a file the user asked for (hardware plan) into the documents area.
pub trait FilesPort {
    /// Writes `bytes` atomically as `name`; the place shown to the user.
    fn save(&mut self, name: &str, bytes: &[u8]) -> PortResult<String>;
}

/// The clipboard.
pub trait ClipboardPort {
    /// Offers text to paste elsewhere.
    fn copy(&mut self, text: &str) -> PortResult<()>;
}

/// Every port the app uses.
pub struct Ports {
    /// settingsd.
    pub settings: Box<dyn SettingsPort>,
    /// Display service.
    pub display: Box<dyn DisplayPort>,
    /// Device daemon.
    pub devices: Box<dyn DevicesPort>,
    /// Updater.
    pub update: Box<dyn UpdatePort>,
    /// Account service.
    pub account: Box<dyn AccountPort>,
    /// Network, Bluetooth, sound and power state, and the changes of the Wi-Fi, Network
    /// and Sound pages.
    pub status: Box<dyn StatusPort>,
    /// The rules per network and app, the sign-in at a network, the VPN, sharing the internet.
    pub net: Box<dyn net::NetPort>,
    /// The device mesh.
    pub mesh: Box<dyn mesh::MeshPort>,
    /// Apps from other systems.
    pub foreign: Box<dyn foreign::ForeignPort>,
    /// The cloud model (the helper's last way to think).
    pub cloud: Box<dyn cloud::CloudPort>,
    /// Voice control and the helper's model packs (Settings › Assistant).
    pub assistant: AssistantPorts,
    /// Users, apps and drives (Users, Apps and Storage pages).
    pub system: Box<dyn system::SystemPort>,
    /// Documents.
    pub files: Box<dyn FilesPort>,
    /// Files as the picker of a file or folder (no setting asks for a typed path).
    pub picker: Box<dyn picker::PickerPort>,
    /// Clipboard.
    pub clipboard: Box<dyn ClipboardPort>,
    /// The installed release's os-release file (About: version and build), `None` when the
    /// system has none.
    pub os_release: Option<std::path::PathBuf>,
}

/// The ports of Settings › Assistant beyond the cloud model.
pub struct AssistantPorts {
    /// Voice control ("Hey KM").
    pub voice: Box<dyn voice::VoicePort>,
    /// The model packs of the helper.
    pub models: Box<dyn models::ModelsPort>,
    /// The helper's routines and the folder watch (Settings › Assistant › Routines).
    pub flows: Box<dyn flows::FlowsPort>,
    /// The notes and tasks the helper keeps.
    pub memory: Box<dyn memory::MemoryPort>,
}

impl std::fmt::Debug for Ports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ports")
    }
}
