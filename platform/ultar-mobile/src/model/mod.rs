//! State of the phone shell without drawing. Everything here is plain data with pure
//! functions, so that views and clicks are tested without a compositor.

pub mod apps;
pub mod assistant;
pub mod drag;
pub mod helper;
pub mod home;
pub mod mesh;
pub mod quick;
pub mod session;
pub mod signs;
pub mod time;

use apps::App;
use quick::{Hardware, Quick, Toggle};
use time::LocalTime;

/// What fills the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The lock screen.
    Lock,
    /// The home screen.
    Home,
    /// The quick settings, pulled down over the home screen.
    Quick,
    /// The recently used apps.
    Recents,
    /// The search over apps and settings.
    Search,
    /// The choice of the device that continues an app (board CompactMeshSend).
    Mesh,
    /// Every app by name ("All apps").
    Apps,
    /// An open folder of the home screen ([`Launcher::folder`]).
    Folder,
    /// The helper's sheet with the model card (board CompactHelperModel).
    Helper,
}

/// What the quick settings show in place of their tiles (UI plan §3.4: a tile's arrow opens
/// its list in the same sheet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// The Wi-Fi networks (the shared model of `ultar-netui`).
    Wifi,
}

/// Strength of a radio signal in bars 0–4; `None` = no connection.
pub type Bars = Option<u8>;

/// What the status bar and the cards show: the system's state as its services reported it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Status {
    /// The language model of the helper's sheet (`model.state`, board CompactHelperModel).
    pub assistant: assistant::ModelCard,
    /// The helper: the conversation, what it proposes, its figure (board CompactHelper).
    pub helper: helper::Helper,
    /// Battery level in percent, if there is a battery.
    pub battery: Option<u8>,
    /// The battery is charging.
    pub charging: bool,
    /// Wi-Fi signal.
    pub wifi: Bars,
    /// Mobile signal (only with a modem).
    pub cell: Bars,
    /// Processor load in percent.
    pub cpu: u8,
    /// Memory in use in percent.
    pub ram: u8,
    /// The recording marks and the shield (system state only, rule R8).
    pub signs: signs::Signs,
    /// What the network service reported (`net.state`; `None`: never reported).
    pub net: Option<ultar_bus::messages::net::NetState>,
    /// The next appointment (`14:00 · Dentist`), if any today.
    pub next: Option<String>,
    /// Whose session this is, and the question before signing out.
    pub session: session::Session,
}

/// A notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Its number (to dismiss it).
    pub id: u64,
    /// Identifier of the app it came from.
    pub app: String,
    /// Bus identity of its sender (set by the notification service).
    pub sender: String,
    /// The title (as the app sent it).
    pub title: String,
    /// The text.
    pub body: String,
    /// `16:20`.
    pub time: String,
    /// Its buttons as the app sent them (action id, label in the person's language), at
    /// most [`MAX_NOTE_ACTIONS`]; a tap runs the action without opening the app (2.14).
    pub actions: Vec<(String, String)>,
}

/// Most buttons a notification shows (boards: two).
pub const MAX_NOTE_ACTIONS: usize = 3;

/// What the shell does to an app's window (the compositor carries it out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinAction {
    /// Bring it to the front.
    Activate,
    /// Put it away (home screen).
    Minimize,
    /// Close it.
    Close,
    /// The app's own back step.
    Back,
}

/// An app's window as the compositor reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// The compositor's id.
    pub id: u32,
    /// The app (shell id, `org.ultar.files`).
    pub app: String,
    /// Its title.
    pub title: String,
    /// Put away.
    pub minimized: bool,
    /// Has the keyboard (the app in front).
    pub focused: bool,
    /// It opened behind the app in front and nobody has turned to it yet: the bar's "recent
    /// apps" is marked.
    pub waiting: bool,
}

