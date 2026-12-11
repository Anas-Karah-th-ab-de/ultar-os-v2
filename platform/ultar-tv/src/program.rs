//! The TV shell's program: one full-screen window of its own (a toplevel, so the compositor
//! gives it the keyboard like any app), the compositor's phone mode (every app full screen
//! without a title bar), the app launcher on the bus, and the loop.
//!
//! Keys: the D-pad moves the focus over the grid ([`crate::model::Home::step`]), OK opens the
//! focused app through the launcher, the home key (`KEY_HOMEPAGE`, which the compositor gives
//! only to the shell) brings this window back to the front. The back key belongs to the app in
//! front (it is Escape there).

use crate::model::{tiles_for, Dir, Home};
use crate::status::{self, Status};
use crate::view;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher;
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_bus::{Client as Bus, ClientOptions};
use ultar_i18n::Lang;
use ultar_shell_host::{Host, HostEvent};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Event, Request, ShellWindow, SurfaceId, WindowAction, WindowState};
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

/// The keys the shell handles itself before its tree sees them: the D-pad and OK. Every
/// other key (Escape, Tab, Menu) goes to the tree as usual.
fn own_key(event: &UiEvent) -> bool {
    matches!(
        event,
        UiEvent::Key {
            key: Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::Enter, // physical
            ..
        }
    )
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

    /// Starts `app` (a running one comes to the front instead).
    fn start(&self, app: &str) -> Result<(), String> {
        let start = launcher::Start {
            app: app.to_owned(),
            role: launcher::Role::Ui,
            activation_token: None,
            uri: None,
            new_window: false,
        };
        self.bus
            .call(&start, CALL)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// The running shell.
struct Shell {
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
        let launcher = o
            .bus
            .as_ref()
            .and_then(|p| Bus::connect(p, ClientOptions::named(APP_ID)).ok())
            .map(|bus| Launcher { bus });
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
        };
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
        let tiles = tiles_for(&listed);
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

    /// Builds the home screen again (new size, new apps, new status).
    fn rebuild(&mut self) {
        let Some(ui) = self.host.view_mut(self.surface) else {
            return;
        };
        self.home.columns = view::columns(ui.size().w);
        self.nodes = view::build(ui, &self.home, &self.status).unwrap_or_default();
    }

    /// Moves the focus on the grid.
    fn step(&mut self, dir: Dir) {
        if !self.home.step(dir, self.rtl) {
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

    /// Opens the focused app.
    fn open_focused(&mut self) {
        let (Some(tile), Some(launcher)) = (self.home.focused(), self.launcher.as_ref()) else {
            return;
        };
        let _ = launcher.start(&tile.app);
    }

    /// The home key: this window to the front, with the focus where it was.
    fn go_home(&mut self) {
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
        match event {
            HostEvent::Key(_, Key::Enter, _) => self.open_focused(),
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
            HostEvent::Compositor(Event::WindowsChanged { windows }) => self.windows = windows,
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
    fn the_d_pad_and_ok_are_the_shells_and_back_goes_to_the_tree() {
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
        ] {
            assert!(own_key(&key(k)), "{k:?}");
        }
        for k in [Key::Escape, Key::Tab, Key::Menu, Key::Char('a')] {
            assert!(!own_key(&key(k)), "{k:?}");
        }
        assert_eq!(dir(Key::ArrowLeft), Some(Dir::Left));
        assert_eq!(dir(Key::Enter), None);
    }
}
