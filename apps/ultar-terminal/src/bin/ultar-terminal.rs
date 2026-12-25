//! `ultar-terminal` – the terminal as a compositor client.
//!
//! ```text
//! ultar-terminal [--compositor PATH] [--bus PATH] [--home DIR] [--data DIR] [--lang ar|en|de] [--light]
//! ```
//! `--compositor` defaults to `$ULTAR_COMPOSITOR`, `--bus` to `$ULTAR_BUS_SOCKET` (links open
//! through the launcher: `launcher.resolve`, `launcher.start`; without a bus Ctrl+click says
//! so); the shell starts in `--home`, else `/areas/home` (the user's home in the app's cell),
//! else `$HOME`; the profile is kept in `--data`, else `$ULTAR_APP_DATA`, else `/data`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ultar_bus::messages::launcher::{launcher_id, Resolve, Role, Start};
use ultar_bus::{Client as Bus, ClientOptions};
use ultar_i18n::Lang;
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_terminal::app::{OpenError, Opener, Terminal};
use ultar_ui::event::{Event, Key};
use ultar_ui::finger::Rested;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// App id towards the compositor (the desktop's name of the terminal).
const APP_ID: &str = "org.ultar.terminal";
/// How often a running program's output is looked at.
const POLL: Duration = Duration::from_millis(50);

/// Timeout of a call to the launcher (a Ctrl+click waits for it).
const CALL: Duration = Duration::from_secs(5);

/// A program runs: Ctrl+C goes to the terminal (stop), not to the field (copy).
static RUNNING: AtomicBool = AtomicBool::new(false);
/// The search row is open: Escape closes it.
static FINDING: AtomicBool = AtomicBool::new(false);

fn shortcut(event: &Event) -> bool {
    match event {
        Event::Key { key, modifiers: m } => match key {
            Key::ArrowUp | Key::ArrowDown => !m.command(),
            Key::PageUp | Key::PageDown => !m.alt && !m.meta,
            Key::Char('l' | 'L') => m.ctrl,
            // Ctrl+Shift: tab, close, find, copy from the output
            Key::Char('t' | 'T' | 'w' | 'W' | 'f' | 'F') => m.ctrl && m.shift,
            Key::Char('c' | 'C') => m.ctrl && (m.shift || RUNNING.load(Ordering::Relaxed)),
            Key::Char('=' | '+' | '-' | '0') => m.ctrl,
            Key::Tab => m.ctrl,
            Key::Escape => FINDING.load(Ordering::Relaxed),
            _ => false,
        },
        _ => false,
    }
}

/// The window; the opener asks it for a token while the terminal works.
type Shared = Rc<RefCell<UiWindow>>;

/// Links open with the app the launcher chose for them, and that app comes up with the keyboard
/// (the compositor's token for the click goes along; without it the browser opened inactive).
struct BusOpener(Bus, Shared);

impl Opener for BusOpener {
    fn open(&mut self, uri: &str) -> Result<(), OpenError> {
        let reply = self
            .0
            .call(
                &Resolve {
                    uri: uri.to_owned(),
                },
                CALL,
            )
            .map_err(|_| OpenError::Failed)?;
        let app = reply.app.ok_or(OpenError::NoApp)?;
        let bought = self.1.try_borrow_mut().map(|mut w| w.activation_token());
        let start = Start {
            app: launcher_id(&app).to_owned(),
            role: Role::Ui,
            activation_token: bought.ok().and_then(Result::ok).flatten(),
            uri: Some(uri.to_owned()),
            new_window: false,
        };
        self.0
            .call(&start, CALL)
            .map(|_| ())
            .map_err(|_| OpenError::Failed)
    }
}

struct Options {
    compositor: Option<PathBuf>,
    bus: Option<PathBuf>,
    home: PathBuf,
    data: PathBuf,
    lang: Lang,
    light: bool,
}

