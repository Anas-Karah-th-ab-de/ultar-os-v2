//! Widget trees of the desktop, built from `ultar-ui` bricks and widgets only, with the
//! geometry of the boards (`design/boards/gen.py`: `bottombar`, `sheet`, `qt`, `notif`,
//! the overview and the projection panel). Every operable node is registered with a
//! [`Target`]: what it means for the shell.

pub mod apps;
pub mod banners;
pub mod bar;
pub mod beside;
pub mod bluetooth;
pub mod calendar;
pub mod clips;
pub mod desk;
pub mod dock;
pub mod figure;
pub mod fitted;
pub mod geometry;
pub mod helper;
pub mod helper_model;
pub mod helper_steps;
pub mod leave;
pub mod menu;
pub mod mesh_list;
pub mod mesh_send;
pub mod mesh_toasts;
pub mod metrics;
pub mod note;
pub mod overview;
pub mod projection;
pub mod quick;
pub mod sound;
pub mod start;
pub mod start_parts;
pub mod wallpaper;
pub mod watched;
pub mod wifi;

use crate::model::quick::{PowerMode, TileId};
use crate::model::search::Hit;
use geometry::Placement;
use ultar_i18n::{Lang, Translator};
use ultar_ui::geom::Size;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, Space, ThemeKind};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Card, Scroll};