/// The apps on the home screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Launcher {
    /// The page of the app grid (from 0).
    pub page: usize,
    /// Installed apps in home screen order.
    pub apps: Vec<App>,
    /// Identifiers of the dock apps.
    pub dock: Vec<String>,
    /// The person's order of the grid and the folders.
    pub layout: home::Layout,
    /// The folder shown ([`Screen::Folder`]).
    pub folder: Option<u32>,
    /// The arrangement changed and is not kept yet.
    pub dirty: bool,
}

/// The whole phone shell.
#[derive(Debug, Clone, PartialEq)]
pub struct Mobile {
    /// What fills the screen.
    pub screen: Screen,
    /// The screen is locked (the lock screen comes back on every wake).
    pub locked: bool,
    /// The apps, the dock and the page shown.
    pub launcher: Launcher,
    /// Recently used apps, newest first.
    pub recents: Vec<String>,
    /// Now.
    pub now: Option<LocalTime>,
    /// Battery, radios, load.
    pub status: Status,
    /// What the phone has.
    pub hardware: Hardware,
    /// Quick settings.
    pub quick: Quick,
    /// Notifications, newest first.
    pub notes: Vec<Note>,
    /// Text in the search field.
    pub query: String,
    /// The power menu is open (over the quick settings).
    pub power_menu: bool,
    /// The device mesh.
    pub mesh: mesh::Mesh,
    /// The apps' windows, bottom to top.
    pub windows: Vec<Window>,
    /// Now in milliseconds since the epoch (notices end by it).
    pub now_ms: u64,
    /// The Wi-Fi networks and the join running (`ultar-netui`, the desktop's model too).
    pub wifi: ultar_netui::Wifi,
}

impl Default for Mobile {
    fn default() -> Mobile {
        Mobile {
            screen: Screen::Lock,
            locked: true,
            launcher: Launcher {
                page: 0,
                apps: apps::system_apps(),
                dock: apps::default_dock(),
                layout: home::Layout::default(),
                folder: None,
                dirty: false,
            },
            recents: Vec::new(),
            now: None,
            status: Status::default(),
            hardware: Hardware::PHONE,
            quick: Quick::default(),
            notes: Vec::new(),
            query: String::new(),
            power_menu: false,
            mesh: mesh::Mesh::default(),
            windows: Vec::new(),
            now_ms: 0,
            wifi: ultar_netui::Wifi::default(),
        }
    }
}

impl Mobile {
    /// The app with identifier `id`.
    pub fn app(&self, id: &str) -> Option<&App> {
        self.launcher.apps.iter().find(|a| a.id == id)
    }

    /// The apps of the grid (the dock apps are not repeated there, folders hold theirs).
    pub fn grid_apps(&self) -> Vec<App> {
        self.grid_items()
            .into_iter()
            .filter_map(|i| match i {
                home::Item::App(a) => Some(a),
                home::Item::Folder(_) => None,
            })
            .collect()
    }

    /// The dock apps that are installed, in dock order.
    pub fn dock_apps(&self) -> Vec<&App> {
        self.launcher
            .dock
            .iter()
            .filter_map(|id| self.app(id))
            .collect()
    }

    /// Number of grid pages with `per_page` apps.
    pub fn page_count(&self, per_page: usize) -> usize {
        apps::pages(&self.grid_items(), per_page).len()
    }

    /// Shows `page` (kept inside the pages there are).
    pub fn show_page(&mut self, page: usize, per_page: usize) {
        self.launcher.page = page.min(self.page_count(per_page).saturating_sub(1));
    }

    /// A swipe on the grid: `forward` = towards the next page.
    pub fn turn_page(&mut self, forward: bool, per_page: usize) {
        let page = if forward {
            self.launcher.page.saturating_add(1)
        } else {
            self.launcher.page.saturating_sub(1)
        };
        self.show_page(page, per_page);
    }

