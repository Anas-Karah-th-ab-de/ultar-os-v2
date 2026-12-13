//! The TV shell's program: one full-screen window of its own (a toplevel, so the compositor
//! gives it the keyboard like any app), the compositor's phone mode (every app full screen
//! without a title bar), the app launcher on the bus, and the loop.
//!
//! Keys: the D-pad moves the focus over the grid ([`crate::model::Home::step`]), OK opens the
//! focused app through the launcher, the home key (`KEY_HOMEPAGE`, which the compositor gives
//! only to the shell) brings this window back to the front. The back key belongs to the app in
//! front (it is Escape there); here it closes the pairing page.
//!
//! The tile "Connect devices" (only while the device mesh runs) opens the pairing page
//! ([`crate::pairing`]): the mesh is switched on, its code is shown in digits and as a QR code.

use crate::model::{tiles_for, with_pairing, Dir, Home};
use crate::pairing::{Page, Pairing};
use crate::status::{self, Status};
use crate::view;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher;
use ultar_bus::messages::mesh::{MeshState, PairBegin, PairCode, SetEnabled};
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_bus::{Client as Bus, ClientOptions, TypedSubscription};
use ultar_i18n::Lang;
use ultar_shell_host::{Host, HostEvent};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{
    Edge, Event, Request, Role, ShellWindow, SurfaceId, WindowAction, WindowState,
};
use ultar_ui::event::{ActionKind, Event as UiEvent, Key};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::Size;

/// The shell's id towards the compositor and the bus.
pub const APP_ID: &str = "org.ultar.tv";
/// `KEY_HOMEPAGE`: the remote control's home key (the compositor sends it only to the shell).
pub const HOME_KEY: u16 = 172;
/// Longest wait for a call to the launcher.
const CALL: Duration = Duration::from_secs(3);
/// How often the installed apps are read again while nothing happens.
const REFRESH: Duration = Duration::from_secs(30);
/// Longest wait for one compositor event.
const TICK: Duration = Duration::from_millis(500);
/// How long the window of an app started from a tile is awaited to give it the focus.
const START_FOCUS: Duration = Duration::from_secs(30);
/// Longest wait for the mesh's first word about itself (it is sent on subscribing).
const FIRST_STATE: Duration = Duration::from_millis(300);

/// What the program was started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The compositor's socket (`--compositor`, default `$ULTAR_COMPOSITOR`).
    pub compositor: Option<PathBuf>,
    /// The bus socket (`--bus`, default `$ULTAR_BUS_SOCKET`); without it no app opens.
    pub bus: Option<PathBuf>,
    /// The language (`--lang`).
    pub lang: Lang,
    /// The light theme (`--light`; dark is the television's default).
    pub light: bool,
}

/// Reads the arguments; `None` for one it does not know.
pub fn parse_options(args: impl Iterator<Item = String>) -> Option<Options> {
    let mut o = Options {
        compositor: std::env::var_os("ULTAR_COMPOSITOR").map(PathBuf::from),
        bus: std::env::var_os("ULTAR_BUS_SOCKET").map(PathBuf::from),
        lang: Lang::from_env(),
        light: false,
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--bus" => o.bus = Some(args.next()?.into()),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            _ => return None,
        }
    }
    Some(o)
}

/// The keys the shell handles itself before its tree sees them: the D-pad, OK and back
/// (Escape). Every other key (Tab, Menu) goes to the tree as usual.
fn own_key(event: &UiEvent) -> bool {
    let arrow = matches!(
        event,
        UiEvent::Key {
            key: Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight, // physical
            ..
        }
    );
    let ok_or_back = matches!(
        event,
        UiEvent::Key {
            key: Key::Enter | Key::Escape,
            ..
        }
    );
    arrow || ok_or_back
}

/// The D-pad direction of a key.
fn dir(key: Key) -> Option<Dir> {
    Some(match key {
        Key::ArrowUp => Dir::Up,
        Key::ArrowDown => Dir::Down,
        Key::ArrowLeft => Dir::Left,   // physical
        Key::ArrowRight => Dir::Right, // physical
        _ => return None,
    })
}

/// The app launcher on the bus.
struct Launcher {
    bus: Bus,
}

