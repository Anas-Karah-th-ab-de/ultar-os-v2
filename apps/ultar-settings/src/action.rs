//! What a clickable element means (the action ids of `docs/referenz/CLICKS.md`) and the registry
//! that maps widget nodes to them.

#[path = "action_net.rs"]
mod net;
pub use net::NetAct;

use crate::state::SubPage;
use ultar_bus::messages::account_service::AccountService;
use ultar_ui::ui::NodeId;

/// A clickable element of the app, by its CLICKS.md action (plus which one of several).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act {
    /// `settings.search`.
    Search,
    /// `settings.area` (index into [`crate::areas::AREAS`]).
    Area(usize),
    /// `settings.back` (compact: area page → list of areas).
    Back,
    /// `display.select` (index of the display).
    DisplaySelect,
    /// `display.identify`.
    DisplayIdentify,
    /// `display.detect`.
    DisplayDetect,
    /// `display.mode` (radio group: extend, mirror, single).
    DisplayMode,
    /// Row "Mirrored displays": check box of display `n` (shown with 3+ displays in mirror).
    DisplayMirrorPick(usize),
    /// Row "Display that stays on" (mode "only one display").
    DisplaySingle,
    /// `display.nightlight`.
    DisplayNightlight,
    /// `display.nightlight.more`.
    DisplayNightlightMore,
    /// `display.remember`.
    DisplayRemember,
    /// `display.bar`.
    DisplayBar,
    /// `display.lid`.
    DisplayLid,
    /// Button "Make this the main display" (§13 no. 64).
    DisplayMakePrimary,
    /// `display.resolution`.
    DisplayResolution,
    /// `display.scale`.
    DisplayScale,
    /// `display.refresh`.
    DisplayRefresh,
    /// `display.orientation`.
    DisplayOrientation,
    /// `display.hdr`.
    DisplayHdr,
    /// `display.profile`.
    DisplayProfile,
    /// `display.brightness`.
    DisplayBrightness,
    /// `display.autobrightness` (only with a light sensor).
    DisplayAutoBrightness,
    /// Night light page: schedule choice.
    NightSchedule,
    /// Night light page: warmth slider.
    NightWarmth,
    /// Night light page: back to Displays.
    NightBack,
    /// `drivers.alt` of device row `n`.
    DriverAlt(usize),
    /// `drivers.rollback` of device row `n`.
    DriverRollback(usize),
    /// `drivers.plan` of device row `n`.
    DriverPlan(usize),
    /// `drivers.fw.check`.
    FirmwareCheck,
    /// `drivers.fw.usb`.
    FirmwareUsb,
    /// `updates.download`: download the release the check found.
    UpdateDownload,
    /// `updates.install`: install the downloaded release.
    UpdateInstall,
    /// `drivers.selftest`.
    SelfTest,
    /// `account.back`.
    AccountBack,
    /// `account.username`.
    AccountUser,
    /// `account.password`.
    AccountPassword,
    /// `account.show`.
    AccountShow,
    /// `account.portal`: sign in with the KM account (company portal).
    AccountPortal,
    /// `account.portal.cancel`: stop the waiting sign-in.
    AccountPortalCancel,
    /// `account.server`.
    AccountServer,
    /// `account.copy`.
    AccountCopy,
    /// `account.qr`.
    AccountQr,
    /// `account.service`.
    AccountServiceSwitch(AccountService),
    /// `account.changepw`.
    AccountChangePassword,
    /// `account.signout`.
    AccountSignOut,
    /// `account.delete`.
    AccountDelete,
    /// `account.device.signout` of device `n`.
    AccountDeviceSignOut(usize),
    /// `account.device.remove` of device `n`.
    AccountDeviceRemove(usize),
    /// Bluetooth page: the search switch.
    BtScan,
    /// Bluetooth page: device `n` (in the order shown): pair a found one, connect a paired
    /// one, disconnect a connected one.
    BtPair(usize),
    /// Bluetooth page: remove paired device `n` (in the order shown).
    BtForget(usize),
    /// Bluetooth page: the radio switch (`bluetooth.set`).
    BtRadio,
    /// Wi-Fi page: the radio switch.
    WifiRadio,
    /// Wi-Fi page: leave the connected network.
    WifiDisconnect,
    /// Wi-Fi page: join network `n` (in the order shown below the connected one).
    WifiJoin(usize),
    /// Wi-Fi page: forget saved network `n` (in the order shown).
    WifiForget(usize),
    /// Wi-Fi page: search for networks again.
    WifiRescan,
    /// Wi-Fi page without adapter: the way out to Settings › Network (the cable).
    WifiWired,
    /// Wi-Fi password dialog: save the network and connect to it automatically.
    WifiRemember,
    /// Wi-Fi page: "Add a hidden network" (name, security, password).
    WifiHidden,
    /// Hidden-network dialog: the security.
    WifiHiddenSecurity,
    /// Wi-Fi page: "connect automatically" of saved network `n` (in the order shown).
    WifiAuto(usize),
    /// Network page: ask the DHCP server of wired interface `n` again.
    NetRenew(usize),
    /// Network page: airplane mode.
    NetAirplane,
    /// Network page: "Fixed address…" of wired interface `n`.
    NetIpv4(usize),
    /// Network page: back to an automatic address (DHCP) for wired interface `n`.
    NetDhcp(usize),
    /// Network page: keep the changed address (before it is taken back).
    NetKeep,
    /// Network page: take the changed address back now.
    NetRevert,
    /// Network page: "Fixed address…" (IPv6) of wired interface `n`.
    NetIpv6(usize),
    /// Network page: an automatic IPv6 address again for wired interface `n`.
    NetIpv6Auto(usize),
    /// Network page: sharing the internet on or off.
    NetShare,
    /// Network page: the port the guests are at.
    NetSharePort,
    /// Network page: guests may reach this device's network.
    NetShareLan,
    /// Network page: sharing starts with the device.
    NetShareStart,
    /// Network page: the band of the guests' Wi-Fi.
    NetShareBand,
    /// Network page: name and password of the guests' Wi-Fi.
    NetShareWifi,
    /// Network page: the password of the guests' Wi-Fi is shown, or hidden again.
    NetSharePassword,
    /// Sound page: the output.
    SoundOutput,
    /// Sound page: the volume of the output.
    SoundVolume,
    /// Sound page: mute.
    SoundMute,
    /// Sound page: the microphone.
    SoundInput,
    /// Sound page: the volume of app `n` (in the order shown).
    SoundApp(usize),
    /// Sound page: the microphone's level (shown, not clicked).
    SoundLevel,
    /// Sound page: the output of calls.
    SoundCallOutput,
    /// Sound page: the microphone of calls.
    SoundCallInput,
    /// Sound page: the output of app `n` (in the order shown).
    SoundAppOutput(usize),
    /// Enter (or replace) the key of the cloud model.
    CloudKey,
    /// Forget the key of the cloud model.
    CloudClear,
    /// Forget the list of what the helper did.
    HelperForget,
    /// Open Assistant › Routines (a row of the Assistant page; no board yet).
    FlowsOpen,
    /// `assistant.back`: from Routines back to the Assistant page.
    FlowsBack,
    /// `assistant.flow.new`.
    FlowNew,
    /// `assistant.flow.toggle` of routine `n`.
    FlowToggle(usize),
    /// `assistant.flow.open` of routine `n`.
    FlowOpen(usize),
    /// `assistant.flow.trigger` (the radio group of the dialog "New routine").
    FlowTrigger,
    /// `assistant.flow.folder`: choose the watched folder (the picker opens).
    FlowFolder,
    /// `assistant.flow.cancel`.
    FlowCancel,
    /// `assistant.flow.next`.
    FlowNext,
    /// Choose the provider of the cloud model.
    CloudProvider,
    /// Choose the model.
    CloudModel,
    /// Type the address of the provider.
    CloudAddress,
    /// Voice control on or off.
    VoiceToggle,
    /// Choose the speech language.
    VoiceLanguage,
    /// Choose the speech-to-text model.
    VoiceModel,
    /// Record the next training take of what is trained (0 wake word, 1 secret word, 2 voice).
    VoiceTrain(usize),
    /// Forget the training of what is trained (same numbers).
    VoiceForget(usize),
    /// Test whether the wake word is heard.
    VoiceTest,
    /// Install the model pack `n` (in the order shown).
    ModelInstall(usize),
    /// Look at the drives for model packs again.
    ModelScan,
    /// Remove the installed model pack `n` (in the order shown).
    ModelRemove(usize),
    /// Assistant: open "What the helper knows".
    MemoryOpen,
    /// "What the helper knows": back to Settings › Assistant.
    MemoryBack,
    /// Change entry `n` (notes first, then tasks, in the order shown).
    MemoryEdit(usize),
    /// The text field of the entry being changed.
    MemoryField,
    /// Save the changed entry.
    MemorySave,
    /// Leave the entry unchanged.
    MemoryCancel,
    /// Forget entry `n` (same numbers as [`Act::MemoryEdit`]).
    MemoryForget(usize),
    /// Forget every note and task.
    MemoryForgetAll,
    /// Show only what is on ring `n` (`view::memory_rings::RINGS`); again: everything.
    MemoryRing(usize),
    /// Show everything again, not only one ring.
    MemoryRingAll,
    /// Mesh on or off.
    MeshToggle,
    /// Copy this device's id.
    MeshCopy,
    /// Choose the folder for received files (the picker opens).
    MeshInbox,
    /// About: copy the device code.
    AboutCopy,
    /// About: copy the IMEI.
    AboutCopyImei,
    /// Show a pairing code.
    MeshPair,
    /// Open the page of the paired device with this index.
    MeshDevice(usize),
    /// Type the code of the nearby device with this index.
    MeshNearPair(usize),
    /// Unpair the n-th refused device (it has no page of its own).
    MeshForget(usize),
    /// Back from a device's page.
    MeshBack,
    /// The right with this index ([`crate::state::mesh::GRANTS`]).
    MeshGrant(usize),
    /// Unpair the open device.
    MeshUnpair,
    /// The pairing dialog on a phone: read another device's QR code with the camera.
    MeshScan,
    /// Apps from other systems: open the page of app `n`.
    ForeignApp(usize),
    /// Back from an app's page.
    ForeignBack,
    /// The open app's internet.
    ForeignInternet,
    /// The open app's local network.
    ForeignLan,
    /// The open app's microphone (apps of Linux and Windows; Android apps ask themselves).
    ForeignMicrophone,
    /// The open app's folder `n` ([`crate::state::foreign::FOLDERS`]).
    ForeignFolder(usize),
    /// The open Android app's permission `n` (of the ones it declares).
    ForeignAndroid(usize),
    /// Keep the open app's data when it is removed.
    ForeignKeep,
    /// Remove the open app.
    ForeignRemove,
    /// Update the Linux area.
    ForeignUpdate,
    /// A row of a generic settingsd panel (index into the shown items).
    PanelItem(usize),
    /// A place row of a generic panel: forget the chosen file or folder(s).
    PanelItemClear(usize),
    /// Users: "Add user".
    UserAdd,
    /// Users: remove user `n`.
    UserRemove(usize),
    /// Users: new password for user `n`.
    UserPassword(usize),
    /// Users: the "Administrator" switch of user `n`.
    UserAdmin(usize),
    /// Users: change the name shown for user `n`.
    UserRename(usize),
    /// Users: choose a picture for user `n` (in Files).
    UserPicture(usize),
    /// Users: the "Sign in automatically" switch of user `n`.
    UserAutoLogin(usize),
    /// Apps: the switch of permission `1` of app `0` (off takes it back).
    AppRevoke(usize, usize),
    /// Privacy & security: take change `n` of the history back.
    HistoryUndo(usize),
    /// Privacy & security: forbid packages without a signature again.
    ForbidUnsigned,
    /// Privacy & security: open Updates (install, restart, try again).
    OpenUpdates,
    /// A field of an open dialog (index).
    DialogField(usize),
    /// The confirming button of the open dialog.
    DialogOk,
    /// The cancelling button of the open dialog.
    DialogCancel,
    /// The second choice of the open dialog (Users: delete the files too).
    DialogAlt,
    /// A setting found by the search: row `n` of the results (opens its page, highlights it).
    SearchRow(usize),
    /// Suggestion `n` of an empty search.
    SearchSuggest(usize),
    /// A state card of the start page: opens area `n`.
    HomeCard(usize),
    /// "Show all" under the last changes, the link on Privacy: opens "What changed?".
    OpenHistory,
    /// Breadcrumb `n` of a page below an area: 0 the start page, 1 the area.
    Crumb(usize),
    /// "Solve a problem" at the end of an area page.
    Troubleshoot,
    /// The fix of check `n` of the problem solver.
    FixStep(usize),
    /// Opens a page below the open area (its row on the area's page).
    OpenPage(SubPage),
    /// From such a page back to its area.
    PageBack,
    /// Developer access: "Allow a key…".
    SshAdd,
    /// Developer access: take back key `n` (in the order shown).
    SshRemove(usize),
    /// Test your application: its address.
    TestAddress,
    /// Test your application: more ports.
    TestPorts,
    /// Test your application: "Test".
    TestStart,
    /// Test your application: "Stop".
    TestStop,
    /// Test your application: show or hide the decisions of the gate.
    TestJournal,
    /// Cloud model: the most requests a day.
    CloudRequests,
    /// Cloud model: the most tokens a month.
    CloudTokens,
    /// Notifications of the open app: its switch `n` ([`crate::view::notify_app::KINDS`]).
    NotifyApp(usize),
    /// Network: rules, sign-in, VPN, sharing; an app's networks.
    Net(NetAct),
}