fn default_home() -> PathBuf {
    let cell = PathBuf::from("/areas/home");
    if cell.is_dir() {
        return cell;
    }
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

fn parse(args: impl Iterator<Item = String>) -> Option<Options> {
    let mut o = Options {
        compositor: std::env::var_os("ULTAR_COMPOSITOR").map(PathBuf::from),
        bus: std::env::var_os("ULTAR_BUS_SOCKET").map(PathBuf::from),
        home: default_home(),
        data: std::env::var_os("ULTAR_APP_DATA")
            .map_or_else(|| PathBuf::from("/data"), PathBuf::from),
        lang: Lang::from_env(),
        light: false,
    };
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--home" => o.home = args.next()?.into(),
            "--data" => o.data = args.next()?.into(),
            "--bus" => o.bus = Some(args.next()?.into()),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            _ => return None,
        }
    }
    Some(o)
}

/// The window and the terminal in it.
fn open(o: Options) -> Result<(Shared, Terminal), String> {
    let socket = o.compositor.ok_or("compositor")?;
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    // the person's theme, accent and text size, handed over by the app launcher
    let env = PaintEnv::new(o.lang, theme).with_session(o.light);
    let tr = ultar_terminal::i18n::translator;
    let ui = || {
        Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr(o.lang)).map_err(|e| e.to_string())
    };
    let title = tr(o.lang).t("app.terminal.name").into_owned();
    let client = Client::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
    let config = WindowConfig::toplevel(&title);
    let mut window = UiWindow::new(client, &config, ui()?).map_err(|e| e.to_string())?;
    window.set_shortcuts(Some(shortcut));
    let tree = std::mem::replace(window.ui_mut(), ui()?);
    let data = o.data.is_dir().then_some(o.data);
    let mut term = Terminal::with_data(tree, o.home, data).map_err(|e| e.to_string())?;
    std::mem::swap(window.ui_mut(), &mut term.ui);
    let window = Rc::new(RefCell::new(window));
    // without the bus the terminal works; only links do not open
    if let Some(bus) = o
        .bus
        .and_then(|b| Bus::connect(&b, ClientOptions::named(APP_ID)).ok())
    {
        term.set_opener(Box::new(BusOpener(bus, window.clone())));
    }
    Ok((window, term))
}

/// One event and the program's output; `false` when the window closes.
fn turn(shared: &Shared, term: &mut Terminal, size: &mut Size) -> Result<bool, String> {
    let mut window = shared.borrow_mut();
    window.set_finger(Rested::Marks, term.wheel_turn());
    let actions = window.dispatch(Some(POLL)).map_err(|e| e.to_string())?;
    if window.window().close_requested() {
        return Ok(false);
    }
    let keys = window.take_unhandled_keys();
    let pointer = window.take_pointer_events();
    std::mem::swap(window.ui_mut(), &mut term.ui);
    // a link may be opened: the opener borrows the window then
    drop(window);
    let result = (|| {
        // what was pressed belongs to the window as it was drawn: before it is built anew
        term.actions(actions)?;
        if term.ui.size() != *size {
            *size = term.ui.size();
            term.rebuild()?;
        }
        for e in pointer {
            term.pointer(e)?;
        }
        for k in keys {
            term.key(k)?;
        }
        term.poll()?;
        Ok::<(), ultar_ui::ui::UiError>(())
    })();
    RUNNING.store(term.busy(), Ordering::Relaxed);
    FINDING.store(term.finding(), Ordering::Relaxed);
    let copied = term.take_copy();
    let mut window = shared.borrow_mut();
    std::mem::swap(window.ui_mut(), &mut term.ui);
    result.map_err(|e| format!("{e:?}"))?;
    if let Some(text) = copied {
        window.offer_text(text).map_err(|e| e.to_string())?;
    }
    if term.closed() {
        return Ok(false);
    }
    window.draw().map_err(|e| e.to_string())?;
    Ok(true)
}

fn run(o: Options) -> Result<(), String> {
    let (window, mut term) = open(o)?;
    let mut size = Size::new(0.0, 0.0);
    while turn(&window, &mut term, &mut size)? {}
    Ok(())
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)) {
        Some(o) => match run(o) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("ultar-terminal: {e}");
                ExitCode::FAILURE
            }
        },
        None => {
            eprintln!("usage: ultar-terminal [--compositor PATH] [--bus PATH] [--home DIR] [--data DIR] [--lang ar|en|de] [--light]");
            ExitCode::from(2)
        }
    }
}