impl Launcher {
    /// The installed apps (launcher ids); empty when the launcher does not answer.
    fn list(&self) -> Vec<String> {
        self.bus
            .call(&launcher::List {}, CALL)
            .map(|r| r.apps.into_iter().map(|a| a.app).collect())
            .unwrap_or_default()
    }

    /// The time zone setting; the system's default zone when the settings do not answer.
    fn zone(&self) -> String {
        let reply = self.bus.call(
            &Get {
                key: status::ZONE.into(),
            },
            CALL,
        );
        match reply.ok().and_then(|r| r.value) {
            Some(SettingValue::Text(zone)) => zone,
            _ => ultar_i18n::tz::DEFAULT.to_owned(),
        }
    }

    /// Starts `app`, on the page `uri` where given (a running one comes to the front instead).
    fn start(&self, app: &str, uri: Option<&str>) -> Result<(), String> {
        let start = launcher::Start {
            app: app.to_owned(),
            role: launcher::Role::Ui,
            activation_token: None,
            uri: uri.map(str::to_owned),
            new_window: false,
        };
        self.bus
            .call(&start, CALL)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// The device mesh on the bus: what it says about itself (a retained topic) and the calls
/// of pairing.
struct Mesh {
    bus: Bus,
    states: Option<TypedSubscription<MeshState>>,
    last: Option<MeshState>,
    waited: bool,
}

impl Mesh {
    fn new(bus: &Bus) -> Mesh {
        Mesh {
            bus: bus.clone(),
            states: bus.subscribe::<MeshState>().ok(),
            last: None,
            waited: false,
        }
    }

    /// The mesh as it is now; `None` while the service has said nothing (it does not run).
    /// Only the first look waits for it.
    fn state(&mut self) -> Option<&MeshState> {
        let sub = self.states.as_ref()?;
        if self.last.is_none() && !self.waited {
            self.waited = true;
            self.last = sub.recv_timeout(FIRST_STATE).ok();
        }
        while let Ok(Some(next)) = sub.try_recv() {
            self.last = Some(next);
        }
        self.last.as_ref()
    }

    /// A new pairing code.
    fn code(&self) -> Option<PairCode> {
        self.bus.call(&PairBegin, CALL).ok()
    }

    /// Starts a pairing: switches the mesh on when it is off (the person asked for it with
    /// the tile) and asks for a code. `None` when the mesh does not answer.
    fn begin(&mut self, now: Instant) -> Option<Pairing> {
        if !self.state()?.enabled {
            let on = self.bus.call(&SetEnabled { enabled: true }, CALL).ok()?;
            if !on.ok {
                return None;
            }
            // the mesh says that it is on
            let said = self.states.as_ref()?.recv_timeout(CALL).ok();
            self.last = said.or(self.last.take());
        }
        let code = self.code()?;
        let state = self.state().filter(|s| !s.id.is_empty())?;
        Some(Pairing::new(state, code, now))
    }
}

/// What the window shows.
enum Screen {
    /// The tiles.
    Home,
    /// The pairing page; `None`: the mesh gave no code.
    Pairing(Option<Pairing>),
}

/// The running shell.
struct Shell {
    /// The bar above the apps (Home, Back for a pointer): its surface and the two buttons.
    bar: Option<(SurfaceId, Option<(NodeId, NodeId)>)>,
    host: Host<Ui>,
    surface: SurfaceId,
    home: Home,
    nodes: Vec<NodeId>,
    launcher: Option<Launcher>,
    windows: Vec<ShellWindow>,
    rtl: bool,
    listed: Instant,
    /// The time zone (read with the apps, every [`REFRESH`]).
    zone: String,
    status: Status,
    mesh: Option<Mesh>,
    screen: Screen,
    /// The pairing page as it was drawn last.
    paired_page: Option<Page>,
    /// An app just started from a tile: its window gets the focus when it is there (the
    /// compositor keeps the focus where the user last acted, so without this the remote's keys
    /// went on to the home screen under the app): the app, the newest window id before the
    /// start, when.
    starting: Option<(String, u32, Instant)>,
}

impl Shell {
    fn open(o: &Options) -> Result<Shell, String> {
        let socket = o.compositor.clone().ok_or("no compositor socket")?;
        let theme = if o.light {
            ThemeKind::Light
        } else {
            ThemeKind::Dark
        };
        let env = PaintEnv::new(o.lang, theme);
        let tr = crate::i18n::translator_or_keys(o.lang);
        let title = tr.t("tv.home").into_owned();
        let ui = Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr)
            .map_err(|e| format!("{e:?}"))?;
        let mut host: Host<Ui> = Host::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
        host.key_filter = Some(own_key);
        // Every app full screen without a title bar (there are no panels on the television).
        host.client
            .send(&Request::SetPhoneMode { on: true })
            .map_err(|e| e.to_string())?;
        let surface = host
            .open(&WindowConfig::toplevel(&title), ui, None)
            .map_err(|e| e.to_string())?;
        host.client
            .send(&Request::SetState {
                surface,
                state: WindowState::Fullscreen,
            })
            .map_err(|e| e.to_string())?;
        let bus = o
            .bus
            .as_ref()
            .and_then(|p| Bus::connect(p, ClientOptions::named(APP_ID)).ok());
        let mesh = bus.as_ref().map(Mesh::new);
        let launcher = bus.map(|bus| Launcher { bus });
        let mut shell = Shell {
            host,
            surface,
            home: Home::new(Vec::new(), 4),
            nodes: Vec::new(),
            launcher,
            windows: Vec::new(),
            rtl: o.lang.direction().is_rtl(),
            listed: Instant::now(),
            zone: ultar_i18n::tz::DEFAULT.to_owned(),
            status: Status::default(),
            mesh,
            screen: Screen::Home,
            paired_page: None,
            starting: None,
            bar: None,
        };
        shell.open_bar(o);
        shell.refresh_apps();
        Ok(shell)
    }

    /// Reads the installed apps again and shows them.
    fn refresh_apps(&mut self) {
        self.listed = Instant::now();
        if let Some(zone) = self.launcher.as_ref().map(Launcher::zone) {
            self.zone = zone;
        }
        let listed = self
            .launcher
            .as_ref()
            .map(Launcher::list)
            .unwrap_or_default();
        // the pairing tile only where the device mesh runs
        let mesh = self.mesh.as_mut().is_some_and(|m| m.state().is_some());
        let tiles = with_pairing(tiles_for(&listed), mesh);
        if tiles != self.home.tiles || self.nodes.len() != tiles.len() {
            self.home.set_tiles(tiles);
            self.rebuild();
        }
    }

    /// The time or the network changed: the corner is shown again.
    fn refresh_status(&mut self) {
        let now = Status::read(&self.zone, std::path::Path::new("/"));
        if now != self.status {
            self.status = now;
            self.rebuild();
        }
    }

    /// Builds what the window shows again (new size, new apps, new status, another page).
    fn rebuild(&mut self) {
        let Some(ui) = self.host.view_mut(self.surface) else {
            return;
        };
        self.home.columns = view::columns(ui.size().w);
        if let Screen::Pairing(pairing) = &self.screen {
            let page = pairing.as_ref().map_or(Page::Unavailable, Pairing::page);
            let _ = view::build_pairing(ui, &page, &self.status);
            self.paired_page = Some(page);
            self.nodes = Vec::new();
            return;
        }
        self.nodes = view::build(ui, &self.home, &self.status).unwrap_or_default();
    }

    /// The tile "Connect devices": the pairing page with a fresh code.
    fn open_pairing(&mut self) {
        let pairing = self.mesh.as_mut().and_then(|m| m.begin(Instant::now()));
        self.screen = Screen::Pairing(pairing);
        self.rebuild();
    }

    /// Back to the tiles (the code on the mesh runs out by itself).
    fn close_pairing(&mut self) {
        if matches!(self.screen, Screen::Pairing(_)) {
            self.screen = Screen::Home;
            self.paired_page = None;
            self.rebuild();
        }
    }

    /// While the pairing page is open: a device that paired ends it, a code that ran out is
    /// replaced; the page is drawn again when it says something else.
    fn tick_pairing(&mut self) {
        let (Screen::Pairing(Some(pairing)), Some(mesh)) = (&mut self.screen, &mut self.mesh)
        else {
            return;
        };
        if let Some(state) = mesh.state() {
            pairing.update(state);
        }
        let now = Instant::now();
        if pairing.expired(now) {
            match mesh.code() {
                Some(code) => pairing.renew(code, now),
                None => self.screen = Screen::Pairing(None),
            }
        }
        let page = match &self.screen {
            Screen::Pairing(Some(p)) => p.page(),
            _ => Page::Unavailable,
        };
        if self.paired_page.as_ref() != Some(&page) {
            self.rebuild();
        }
    }

    /// Moves the focus on the grid.
    fn step(&mut self, dir: Dir) {
        if !matches!(self.screen, Screen::Home) || !self.home.step(dir, self.rtl) {
            return;
        }
        let (Some(id), Some(ui)) = (
            self.nodes.get(self.home.focus).copied(),
            self.host.view_mut(self.surface),
        ) else {
            return;
        };
        let _ = ui.focus_with_ring(id);
    }

    /// OK: opens the focused app, or the pairing page for its tile; on the pairing page it
    /// leads back to the tiles.
    fn open_focused(&mut self) {
        if matches!(self.screen, Screen::Pairing(_)) {
            return self.close_pairing();
        }
        if self.home.focused().is_some_and(|t| t.pairs()) {
            return self.open_pairing();
        }
        let (Some(tile), Some(launcher)) = (self.home.focused(), self.launcher.as_ref()) else {
            return;
        };
        let (app, uri) = tile.target();
        if launcher.start(app, uri).is_ok() {
            let newest = self.windows.iter().map(|w| w.id).max().unwrap_or(0);
            self.starting = Some((app.to_owned(), newest, Instant::now()));
            self.focus_started();
        }
    }

    /// Gives the keyboard focus to the window of the app just started from a tile: a window
    /// that came after the start, or (an app already running, brought to the front) one whose
    /// app id names the app. Given up after [`START_FOCUS`].
    fn focus_started(&mut self) {
        let Some((app, newest, since)) = self.starting.as_ref() else {
            return;
        };
        if since.elapsed() > START_FOCUS {
            self.starting = None;
            return;
        }
        let other = |w: &&ShellWindow| w.app_id != APP_ID;
        let window = self
            .windows
            .iter()
            .filter(other)
            .find(|w| w.id > *newest)
            .or_else(|| {
                self.windows
                    .iter()
                    .filter(other)
                    .find(|w| w.app_id.contains(app.as_str()))
            });
        match window {
            // the list says it has the focus: done
            Some(w) if w.focused => self.starting = None,
            // asked again on every list change and every tick until the list says so: the
            // first request can come before the new window can take the focus, and the list's
            // focus flag can be older than the home key that took it away
            Some(w) => {
                eprintln!("ultar-tv: activating window {} ({})", w.id, w.app_id);
                let _ = self.host.client.send(&Request::WindowAction {
                    window: w.id,
                    action: WindowAction::Activate,
                });
            }
            None => {}
        }
    }

    /// The bar above the apps (a panel at the top: the apps get the screen below it; the home
    /// screen, full screen, covers it). Without it the shell still works with the remote.
    fn open_bar(&mut self, o: &Options) {
        let env = PaintEnv::new(
            o.lang,
            if o.light {
                ThemeKind::Light
            } else {
                ThemeKind::Dark
            },
        );
        let tr = crate::i18n::translator_or_keys(o.lang);
        let Ok(ui) = Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr) else {
            return;
        };
        let role = Role::Panel {
            edge: Edge::Top,
            size: view::BAR,
        };
        let config = WindowConfig::with_role(role, "", false);
        let Ok(surface) = self.host.open(&config, ui, None) else {
            return;
        };
        self.bar = Some((surface, None));
        self.rebuild_bar();
    }