/// What an operable node means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Helper sheet: send the request.
    HelperSend,
    /// Helper sheet: an example request of the empty conversation; it fills the field.
    HelperSuggest(usize),
    /// Helper sheet: stop waiting for the answer.
    HelperStop,
    /// Helper sheet: open Settings › Assistant.
    HelperSettings,
    /// Helper sheet: the whole log of what the helper did (Settings › Assistant).
    HelperLog,
    /// Helper sheet: the tabs of the quick question.
    HelperMode,
    /// Helper sheet: incognito on or off.
    HelperIncognito,
    /// Helper sheet: "What is on the screen?" (looks once, after the system dialog).
    HelperLook,
    /// Helper sheet, model card: the size of the language model (`model.tier`).
    ModelTier,
    /// Helper sheet, model card: install the chosen size (`model.install`).
    ModelInstall,
    /// Helper sheet, model card: remove the installed model (`model.remove`).
    ModelRemove,
    /// Helper sheet, model card: close it for now (`model.later`).
    ModelLater,
    /// The helper's figure above every window: a click opens the sheet, a drag moves it.
    HelperFigure,
    /// Quick settings: open the helper (`qs.assistant`).
    Assistant,
    /// Bar: trash.
    Trash,
    /// Bar: the start button (the start surface; its menu is the quick menu of Super+X).
    Start,
    /// Start: a pinned app (open; menu: release, move; drag onto another to reorder).
    StartPin(String),
    /// Start: show every app (in groups).
    StartAll,
    /// Start: back to the pinned and recent items.
    StartHome,
    /// Start: an entry of "Recent" (index into `model::start::recent`).
    Recent(usize),
    /// Start: the person (Settings › Accounts).
    StartUser,
    /// Top bar and dock: overview.
    Overview,
    /// Bar: all apps.
    AllApps,
    /// Bar: search (opens the overview search).
    Search,
    /// Bar: the tile of an app (index of `Desktop::bar_apps`).
    App(usize),
    /// Bar: input language.
    Keyboard,
    /// Bar: status (quick settings).
    Status,
    /// Bar: clock (calendar and notifications).
    Clock,
    /// Bar: the shield (Settings › Privacy & security; a dot when a line needs the person).
    Shield,
    /// Bar: who records (camera, microphone, screen); opens the list with "Stop".
    Recording,
    /// Lock screen: the line "Encrypted · start chain checked" (not clickable; shown only
    /// when proven).
    LockSecured,
    /// Lock screen: the line "SSH access on" (not clickable; while the developer access is on).
    LockSsh,
    /// Quick settings: the switch part of a tile.
    Tile(TileId),
    /// Quick settings: the "choose" part of a tile.
    TileMore(TileId),
    /// Quick settings: back to the tiles.
    QuickBack,
    /// Quick settings: one of the power modes.
    PowerModeChoice(PowerMode),
    /// Quick settings: volume slider.
    Volume,
    /// Quick settings: output device.
    Output,
    /// Quick settings: brightness slider.
    Brightness,
    /// Quick settings: battery (Settings > Power).
    Battery,
    /// Quick settings: screenshot.
    Screenshot,
    /// Quick settings: Settings.
    Settings,
    /// Quick settings: lock.
    Lock,
    /// Quick settings, all apps: power menu.
    Power,
    /// Calendar: do not disturb.
    Dnd,
    /// Calendar: clear all notifications.
    ClearAll,
    /// Calendar: undo "clear all".
    Undo,
    /// Calendar: dismiss one notification.
    Dismiss(u64),
    /// Calendar: an appointment of the shown day (cal.event).
    Event(u64),
    /// Bar: a mounted drive (shell.drive), by its index in `Services::drives`.
    Drive(usize),
    /// Bar: the drives that have no tile of their own (shell.more_drives).
    MoreDrives,
    /// Bluetooth page: the search switch.
    BtScan,
    /// Bluetooth page: a device (pair, connect or disconnect).
    BtDevice(String),
    /// A paired device in the list of the Mesh tile (qs.mesh.list).
    MeshDevice(String),
    /// Bluetooth page: forget a paired device.
    BtForget(String),
    /// Calendar: previous month.
    PrevMonth,
    /// Calendar: next month.
    NextMonth,
    /// Calendar: the month grid.
    Days,
    /// All apps / overview: the search field.
    SearchField,
    /// All apps: an app of the list.
    AppItem(String),
    /// The category tabs of the app grid.
    Categories,
    /// Overview: a search result.
    Result(Hit),
    /// Overview: a workspace (from 0; the last one adds a workspace).
    Workspace(u32),
    /// Overview: a window preview.
    Window(u32),
    /// Overview: close a window.
    CloseWindow(u32),
    /// Display mode panel: mode 0–3.
    Mode(usize),
    /// A menu surface: its anchor (items arrive as `MenuChosen`).
    Menu,
    /// Lock: show the sign-in.
    Unlock,
    /// Lock: emergency.
    Emergency,
    /// Lock: emergency panel – call the emergency number (`call.emergency`).
    EmergencyCall,
    /// Lock: emergency panel – back to the cover.
    EmergencyBack,
    /// Lock: emergency power-off.
    EmergencyOff,
    /// Login: open or close the power menu.
    PowerMenu,
    /// Login power menu: restart.
    PowerRestart,
    /// Login power menu: close without doing anything.
    PowerCancel,
    /// Lock, dialogs: the password field.
    Password,
    /// Lock: who signs in, typed where the accounts are not listed.
    AccountName,
    /// The repetition of a new password (the system dialog for a new encrypted drive).
    PasswordAgain,
    /// Lock/login: a user card (index into the users).
    User(usize),
    /// Lock: password ↔ PIN.
    Method,
    /// Lock: sign in.
    Submit,
    /// Quick settings: the Wi-Fi radio's switch on the networks page.
    WifiRadio,
    /// Quick settings: a Wi-Fi network (its name).
    WifiNetwork(String),
    /// Quick settings: forget a saved network.
    WifiForget(String),
    /// Quick settings: "Wi-Fi settings" (Settings > Wi-Fi).
    WifiSettings,
    /// Quick settings: leave the connected network.
    WifiDisconnect,
    /// Quick settings: join a network that is not listed (hidden).
    WifiHidden,
    /// Quick settings: "connect automatically" of the connected saved network.
    WifiAuto(String),
    /// Hidden-network dialog: the name field.
    HiddenName,
    /// Hidden-network dialog: its security (radio group).
    HiddenSecurity,
    /// Sound page: an output device (its id).
    OutputChoice(String),
    /// Join dialog: the password field.
    JoinPassword,
    /// Join dialog: "save this network".
    JoinRemember,
    /// Join dialog: connect.
    JoinConnect,
    /// Join dialog: cancel.
    JoinCancel,
    /// Quick settings: the VPN's switch on the connections page.
    VpnSwitch,
    /// Quick settings: a VPN connection (its name).
    VpnProfile(String),
    /// Quick settings: "VPN settings" (Settings > Network > VPN).
    VpnSettings,
    /// Quick settings: the accessibility button (Settings > Accessibility), shown
    /// while `accessibility.show_in_bar` is on.
    AccessSettings,
    /// Lock: accessibility menu.
    Access,
    /// Lock: a switch of the accessibility menu (index into `lock::access::SWITCHES`).
    AccessSwitch(u8),
    /// Lock: back to the cover.
    Back,
    /// Dialogs: allow once.
    AllowOnce,
    /// Dialogs: allow always.
    AllowAlways,
    /// Dialogs: deny / cancel / revert.
    Deny,
    /// Dialogs: confirm (authenticate, keep).
    Confirm,
    /// Dialogs: more time for "keep?".
    MoreTime,
    /// Incoming-call band: answer the call.
    CallAnswer,
    /// Incoming-call band: decline the call.
    CallDecline,
    /// Top bar: the menu of the active app.
    AppMenu,
    /// On-screen keyboard: a key (row, index in the row of `ultar_ime::rows`).
    OskKey(usize, usize),
    /// On-screen keyboard: a word suggestion (index).
    OskSuggestion(usize),
    /// A notification's action button (notification id, action index).
    NoteAction(u64, u8),
    /// Lock screen: a control of the playing medium (0 previous, 1 play/pause, 2 next).
    Media(u8),
    /// Continue on another device: the radio group of devices (board MeshSend).
    MeshTargets,
    /// Remote view: what the other device may see – the screen or one window.
    ShareWhat,
    /// Continue on another device: send to the chosen device.
    MeshSend,
    /// Continue on another device: cancel.
    MeshSendCancel,
    /// The mesh's toasts (the toolkit's toast reports its button and closing here).
    MeshToasts,
    /// Remote view: the pill's "Stop" (another device sees this screen).
    WatchedStop,
    /// Desktop background: an icon (home folder, drive, app shortcut, desktop folder item).
    Desk(crate::model::places::DeskItem),
    /// Desktop background, system display: the value of a gauge (changed in place).
    MetricValue(crate::model::metrics::Gauge),
    /// Desktop background, system display: the history chart of a gauge (changed in place).
    MetricGraph(crate::model::metrics::Gauge),
    /// Rename dialog of a shortcut: the name field.
    RenameField,
    /// Rename dialog: rename.
    RenameSave,
    /// Rename dialog: cancel.
    RenameCancel,
    /// The question before signing out or switching users: yes.
    LeaveConfirm,
    /// The same question: stay.
    LeaveCancel,
    /// The clipboard's history: paste this entry (its number).
    Clip(u32),
    /// The clipboard's history: pin this entry, or take its pin away.
    ClipPin(u32),
    /// The clipboard's history: forget this entry.
    ClipForget(u32),
    /// The clipboard's history: forget all that is not pinned.
    ClipsClear,
    /// The clipboard's history: switch it on.
    ClipsOn,
}