    /// Goes to `screen`; the lock screen cannot be left this way (only by [`Mobile::unlocked`]).
    pub fn go(&mut self, screen: Screen) {
        if self.locked && screen != Screen::Lock {
            return;
        }
        if screen != Screen::Search {
            self.query.clear();
        }
        self.power_menu = false;
        if screen != Screen::Mesh {
            self.mesh.choice = None;
        }
        if screen != Screen::Quick {
            self.quick.panel = None;
            self.wifi.cancel_join();
        }
        if screen != Screen::Folder {
            self.launcher.folder = None;
        }
        self.screen = screen;
    }

    /// The screen locks (power button, time-out).
    pub fn lock(&mut self) {
        self.locked = true;
        self.power_menu = false;
        self.screen = Screen::Lock;
        self.query.clear();
        self.quick.panel = None;
        self.wifi.cancel_join();
    }

    /// The person was recognised (password, PIN, fingerprint – checked by the platform).
    pub fn unlocked(&mut self) {
        self.locked = false;
        self.screen = Screen::Home;
    }

    /// Back: closes the password step, then the open list, then what lies over the home
    /// screen.
    pub fn back(&mut self) {
        if self.wifi.joining.is_some() {
            self.wifi.cancel_join();
            return;
        }
        if self.quick.panel.take().is_some() {
            return;
        }
        match self.screen {
            Screen::Quick
            | Screen::Recents
            | Screen::Search
            | Screen::Mesh
            | Screen::Apps
            | Screen::Folder
            | Screen::Helper => self.go(Screen::Home),
            Screen::Home | Screen::Lock => {}
        }
    }

    /// An app was started: it goes to the front of the recent apps.
    pub fn started(&mut self, id: &str) {
        self.recents.retain(|r| r != id);
        self.recents.insert(0, id.to_owned());
        self.recents.truncate(MAX_RECENTS);
        if !self.locked {
            self.screen = Screen::Home;
        }
        self.query.clear();
    }

    /// The compositor's windows changed: the recent apps follow them (top first), apps
    /// started but without a window yet stay behind them.
    pub fn set_windows(&mut self, windows: Vec<Window>) {
        let mut recents: Vec<String> = Vec::new();
        for w in windows.iter().rev() {
            if !recents.contains(&w.app) {
                recents.push(w.app.clone());
            }
        }
        let gone: Vec<String> = self
            .windows
            .iter()
            .map(|w| w.app.clone())
            .filter(|a| !windows.iter().any(|w| &w.app == a))
            .collect();
        for r in &self.recents {
            if !recents.contains(r) && !gone.contains(r) {
                recents.push(r.clone());
            }
        }
        recents.truncate(MAX_RECENTS);
        self.recents = recents;
        self.windows = windows;
    }

    /// The windows of `app`.
    pub fn windows_of(&self, app: &str) -> Vec<u32> {
        self.windows
            .iter()
            .filter(|w| w.app == app)
            .map(|w| w.id)
            .collect()
    }

    /// The window in front (focused, not put away).
    pub fn front(&self) -> Option<&Window> {
        self.windows
            .iter()
            .rev()
            .find(|w| w.focused && !w.minimized)
    }

    /// A window waits behind the app in front.
    pub fn window_waits(&self) -> bool {
        self.windows.iter().any(|w| w.waiting)
    }

    /// Removes one app from the recent apps.
    pub fn forget_recent(&mut self, id: &str) {
        self.recents.retain(|r| r != id);
    }

    /// Switches `t`, if the phone offers it.
    pub fn toggle(&mut self, t: Toggle) -> Option<bool> {
        if t == Toggle::Mesh {
            let on = !self.mesh.enabled();
            if let Some(state) = self.mesh.state.as_mut() {
                state.enabled = on;
                return Some(on);
            }
            return None;
        }
        if !self.hardware.offers(t) {
            return None;
        }
        let on = !self.quick.is_on(t);
        self.quick.set(t, on);
        Some(on)
    }

