//! What the system services report (docs/archiv/integration/system-services.md): the retained topics
//! the shell follows, reduced to what its controls need, and the calls its controls make
//! ([`Call`], run by the app through the ports). A service that never reported stays `None`:
//! its controls are disabled with their reason.

use ultar_bus::messages::audio::{AudioState, Output};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::calendar::DayEvent;
use ultar_bus::messages::media::NowPlaying;
use ultar_bus::messages::net::NetState;
use ultar_bus::messages::power::PowerActions;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::volumes::Mounted;
use ultar_bus::messages::vpn::VpnState;
use ultar_i18n::{Lang, Translator};

/// Most drives kept (a bound on what a message can ask for; each is an icon on the desktop).
pub const MAX_DRIVES: usize = 32;
/// Most drives with a tile of their own on the bar or dock; one tile stands for the others
/// (befund G1, 24.12.2026: the fifth drive was nowhere, without a word).
pub const BAR_DRIVES: usize = 4;
/// Most appointments shown for a day.
pub const MAX_EVENTS: usize = 16;
/// Most Bluetooth devices kept.
pub const MAX_BT_DEVICES: usize = 32;
/// Most audio outputs offered.
pub const MAX_OUTPUTS: usize = 8;

/// A call of the shell to a system service (one click, one call).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    /// `net.set_wifi`.
    SetWifi(bool),
    /// `net.set_airplane`.
    SetAirplane(bool),
    /// `bluetooth.set`.
    SetBluetooth(bool),
    /// `audio.set_volume` (0–100).
    SetVolume(u8),
    /// `audio.set_mute`.
    SetMute(bool),
    /// `audio.outputs` (fills [`Services::outputs`]).
    Outputs,
    /// `audio.set_output`.
    SetOutput(String),
    /// `audio.watch_level {on}`: the microphone's level while the sound page shows it.
    WatchLevel(bool),
    /// `account.users_list`: the signed-in person's name for the start surface.
    Account,
    /// `capture.screenshot` of every output.
    Screenshot,
    /// `power.suspend`.
    Suspend,
    /// `power.restart`.
    Restart,
    /// `power.off`.
    PowerOff,
    /// `session.sign_out` (answered when the person's apps have ended: run off the loop).
    SignOut,
    /// `session.switch_user` without a name: the same, whoever signs in next.
    SwitchUser,
    /// `notify.invoke {id, action}`.
    NoteAction(u64, String),
    /// `notify.dismiss {id}`.
    NoteDismiss(u64),
    /// `calendar.day` (year, month, day) – fills [`Services::day`].
    Day(u16, u8, u8),
    /// `volumes.eject {id}`.
    Eject(String),
    /// `bluetooth.devices` (fills [`Services::bt_found`]).
    BtDevices,
    /// `bluetooth.scan {on}`.
    BtScan(bool),
    /// `bluetooth.pair {id}`.
    BtPair(String),
    /// `bluetooth.connect {id}` (true) / `bluetooth.disconnect {id}` (false).
    BtConnect(String, bool),
    /// `bluetooth.forget {id}`.
    BtForget(String),
    /// `net.networks` (fills [`Services::networks`]; up to 15 s: run off the loop).
    Networks,
    /// `net.known` (fills [`Services::known`]).
    Known,
    /// `net.join {ssid, secret, remember}` (up to 30 s: run off the loop). The secret is
    /// the typed password (wiped when dropped); `None` for open or saved networks.
    Join(String, Option<Secret>, bool),
    /// `net.disconnect`.
    Disconnect,
    /// `net.forget {ssid}`.
    Forget(String),
    /// `net.join_hidden {ssid, security, secret, remember}`: a network that does not send its
    /// name.
    JoinHidden(
        String,
        ultar_bus::messages::net::WifiSecurity,
        Option<Secret>,
        bool,
    ),
    /// `net.saved`: the saved networks with "connect automatically".
    Saved,
    /// `net.set_auto_connect {ssid, on}`.
    SetAutoConnect(String, bool),
    /// `vpn.set {on, name}` (`None`: the last used one).
    SetVpn(bool, Option<String>),
    /// `mesh.set_enabled` (qs.mesh).
    SetMesh(bool),
    /// `mesh.handoff_send`: continue what is in front on the device, or on the one device
    /// that can take it; with the app and title in front for apps that report nothing.
    MeshSend(Option<String>, Option<(String, String)>),
    /// `mesh.offer_cancel`: the sender takes a waiting offer back (board MeshStates).
    OfferCancel(u64),
    /// `agent.ask`: the helper does or answers this, meant as the tab says.
    AskHelper(String, ultar_bus::messages::agent::AskMode),
    /// `agent.ask` about a passage: the request, and the passage as data of its own.
    AskPassage(String, String),
    /// `agent.cancel`: the helper stops what it is doing (Esc, "Stop").
    StopHelper,
    /// `agent.suggestion_answer`: "Do it" (`true`) or "Not now" to what the helper proposed.
    AnswerSuggestion(u64, bool),
    /// `model.install {id, lang}`: install the helper's language model (the model-pack service
    /// asks an administrator first and names it in that language; board HelperModelSheet).
    ModelInstall(String, Lang),
    /// `model.remove {id, lang}`: remove the installed model (the service asks first).
    ModelRemove(String, Lang),
    /// `mesh.view_stop`: end the remote view this device takes part in (S34).
    ViewStop,
    /// `mesh.call_answer {id, accept}`: answer or decline a call another device offers.
    CallAnswer(u64, bool),
    /// `mesh.call_end {id}`: hang up the call that is led here.
    CallEnd(u64),
    /// `call.mesh_mute {on}`: mute or unmute the microphone of the call that is led here.
    CallMute(bool),
}