    fn rebuild_bar(&mut self) {
        let Some((surface, _)) = self.bar else {
            return;
        };
        if let Some(Ok(buttons)) = self.host.view_mut(surface).map(view::build_bar) {
            self.bar = Some((surface, Some(buttons)));
        }
    }

    /// Back of the bar: the app in front goes back one step (as Escape or the remote's Back).
    fn back(&mut self) {
        let front = self
            .windows
            .iter()
            .find(|w| w.focused && w.app_id != APP_ID)
            .map(|w| w.id);
        if let Some(window) = front {
            let _ = self.host.client.send(&Request::WindowAction {
                window,
                action: WindowAction::Back,
            });
        }
    }

    /// The home key: this window to the front, with the focus where it was.
    fn go_home(&mut self) {
        self.close_pairing();
        let own = self
            .windows
            .iter()
            .find(|w| w.app_id == APP_ID)
            .map(|w| w.id);
        if let Some(window) = own {
            let _ = self.host.client.send(&Request::WindowAction {
                window,
                action: WindowAction::Activate,
            });
        }
        if self.listed.elapsed() > Duration::from_secs(2) {
            self.refresh_apps();
        }
    }

    fn handle(&mut self, event: HostEvent) {
        if let Some((bar, buttons)) = self.bar {
            match &event {
                HostEvent::Action(s, a) if *s == bar && a.kind == ActionKind::Activated => {
                    match buttons {
                        Some((home, _)) if a.node == home => self.go_home(),
                        Some((_, back)) if a.node == back => self.back(),
                        _ => {}
                    }
                    return;
                }
                HostEvent::Resized(s, _) if *s == bar => return self.rebuild_bar(),
                HostEvent::Action(s, _) | HostEvent::Key(s, ..) if *s == bar => return,
                _ => {}
            }
        }
        match event {
            HostEvent::Key(_, Key::Enter, _) => self.open_focused(),
            HostEvent::Key(_, Key::Escape, _) => self.close_pairing(),
            HostEvent::Key(_, key, _) => {
                if let Some(d) = dir(key) {
                    self.step(d);
                }
            }
            // a tile chosen with the pointer (an air mouse) or the toolkit's own keys
            HostEvent::Action(_, a) if a.kind == ActionKind::Activated => {
                if let Some(i) = self.nodes.iter().position(|n| *n == a.node) {
                    self.home.focus = i;
                    self.open_focused();
                }
            }
            HostEvent::Resized(..) => self.rebuild(),
            HostEvent::Compositor(Event::ShellKey { code: HOME_KEY, .. }) => self.go_home(),
            HostEvent::Compositor(Event::WindowsChanged { windows }) => {
                self.windows = windows;
                self.focus_started();
            }
            _ => {}
        }
    }
}