impl Act {
    /// The CLICKS.md action id of the element (`None` for elements the boards do not show).
    pub fn id(self) -> Option<&'static str> {
        self.system_id().or_else(|| self.service_id())
    }

    /// The id of an element of the system pages (search, display, drivers).
    fn system_id(self) -> Option<&'static str> {
        Some(match self {
            Act::Search => "settings.search",
            Act::Area(_) => "settings.area",
            Act::Back => "settings.back",
            Act::DisplaySelect => "display.select",
            Act::DisplayIdentify => "display.identify",
            Act::DisplayDetect => "display.detect",
            Act::DisplayMode => "display.mode",
            Act::DisplayNightlight => "display.nightlight",
            Act::DisplayNightlightMore => "display.nightlight.more",
            Act::DisplayRemember => "display.remember",
            Act::DisplayBar => "display.bar",
            Act::DisplayLid => "display.lid",
            Act::DisplayResolution => "display.resolution",
            Act::DisplayScale => "display.scale",
            Act::DisplayRefresh => "display.refresh",
            Act::DisplayOrientation => "display.orientation",
            Act::DisplayHdr => "display.hdr",
            Act::DisplayProfile => "display.profile",
            Act::DisplayBrightness => "display.brightness",
            Act::DisplayAutoBrightness => "display.autobrightness",
            Act::DriverAlt(_) => "drivers.alt",
            Act::DriverRollback(_) => "drivers.rollback",
            Act::DriverPlan(_) => "drivers.plan",
            Act::FirmwareCheck => "drivers.fw.check",
            Act::FirmwareUsb => "drivers.fw.usb",
            Act::SelfTest => "drivers.selftest",
            _ => return None,
        })
    }

    /// The id of an element of the service pages (account, assistant, mesh, foreign apps).
    fn service_id(self) -> Option<&'static str> {
        Some(match self {
            Act::AccountBack => "account.back",
            Act::AccountUser => "account.username",
            Act::AccountPassword => "account.password",
            Act::AccountShow => "account.show",
            Act::AccountPortal => "account.portal",
            Act::AccountPortalCancel => "account.portal.cancel",
            Act::AccountServer => "account.server",
            Act::AccountCopy => "account.copy",
            Act::AccountQr => "account.qr",
            Act::AccountServiceSwitch(_) => "account.service",
            Act::AccountChangePassword => "account.changepw",
            Act::AccountSignOut => "account.signout",
            Act::AccountDelete => "account.delete",
            Act::AccountDeviceSignOut(_) => "account.device.signout",
            Act::AccountDeviceRemove(_) => "account.device.remove",
            Act::MeshToggle => "mesh.toggle",
            Act::MeshCopy => "mesh.copy",
            Act::MeshInbox => "mesh.inbox",
            Act::MeshPair => "mesh.pair",
            Act::MeshDevice(_) => "mesh.device",
            Act::MeshNearPair(_) => "mesh.near.pair",
            Act::MeshBack => "mesh.back",
            Act::MeshGrant(_) => "mesh.right",
            Act::MeshUnpair | Act::MeshForget(_) => "mesh.unpair",
            Act::MeshScan => "mesh.pair.scan",
            Act::ForeignApp(_) => "foreign.app",
            Act::ForeignBack => "foreign.back",
            Act::ForeignInternet => "foreign.internet",
            Act::ForeignLan => "foreign.lan",
            Act::ForeignMicrophone => "foreign.microphone",
            Act::ForeignFolder(_) => "foreign.folder",
            Act::ForeignAndroid(_) => "foreign.android",
            Act::ForeignKeep => "foreign.keep",
            Act::ForeignRemove => "foreign.remove",
            Act::ForeignUpdate => "foreign.update",
            _ => return self.assistant_id(),
        })
    }

    /// The id of an element of the assistant's pages (models, cloud, routines, memory).
    fn assistant_id(self) -> Option<&'static str> {
        Some(match self {
            Act::CloudKey => "assistant.cloud.key",
            Act::CloudClear => "assistant.cloud.clear",
            Act::HelperForget => "assistant.helper.forget",
            Act::FlowsBack => "assistant.back",
            Act::FlowNew => "assistant.flow.new",
            Act::FlowToggle(_) => "assistant.flow.toggle",
            Act::FlowOpen(_) => "assistant.flow.open",
            Act::FlowTrigger => "assistant.flow.trigger",
            Act::FlowFolder => "assistant.flow.folder",
            Act::FlowCancel => "assistant.flow.cancel",
            Act::FlowNext => "assistant.flow.next",
            Act::CloudProvider => "assistant.cloud.provider",
            Act::CloudModel => "assistant.cloud.model",
            Act::CloudAddress => "assistant.cloud.address",
            Act::ModelInstall(_) => "assistant.models.install",
            Act::ModelScan => "assistant.models.scan",
            Act::ModelRemove(_) => "model.remove",
            Act::MemoryBack => "assistant.back",
            Act::MemoryEdit(_) => "assistant.memory.edit",
            Act::MemoryField => "assistant.memory.field",
            Act::MemorySave => "assistant.memory.save",
            Act::MemoryCancel => "assistant.memory.cancel",
            Act::MemoryForget(_) => "assistant.memory.forget",
            Act::MemoryForgetAll => "assistant.memory.clear",
            Act::MemoryRing(_) => "assistant.memory.ring",
            Act::MemoryRingAll => "assistant.memory.ring.all",
            _ => return self.page_id(),
        })
    }

    /// The id of an element of the pages below an area (drafts of wave 4).
    fn page_id(self) -> Option<&'static str> {
        Some(match self {
            Act::OpenPage(SubPage::Developer) => "sharing.developer",
            Act::OpenPage(SubPage::AppTest) => "sharing.apptest",
            Act::OpenPage(SubPage::NotifyApp(_)) => "notifications.app",
            Act::OpenPage(SubPage::NetRules) => "network.rules",
            Act::OpenPage(SubPage::NetVpn) => "network.vpn",
            Act::Net(act) => act.id(),
            Act::AppRevoke(..) => "apps.permission",
            Act::NotifyApp(_) => "notifications.app.set",
            Act::PageBack => "settings.page.back",
            Act::SshAdd => "sharing.key.add",
            Act::SshRemove(_) => "sharing.key.remove",
            Act::TestAddress => "sharing.apptest.address",
            Act::TestPorts => "sharing.apptest.ports",
            Act::TestStart => "sharing.apptest.start",
            Act::TestStop => "sharing.apptest.stop",
            Act::TestJournal => "sharing.apptest.journal",
            Act::CloudRequests => "assistant.cloud.requests",
            Act::CloudTokens => "assistant.cloud.tokens",
            Act::NetIpv6(_) => "network.ipv6.fixed",
            Act::NetIpv6Auto(_) => "network.ipv6.auto",
            Act::NetShare => "network.share",
            Act::NetSharePort => "network.share.port",
            Act::NetShareLan => "network.share.lan",
            Act::NetShareStart => "network.share.start",
            Act::NetShareBand => "network.share.band",
            Act::NetShareWifi => "network.share.wifi",
            Act::NetSharePassword => "network.share.password",
            Act::SoundCallOutput => "sound.call.output",
            Act::SoundCallInput => "sound.call.input",
            Act::SoundAppOutput(_) => "sound.app.output",
            _ => return None,
        })
    }
}