impl Call {
    /// The call may take longer than the shell's turn may wait (scan, join, tunnel):
    /// it runs on a worker and its answer comes back later.
    pub fn is_slow(&self) -> bool {
        matches!(
            self,
            Call::Networks
                | Call::SignOut
                | Call::SwitchUser
                | Call::Join(..)
                | Call::JoinHidden(..)
                | Call::SetVpn(..)
                | Call::MeshSend(..)
                | Call::AskHelper(..)
                | Call::AskPassage(..)
        )
    }

    /// The words of a request to the helper (`None`: another call).
    pub fn asked(&self) -> Option<&str> {
        match self {
            Call::AskHelper(asked, _) | Call::AskPassage(asked, _) => Some(asked),
            _ => None,
        }
    }
}

/// The latest report of each service.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Services {
    /// `power.actions` and `session.state`: what the power menu offers.
    pub power: PowerReports,
    /// `audio.state`.
    pub audio: Option<AudioState>,
    /// `net.state`.
    pub net: Option<NetState>,
    /// `bluetooth.state`.
    pub bluetooth: Option<BluetoothState>,
    /// `volumes.state`: the mounted drives that can be pulled out (USB, memory cards; at most
    /// [`MAX_DRIVES`]); the built-in disks belong in Files › Other places, not on the
    /// desktop. `None`: no service.
    pub drives: Option<Vec<Mounted>>,
    /// `media.state` (`None`: nothing plays or no service).
    pub media: Option<NowPlaying>,
    /// The appointments of the day the calendar shows: ((year, month, day), events); `None`:
    /// the calendar service did not answer.
    pub day: Option<((u16, u8, u8), Vec<DayEvent>)>,
    /// The Bluetooth devices known and found.
    pub bt_found: BtFound,
    /// `display.outputs`: the connected displays, once the display service told them.
    pub displays: Vec<ultar_bus::messages::display_service::Output>,
    /// Settings id of the main display (`display.<id>.*`) when its brightness can be set.
    pub main_display: Option<String>,
    /// Wi-Fi: `net.wifi`, the networks, the saved ones and the join dialog.
    pub wifi: super::wifi::Wifi,
    /// `vpn.state`.
    pub vpn: Option<VpnState>,
    /// The device mesh.
    pub mesh: super::mesh::Mesh,
    /// The recording marks and the shield (`signs.rs`).
    pub signs: super::signs::Signs,
    /// The sound outputs, the microphone's level, the person's name, the hidden network.
    pub more: MoreReports,
}

/// What the Bluetooth service knows of and found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BtFound {
    /// Bluetooth devices from the last `bluetooth.devices` (at most [`MAX_BT_DEVICES`]).
    pub devices: Vec<ultar_bus::messages::bluetooth::Device>,
    /// A Bluetooth scan ran since the desktop started (`bluetooth.state` said `scanning`).
    pub searched: bool,
}