/// Runs the shell until `stop` says so or the compositor goes.
pub fn run(o: &Options, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let mut shell = Shell::open(o)?;
    while !stop() {
        let events = shell.host.dispatch(Some(TICK)).map_err(|e| e.to_string())?;
        for event in events {
            shell.handle(event);
        }
        if shell.listed.elapsed() >= REFRESH {
            shell.refresh_apps();
        }
        shell.refresh_status();
        shell.tick_pairing();
        shell.focus_started();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_ui::event::Modifiers;

    #[test]
    fn options_are_read_and_unknown_ones_refused() {
        let args = [
            "--compositor",
            "/c",
            "--bus",
            "/b",
            "--lang",
            "de",
            "--light",
        ];
        let o = parse_options(args.iter().map(|s| s.to_string())).unwrap();
        assert_eq!(o.compositor, Some(PathBuf::from("/c")));
        assert_eq!(o.bus, Some(PathBuf::from("/b")));
        assert_eq!(o.lang, Lang::De);
        assert!(o.light);
        assert!(parse_options(["--what".to_string()].into_iter()).is_none());
        assert!(parse_options(["--bus".to_string()].into_iter()).is_none());
    }

    #[test]
    fn the_d_pad_ok_and_back_are_the_shells_the_rest_goes_to_the_tree() {
        let key = |key| UiEvent::Key {
            key,
            modifiers: Modifiers::default(),
        };
        for k in [
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Enter,
            Key::Escape,
        ] {
            assert!(own_key(&key(k)), "{k:?}");
        }
        for k in [Key::Tab, Key::Menu, Key::Char('a')] {
            assert!(!own_key(&key(k)), "{k:?}");
        }
        assert_eq!(dir(Key::ArrowLeft), Some(Dir::Left));
        assert_eq!(dir(Key::Enter), None);
    }
}
