//! What each operable node of the phone shell means.

use crate::model::quick::Toggle;

/// A click (tap) on the phone shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    /// Lock screen: unlock (the platform asks for the password, PIN or fingerprint).
    Unlock,
    /// Lock screen: emergency call.
    Emergency,
    /// Lock screen: torch.
    Torch,
    /// Lock screen: camera (works without unlocking).
    Camera,
    /// Status bar: open the quick settings.
    Status,
    /// Home: the search field.
    Search,
    /// Home: voice search (the assistant). Without a model of its own the helper's sheet
    /// opens with the model card first (board CompactHelperModel).
    Voice,
    /// Helper sheet: the size of the model (`model.tier`, index of the offered sizes).
    ModelTier(usize),
    /// Helper sheet: install the chosen size (`model.install`).
    ModelInstall,
    /// Helper sheet: close the card for now (`model.later`).
    ModelLater,
    /// Helper sheet: send the handbook's question (`manual.ask`, the person's tap).
    AskSend,
    /// The helper's page (its figure, the button beside the search).
    Helper,
    /// Helper's page: send what is in the field (`helper.send`).
    HelperSend,
    /// Helper's page: stop the request that runs (`helper.stop`).
    HelperStop,
    /// Helper's page: an example goes into the field (its number).
    HelperExample(usize),
    /// Helper's page: Settings › Assistant.
    HelperSettings,
    /// What the helper proposes (its number): "Do it" (`true`) or "Not now".
    HelperProposal(u64, bool),
    /// An app of the grid, the dock, the search or the recents.
    App(String),
    /// An entry of an app's menu (long press on the grid, the dock, a folder, "All apps"):
    /// the app and the entry ([`crate::model::home::menu`]).
    AppMenu(String, u32),
    /// Home: "All apps".
    AllApps,
    /// Home: a folder.
    Folder(u32),
    /// Home: a page dot.
    Page(usize),
    /// Navigation bar: recent apps.
    Recents,
    /// Navigation bar: home screen.
    Home,
    /// Navigation bar: back.
    Back,
    /// Quick settings: a switch.
    Toggle(Toggle),
    /// Quick settings: the "more" part of a large tile (its settings page).
    ToggleMore(Toggle),
    /// Quick settings: open Settings.
    Settings,
    /// Quick settings: power menu.
    Power,
    /// Quick settings: dismiss one notification.
    Dismiss(u64),
    /// Quick settings: clear all notifications.
    ClearAll,
    /// Quick settings: a button of a notification (its number, what the button does: the app may
    /// post the notification anew with other buttons).
    NoteAction(u64, String),
    /// Recents: close one app.
    CloseRecent(String),
    /// Recents: close all.
    ClearRecents,
    /// Power menu: restart.
    PowerRestart,
    /// Power menu: power off.
    PowerOff,
    /// Power menu: lock the screen now.
    LockNow,
    /// Power menu: sign out (the open apps are named first), and the answer "yes".
    SignOut,
    /// Power menu: close it.
    PowerCancel,
    /// The strip while an ending waits for the apps: nothing ends.
    Stay,
    /// The strip: end it with the apps still open.
    Anyway,
    /// Sign-in: check the typed password or PIN.
    Submit,
    /// Sign-in: password ↔ PIN.
    Method,
    /// Sign-in: back to the cover.
    SignInBack,
    /// Sign-in: another person (their place in the list of accounts).
    SignInUser(usize),
    /// Continue this app on another device (recent apps; the quick tile's arrow: the app
    /// in front).
    MeshSend(String),
    /// The choice: this device.
    MeshChoose(usize),
    /// The choice: send to the chosen device.
    MeshConfirm,
    /// The choice: cancel.
    MeshCancel,
    /// The choice: back to the page before (the arrow of the header).
    MeshBack,
    /// A notice: take the waiting offer back.
    MeshOfferCancel,
    /// A notice: send again.
    MeshRetry,
    /// A notice: open the file that arrived.
    MeshOpen,
    /// A notice: close it.
    MeshNoticeClose,
    /// Quick settings: "Stop" beside an app that uses a sensor (its windows close).
    StopSensor(String),
    /// Another device sees this screen: end it (the pill, "Stop" in the quick settings).
    ViewStop,
    /// Quick settings: the security line (Settings › Security).
    Security,
    /// Wi-Fi list: a network row (by name).
    Network(String),
    /// Wi-Fi list: back to the tiles.
    PanelBack,
    /// Wi-Fi list: look for networks again.
    WifiScan,
    /// Wi-Fi list: switch Wi-Fi on (the way out of "off").
    WifiOn,
    /// Wi-Fi list: every setting of Wi-Fi (Settings › Wi-Fi).
    WifiSettings,
    /// Password step: join with the typed password.
    WifiJoin,
    /// Password step: cancel.
    WifiCancel,
    /// Password step: "save this network".
    WifiRemember,
}