/// Further answers the shell keeps (the sound page, the start surface, the hidden network).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MoreReports {
    /// Audio outputs (id, name as it is read, active) from the last `audio.outputs`.
    pub outputs: Vec<(String, String, bool)>,
    /// The day whose appointments the calendar service did not say when it was asked.
    pub day_unread: Option<(u16, u8, u8)>,
    /// The signed-in person's name from the account service (`None`: not asked or no
    /// answer – the session's name is shown).
    pub account: Option<String>,
    /// The account service was asked for the name (once per run).
    pub account_asked: bool,
    /// The microphone's level (`audio.level`, 0–100) while the sound page watches it.
    pub mic_level: Option<u8>,
    /// When the level was last asked for (`audio.watch_level`, renewed within its lease).
    pub level_watched: Option<u64>,
    /// What is wrong with the typed hidden network (shown at its field until the next try).
    pub hidden_problem: Option<ultar_netui::join::HiddenProblem>,
}

/// What the power menu is built from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PowerReports {
    /// `power.actions`.
    pub actions: Option<PowerActions>,
    /// `session.state`.
    pub session: Option<SessionState>,
    /// A sign-out, restart or power off that waits for the windows to close.
    pub leaving: Option<super::leave::Leave>,
    /// How many people have an account (`account.users`).
    pub accounts: usize,
}

impl Services {
    /// The settings id of the display on `connector` when its brightness can be set.
    pub fn brightness_of(&self, connector: &str) -> Option<String> {
        let mut displays = self.displays.iter();
        displays
            .find(|o| o.brightness && o.connector.eq_ignore_ascii_case(connector))
            .map(|o| o.id.clone())
    }

    /// Keeps the drives of `drives` that can be pulled out, at most [`MAX_DRIVES`].
    pub fn set_drives(&mut self, mut drives: Vec<Mounted>) {
        drives.retain(|d| d.kind.removable());
        drives.truncate(MAX_DRIVES);
        self.drives = Some(drives);
    }

    /// Keeps the events of a day, at most [`MAX_EVENTS`], by start time.
    pub fn set_day(&mut self, date: (u16, u8, u8), mut events: Vec<DayEvent>) {
        events.sort_by_key(|e| e.start_minute);
        events.truncate(MAX_EVENTS);
        self.day = Some((date, events));
        self.more.day_unread = None;
    }

    /// Keeps the Bluetooth devices, at most [`MAX_BT_DEVICES`].
    pub fn set_bt_devices(&mut self, mut devices: Vec<ultar_bus::messages::bluetooth::Device>) {
        devices.truncate(MAX_BT_DEVICES);
        self.bt_found.devices = devices;
    }

    /// The Bluetooth device `id`, when it is known.
    pub fn bt_device(&self, id: &str) -> Option<&ultar_bus::messages::bluetooth::Device> {
        self.bt_found.devices.iter().find(|d| d.id == id)
    }

    /// Keeps the outputs, at most [`MAX_OUTPUTS`].
    pub fn set_outputs(&mut self, mut outputs: Vec<(String, String, bool)>) {
        outputs.truncate(MAX_OUTPUTS);
        self.more.outputs = outputs;
    }

    /// The same from the sound service's answer: each by the name it is read with.
    pub fn outputs_said(&mut self, outputs: Vec<Output>, tr: &Translator) {
        let named = outputs.into_iter();
        let named = named.map(|o| (o.id, o.name.text(tr), o.active));
        self.set_outputs(named.collect());
    }

    /// The power menu's entries that work now: (suspend, restart, power off, sign out).
    pub fn power_entries(&self) -> (bool, bool, bool, bool) {
        let p = self.power.actions.as_ref();
        (
            p.is_some_and(|p| p.suspend),
            p.is_some_and(|p| p.restart),
            p.is_some_and(|p| p.power_off),
            self.power.session.is_some(),
        )
    }
}

impl PowerReports {
    /// Whether "Switch user" leads anywhere: somebody else has an account.
    pub fn can_switch_user(&self) -> bool {
        self.session.is_some() && self.accounts > 1
    }