/// A built tree and what its nodes mean.
pub struct View {
    /// The tree.
    pub ui: Ui,
    /// Operable nodes.
    pub targets: Vec<(NodeId, Target)>,
    /// The number of what a node is about where its target does not say it: the posting of a
    /// notification (it comes anew under the same id, with other buttons), the call that rings.
    about: Vec<(NodeId, u64)>,
}

impl std::fmt::Debug for View {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("View")
            .field("targets", &self.targets.len())
            .finish()
    }
}

impl View {
    /// A view around a tree.
    pub fn new(ui: Ui) -> View {
        View {
            ui,
            targets: Vec::new(),
            about: Vec::new(),
        }
    }

    /// Registers what a node means; returns the node.
    pub fn mark(&mut self, id: NodeId, target: Target) -> NodeId {
        self.targets.push((id, target));
        id
    }

    /// Registers a node that means `target` for number `about` only.
    pub fn mark_about(&mut self, id: NodeId, target: Target, about: u64) -> NodeId {
        self.about.push((id, about));
        self.mark(id, target)
    }

    fn about(&self, id: NodeId) -> Option<u64> {
        self.about.iter().find(|(n, _)| *n == id).map(|(_, a)| *a)
    }

    /// The control of this view that is the same as `id` of `old`: it means the same, and about
    /// the same thing. A press there goes on here, so it never means another call or notice.
    pub fn same(&self, old: &View, id: NodeId) -> Option<NodeId> {
        let node = self.node(old.target(id)?)?;
        (self.about(node) == old.about(id)).then_some(node)
    }

    /// What a node means.
    pub fn target(&self, id: NodeId) -> Option<&Target> {
        self.targets.iter().find(|(n, _)| *n == id).map(|(_, t)| t)
    }

    /// The node of a target.
    pub fn node(&self, target: &Target) -> Option<NodeId> {
        self.targets
            .iter()
            .find(|(_, t)| t == target)
            .map(|(n, _)| *n)
    }
}

/// Look and language of a tree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// Language (direction follows).
    pub lang: Lang,
    /// Theme.
    pub theme: ThemeKind,
    /// Device pixels per point.
    pub scale: f32,
    /// Pointer or touch targets.
    pub mode: InputMode,
    /// accessibility.high_contrast.
    pub high_contrast: bool,
    /// accessibility.large_text: text this many times larger (1 = off).
    pub text_scale: f32,
    /// accessibility.reduce_motion: knobs jump, progress rings stand still.
    pub reduce_motion: bool,
    /// accessibility.double_click_ms: two clicks of a double click this far apart (ms).
    pub double_click_ms: u16,
    /// appearance.accent_color.
    pub accent: ultar_ui::tokens::Accent,
}