/// Most registered nodes (every clickable of a page plus the sidebar).
pub const MAX_REGISTERED: usize = 512;

/// Node → action map of the widget tree currently shown.
#[derive(Debug, Default, Clone)]
pub struct Registry {
    entries: Vec<(NodeId, Act)>,
}

impl Registry {
    /// Remembers that `node` stands for `act` (silently ignores entries beyond the limit,
    /// which the view never reaches: pages hold far fewer clickables).
    pub fn add(&mut self, node: NodeId, act: Act) {
        if self.entries.len() < MAX_REGISTERED {
            self.entries.push((node, act));
        }
    }

    /// The action of a node.
    pub fn act(&self, node: NodeId) -> Option<Act> {
        self.entries
            .iter()
            .find(|(n, _)| *n == node)
            .map(|(_, a)| *a)
    }

    /// The node of an action (first one).
    pub fn node(&self, act: Act) -> Option<NodeId> {
        self.entries
            .iter()
            .find(|(_, a)| *a == act)
            .map(|(n, _)| *n)
    }

    /// Every entry in registration order.
    pub fn entries(&self) -> &[(NodeId, Act)] {
        &self.entries
    }

    /// Forgets every entry whose node satisfies `gone` (the nodes were removed).
    pub fn retain(&mut self, mut keep: impl FnMut(NodeId, Act) -> bool) {
        self.entries.retain(|(n, a)| keep(*n, *a));
    }
}