    /// Removes notification `id`.
    pub fn dismiss(&mut self, id: u64) {
        self.notes.retain(|n| n.id != id);
    }

    /// The apps that match the search text.
    pub fn hits(&self, shown: impl Fn(&App) -> String) -> Vec<&App> {
        apps::matching(&self.launcher.apps, &self.query, shown)
    }
}

/// Recent apps kept.
pub const MAX_RECENTS: usize = 12;

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Mobile {
        let mut m = Mobile::default();
        m.unlocked();
        m
    }

    #[test]
    fn the_lock_screen_is_only_left_by_unlocking() {
        let mut m = Mobile::default();
        m.go(Screen::Home);
        assert_eq!(m.screen, Screen::Lock);
        m.unlocked();
        assert_eq!(m.screen, Screen::Home);
        m.go(Screen::Quick);
        m.lock();
        assert_eq!((m.screen, m.locked), (Screen::Lock, true));
    }

    #[test]
    fn back_closes_what_lies_over_the_home_screen() {
        let mut m = open();
        for s in [Screen::Quick, Screen::Recents, Screen::Search] {
            m.go(s);
            m.back();
            assert_eq!(m.screen, Screen::Home);
        }
    }

    #[test]
    fn pages_stay_inside_and_the_dock_is_not_in_the_grid() {
        let mut m = open();
        let grid = m.grid_apps();
        assert!(grid.iter().all(|a| !m.launcher.dock.contains(&a.id)));
        let pages = grid.len().div_ceil(8);
        assert!(pages > 1);
        assert_eq!(m.page_count(8), pages);
        (0..=pages).for_each(|_| m.turn_page(true, 8));
        assert_eq!(m.launcher.page, pages - 1);
        (0..=pages).for_each(|_| m.turn_page(false, 8));
        assert_eq!(m.launcher.page, 0);
    }

    #[test]
    fn a_started_app_goes_to_the_front_of_the_recents() {
        let mut m = open();
        m.started("a");
        m.started("b");
        m.started("a");
        assert_eq!(m.recents, vec!["a".to_owned(), "b".to_owned()]);
        m.forget_recent("a");
        assert_eq!(m.recents, vec!["b".to_owned()]);
        for i in 0..20 {
            m.started(&i.to_string());
        }
        assert_eq!(m.recents.len(), MAX_RECENTS);
    }

    #[test]
    fn recents_follow_the_windows() {
        let mut m = open();
        m.started("x.started");
        let w = |id, app: &str| Window {
            id,
            app: app.into(),
            title: String::new(),
            minimized: false,
            focused: false,
            waiting: false,
        };
        m.set_windows(vec![w(1, "a"), w(2, "b"), w(3, "a")]);
        assert_eq!(
            m.recents,
            ["a", "b", "x.started"].map(String::from).to_vec()
        );
        assert_eq!(m.windows_of("a"), vec![1, 3]);
        m.set_windows(vec![w(2, "b")]);
        assert_eq!(
            m.recents,
            ["b", "x.started"].map(String::from).to_vec(),
            "a closed"
        );
    }

    #[test]
    fn back_closes_the_password_step_then_the_list_then_the_sheet() {
        let mut m = open();
        m.go(Screen::Quick);
        m.quick.panel = Some(Panel::Wifi);
        m.wifi
            .ask_password("KM", ultar_bus::messages::net::WifiSecurity::Wpa2Personal);
        m.back();
        assert!(m.wifi.joining.is_none() && m.quick.panel == Some(Panel::Wifi));
        m.back();
        assert_eq!((m.quick.panel, m.screen), (None, Screen::Quick));
        m.back();
        assert_eq!(m.screen, Screen::Home);
    }

    #[test]
    fn a_switch_the_phone_lacks_does_nothing() {
        let mut m = open();
        m.hardware.modem = false;
        assert_eq!(m.toggle(Toggle::MobileData), None);
        assert_eq!(m.toggle(Toggle::Dnd), Some(true));
    }
}