    /// Whose session is in front (`None`: the session service has not said).
    pub fn front(&self) -> Option<Option<&str>> {
        self.session.as_ref().map(|s| s.user.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::volumes::DriveKind;

    #[test]
    fn only_drives_that_can_be_pulled_out_are_kept() {
        // befund N1: the Ultar kernel's own mounts of the built-in NVMe disks
        let drive = |name: &str, kind| Mounted {
            id: format!("kern:{name}"),
            name: name.into(),
            uri: format!("file:///media/{name}"),
            internal: true,
            kind,
            ..Mounted::default()
        };
        let mut s = Services::default();
        s.set_drives(vec![
            drive("nvme0n1-2048", DriveKind::Disk),
            drive("nvme1n1-233676800", DriveKind::Disk),
            drive("usb0-0", DriveKind::Usb),
            drive("sd0-8192", DriveKind::Card),
        ]);
        let kept: Vec<_> = s.drives.iter().flatten().map(|d| d.name.as_str()).collect();
        assert_eq!(kept, ["usb0-0", "sd0-8192"]);
    }

    fn event(id: u64, start: u16) -> DayEvent {
        DayEvent {
            id,
            start_minute: start,
            duration_minutes: 30,
            title: format!("e{id}"),
        }
    }

    #[test]
    fn reports_are_bounded_and_ordered() {
        let mut s = Services::default();
        assert_eq!(s.power_entries(), (false, false, false, false));
        s.set_day(
            (2026, 11, 24),
            (0..20).map(|i| event(i, 1000 - i as u16)).collect(),
        );
        let (_, events) = s.day.as_ref().unwrap();
        assert_eq!(events.len(), MAX_EVENTS);
        assert!(events
            .windows(2)
            .all(|w| w[0].start_minute <= w[1].start_minute));
        let drive = |i: u32| Mounted {
            id: i.to_string(),
            name: "USB".into(),
            uri: format!("file:///media/{i}"),
            internal: false,
            kind: DriveKind::Usb,
            ..Mounted::default()
        };
        s.set_drives((0..40).map(drive).collect());
        assert_eq!(s.drives.as_ref().map(Vec::len), Some(MAX_DRIVES));
        s.power.actions = Some(PowerActions {
            suspend: false,
            restart: true,
            power_off: true,
            needs_admin: false,
        });
        s.power.session = Some(SessionState {
            user: Some("anas".into()),
            signed_in: vec!["anas".into()],
        });
        assert_eq!(s.power_entries(), (false, true, true, true));
        let net = |i: u8| ultar_bus::messages::net::NetworkInfo {
            ssid: format!("n{i}"),
            bssid: String::new(),
            signal_percent: i,
            frequency_mhz: 2412,
            security: ultar_bus::messages::net::WifiSecurity::Open,
            known: false,
            joinable: true,
            connected: false,
        };
        s.wifi.set_networks((0..100).map(net).collect());
        assert_eq!(s.wifi.networks.as_ref().map(Vec::len), Some(48));
        s.wifi.set_known((0..100).map(|i| i.to_string()).collect());
        assert_eq!(s.wifi.known.len(), crate::model::wifi::MAX_KNOWN);
        assert!(Call::Join("x".into(), None, true).is_slow() && Call::Networks.is_slow());
        assert!(!Call::Known.is_slow() && !Call::Disconnect.is_slow());
    }

    #[test]
    fn only_a_display_whose_brightness_can_be_set_gets_the_slider() {
        use ultar_bus::messages::display_service::{Mode, Output};
        let mode = Mode {
            width: 1920,
            height: 1080,
            refresh_mhz: 60_000,
        };
        let output = |id: &str, connector: &str, brightness| Output {
            id: id.into(),
            connector: connector.into(),
            name: String::new(),
            internal: false,
            diagonal_tenths: 0,
            preferred: mode,
            current: mode,
            modes: vec![mode],
            hdr: false,
            brightness,
            profiles: Vec::new(),
        };
        let mut svc = Services::default();
        assert_eq!(svc.brightness_of("eDP-1"), None);
        svc.displays = vec![
            output("BOE-1", "edp-1", true),
            output("DEL-2", "dp-1", false),
        ];
        assert_eq!(svc.brightness_of("eDP-1").as_deref(), Some("BOE-1"));
        assert_eq!(svc.brightness_of("DP-1"), None);
    }
}