impl Look {
    /// With the accessibility settings `high_contrast` and `large_text` applied.
    pub fn with_access(mut self, high_contrast: bool, large_text: bool) -> Look {
        self.high_contrast = high_contrast;
        self.text_scale = ultar_look::text_scale(1.0, large_text);
        self
    }

    /// With the person's preferences applied: the accent colour and the text size
    /// (`appearance.font_size`, on top of `large_text`).
    pub fn with_prefs(mut self, prefs: &crate::model::prefs::Prefs) -> Look {
        self.accent = prefs.accent;
        self.text_scale = (self.text_scale * prefs.font_factor()).min(ultar_look::MOST_TEXT);
        self
    }

    /// Pointer input at scale 1.
    pub fn new(lang: Lang, theme: ThemeKind) -> Look {
        Look {
            lang,
            theme,
            scale: 1.0,
            mode: InputMode::Pointer,
            high_contrast: false,
            text_scale: 1.0,
            reduce_motion: false,
            double_click_ms: ultar_ui::tokens::motion::DOUBLE_CLICK as u16,
            accent: ultar_ui::tokens::Accent::Gold,
        }
    }
}

/// An empty tree of `size` in a look.
pub fn new_ui(look: Look, size: Size, tr: &Translator) -> Result<Ui, UiError> {
    let mut env = PaintEnv::new(look.lang, look.theme);
    env.scale = look.scale;
    env.high_contrast = look.high_contrast;
    env.text_scale = look.text_scale;
    env.accent = look.accent;
    let mut ui = Ui::new(env, look.mode, size, tr.clone())?;
    ui.set_reduce_motion(look.reduce_motion);
    ui.set_double_click_ms(look.double_click_ms);
    Ok(ui)
}

/// How a floating card is placed on the screen.
pub type PlaceFn = fn(Size, Size, bool) -> Placement;

/// The tree of a sheet with its card, and where the content goes: into the card, or – with
/// `high`, the height of the card – into a part of it that scrolls.
fn sheet_card(
    look: Look,
    screen: Size,
    tr: &Translator,
    (width, high): (f32, Option<f32>),
) -> Result<(View, NodeId), UiError> {
    let mut ui = new_ui(look, screen, tr)?;
    ui.set_transparent_background();
    ui.set_root_flex(Flex::column().cross(CrossAlign::Start));
    let flex = Flex::column()
        .padding(Padding::all(Space::S16))
        .gap(Space::S16);
    let root = ui.root();
    let content = match high {
        None => {
            let card = Card::new().floating().flex(flex);
            ui.add_sized(root, card, Sizing::width(width))?
        }
        Some(high) => {
            let size = Sizing::width(width).with_height(high);
            let card = ui.add_sized(root, Card::new().floating(), size)?;
            ui.add_sized(card, Scroll::new().flex(flex), Sizing::grow(1))?
        }
    };
    Ok((View::new(ui), content))
}

/// A translucent surface with one floating card of `width` (a sheet of the bar): `fill`
/// adds the card's content; the card's height follows it, the surface gets the shadow
/// margins of `place`. A card too high for the screen (a small one, large text, many
/// networks) scrolls: the compositor would squeeze it into the room there is, and clicks
/// would miss what is seen.
pub fn card_sheet(
    look: Look,
    screen: Size,
    width: f32,
    tr: &Translator,
    place: PlaceFn,
    fill: impl Fn(&mut View, NodeId) -> Result<(), UiError>,
) -> Result<(View, Placement), UiError> {
    let (mut view, card) = sheet_card(look, screen, tr, (width, None))?;
    fill(&mut view, card)?;
    let mut height = view.ui.content_size().h;
    let room = fitted::room(screen);
    if height > room {
        let (mut all, content) = sheet_card(look, screen, tr, (width, Some(room)))?;
        fill(&mut all, content)?;
        (view, height) = (all, room);
    }
    let placement = place(
        screen,
        Size::new(width, height),
        look.lang.direction().is_rtl(),
    );
    view.ui
        .set_root_flex(Flex::column().cross(CrossAlign::Start).padding(Padding {
            start: Some(placement.start),
            end: None,
            top: Some(placement.top),
            bottom: None,
        }));
    view.ui.set_size(placement.surface)?;
    Ok((view, placement))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_carries_the_double_click_time_into_the_window() {
        let tr = crate::i18n::translator(Lang::En).expect("catalogs");
        let mut look = Look::new(Lang::En, ThemeKind::Dark);
        assert_eq!(look.double_click_ms, 500);
        look.double_click_ms = 700;
        let ui = new_ui(look, Size::new(100.0, 100.0), &tr).expect("ui");
        assert_eq!(ui.double_click_ms(), 700);
    }
}
