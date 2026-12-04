//! `ultar-editor` – the text editor as a compositor client.
//!
//! ```text
//! ultar-editor [--compositor PATH] [--bus PATH] [--areas DIR] [--lang ar|en|de] [--light] [URI]
//! ```
//! `--compositor` defaults to `$ULTAR_COMPOSITOR`, `--bus` to `$ULTAR_BUS_SOCKET` (Ctrl+O and
//! Ctrl+Shift+S ask the person through the launcher's picker and get the file open), `--areas` to `$ULTAR_AREAS` or `/areas`
//! (where the cell binds the user's places), the URI (`files://documents/a.txt`) to
//! `$ULTAR_OPEN_URI` (set by the launcher when Files opens a text file).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use ultar_bus::messages::filepick::Purpose;
use ultar_bus::messages::launcher::{Pick, PICK_CALL_SECONDS};
use ultar_bus::{Client as Bus, ClientOptions};
use ultar_editor::app::{Editor, Out};
use ultar_i18n::Lang;
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::proto::Request;
use ultar_surface::ui::UiWindow;
use ultar_ui::event::{Event, Key};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// App id towards the compositor (the desktop's name of the editor).
const APP_ID: &str = "org.ultar.editor";
/// Longest wait for an event.
const POLL: Duration = Duration::from_millis(250);

/// The text has the keyboard: every key but Tab goes to the editor before the widgets
/// (they would move the focus with the arrows).
static TEXT_FOCUSED: AtomicBool = AtomicBool::new(true);

fn shortcut(event: &Event) -> bool {
    TEXT_FOCUSED.load(Ordering::Relaxed)
        && matches!(event, Event::Key { key, modifiers } if *key != Key::Tab || modifiers.ctrl)
}

struct Options {
    compositor: Option<PathBuf>,
    bus: Option<PathBuf>,
    areas: PathBuf,
    lang: Lang,
    light: bool,
    uri: Option<String>,
}

fn parse(args: impl Iterator<Item = String>) -> Option<Options> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut o = Options {
        compositor: env("ULTAR_COMPOSITOR"),
        bus: env("ULTAR_BUS_SOCKET"),
        areas: env("ULTAR_AREAS").unwrap_or_else(|| PathBuf::from("/areas")),
        lang: Lang::from_env(),
        light: false,
        uri: std::env::var("ULTAR_OPEN_URI").ok(),
    };
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--compositor" => o.compositor = Some(args.next()?.into()),
            "--areas" => o.areas = args.next()?.into(),
            "--lang" => o.lang = Lang::parse(&args.next()?)?,
            "--light" => o.light = true,
            "--bus" => o.bus = Some(args.next()?.into()),
            a if !a.starts_with('-') => o.uri = Some(a.to_owned()),
            _ => return None,
        }
    }
    Some(o)
}

/// What asking the person for a file led to.
enum Picked {
    /// The chosen file, open for reading, and its name.
    Open(File, String),
    /// The new file to save into, open for writing, and its name.
    Save(File, String),
    /// No file could be handed over.
    Failed,
}

/// Asks the person for a file through the launcher (`launcher.pick`): the launcher starts
/// the Files window as the picker and hands the chosen file over open. The editor gets no
/// path and needs no file area for it.
struct Picker {
    bus: Option<Bus>,
    answers: mpsc::Sender<Picked>,
    arrived: mpsc::Receiver<Picked>,
}

impl Picker {
    fn new(socket: Option<&Path>) -> Self {
        let bus = socket.and_then(|s| Bus::connect(s, ClientOptions::named(APP_ID)).ok());
        let (answers, arrived) = mpsc::channel();
        Self {
            bus,
            answers,
            arrived,
        }
    }

    /// The launcher's answer; `None`: the person chose nothing.
    fn call(bus: &Bus, purpose: Purpose, start: String) -> Option<Picked> {
        let wait = Duration::from_secs(PICK_CALL_SECONDS);
        let Ok((reply, mut fds)) = bus.call_with_fds(&Pick { purpose, start }, &[], wait) else {
            return Some(Picked::Failed);
        };
        let name = reply.name?;
        let picked = match fds.pop() {
            Some(fd) if fds.is_empty() && purpose == Purpose::Save => {
                Picked::Save(File::from(fd), name)
            }
            Some(fd) if fds.is_empty() => Picked::Open(File::from(fd), name),
            _ => Picked::Failed,
        };
        Some(picked)
    }

    /// Asks on a thread of its own; the answer is taken with the next events
    /// ([`Picker::deliver`]).
    fn ask(&self, purpose: Purpose, start: String) {
        let Some(bus) = self.bus.clone() else {
            let _ = self.answers.send(Picked::Failed);
            return;
        };
        let answers = self.answers.clone();
        let work = move || {
            if let Some(picked) = Self::call(&bus, purpose, start) {
                let _ = answers.send(picked);
            }
        };
        let asking = std::thread::Builder::new().name("ultar-editor-pick".into());
        if asking.spawn(work).is_err() {
            let _ = self.answers.send(Picked::Failed);
        }
    }

    /// Hands what arrived to the editor.
    fn deliver(&self, editor: &mut Editor) -> Result<(), ultar_ui::ui::UiError> {
        while let Ok(picked) = self.arrived.try_recv() {
            match picked {
                Picked::Open(mut file, name) => editor.picked_open(&mut file, &name)?,
                Picked::Save(file, name) => editor.picked_save(file, &name)?,
                Picked::Failed => editor.pick_failed()?,
            }
        }
        Ok(())
    }
}

/// Where "save as" starts: the documents, suggesting `name`.
fn save_start(name: &str) -> String {
    let mut start = String::from("files://documents/");
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            start.push(char::from(b));
        } else {
            start.push_str(&format!("%{b:02X}"));
        }
    }
    start
}

/// The window and the editor in it.
fn open(o: Options) -> Result<(UiWindow, Editor), String> {
    let socket = o.compositor.ok_or("compositor")?;
    let theme = if o.light {
        ThemeKind::Light
    } else {
        ThemeKind::Dark
    };
    // the person's theme, accent and text size, handed over by the app launcher
    let env = PaintEnv::new(o.lang, theme).with_session(o.light);
    let tr = ultar_editor::i18n::translator;
    let ui = |lang| {
        Ui::new(env, InputMode::Pointer, Size::new(1.0, 1.0), tr(lang)).map_err(|e| e.to_string())
    };
    let title = tr(o.lang).t("app.editor.name").into_owned();
    let client = Client::connect(&socket, APP_ID).map_err(|e| e.to_string())?;
    let config = WindowConfig::toplevel(&title);
    let mut window = UiWindow::new(client, &config, ui(o.lang)?).map_err(|e| e.to_string())?;
    window.set_shortcuts(Some(shortcut));
    let (doc, failed) = Editor::open(o.uri.as_deref(), &o.areas);
    let tree = std::mem::replace(window.ui_mut(), ui(o.lang)?);
    let mut editor = Editor::new(tree, doc, o.areas).map_err(|e| e.to_string())?;
    if let Some(e) = failed {
        editor.open_failed(e).map_err(|e| format!("{e:?}"))?;
    }
    std::mem::swap(window.ui_mut(), &mut editor.ui);
    Ok((window, editor))
}

/// One event and what follows from it; `false` when the window closes.
fn turn(
    window: &mut UiWindow,
    editor: &mut Editor,
    size: &mut Size,
    picker: &Picker,
) -> Result<bool, String> {
    let actions = window.dispatch(Some(POLL)).map_err(|e| e.to_string())?;
    let closing = window.window().close_requested();
    let keys = window.take_unhandled_keys();
    let pointer = window.take_pointer_events();
    let pasted = window.take_pasted();
    std::mem::swap(window.ui_mut(), &mut editor.ui);
    let result = (|| {
        if editor.ui.size() != *size {
            *size = editor.ui.size();
            editor.rebuild()?;
        }
        picker.deliver(editor)?;
        editor.actions(actions)?;
        for event in pointer {
            editor.pointer(event)?;
        }
        for key in keys {
            editor.key(key)?;
        }
        if let Some(text) = pasted {
            editor.pasted(&text)?;
        }
        if closing {
            editor.close_requested()?;
        }
        Ok::<(), ultar_ui::ui::UiError>(())
    })();
    TEXT_FOCUSED.store(editor.text_focused(), Ordering::Relaxed);
    let out = editor.take_out();
    std::mem::swap(window.ui_mut(), &mut editor.ui);
    result.map_err(|e| format!("{e:?}"))?;
    for o in out {
        if !follow(window, o, picker)? {
            return Ok(false);
        }
    }
    if closing {
        window.keep_open();
    }
    window.draw().map_err(|e| e.to_string())?;
    Ok(true)
}

/// Does what the editor asked of the window; `false` for closing.
fn follow(window: &mut UiWindow, o: Out, picker: &Picker) -> Result<bool, String> {
    match o {
        Out::Close => return Ok(false),
        Out::Copy(text) => window.offer_text(text).map_err(|e| e.to_string())?,
        Out::Paste => window.request_paste().map_err(|e| e.to_string())?,
        Out::PickOpen => picker.ask(Purpose::File, String::new()),
        Out::PickSave(name) => picker.ask(Purpose::Save, save_start(&name)),
        Out::Title(title) => {
            let surface = window.window().surface();
            window
                .client_mut()
                .send(&Request::SetTitle { surface, title })
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(true)
}

fn run(o: Options) -> Result<(), String> {
    let picker = Picker::new(o.bus.as_deref());
    let (mut window, mut editor) = open(o)?;
    let mut size = Size::new(0.0, 0.0);
    while turn(&mut window, &mut editor, &mut size, &picker)? {}
    Ok(())
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)) {
        Some(o) => match run(o) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("ultar-editor: {e}");
                ExitCode::FAILURE
            }
        },
        None => {
            eprintln!("usage: ultar-editor [--compositor PATH] [--areas DIR] [--lang ar|en|de] [--light] [URI]");
            ExitCode::from(2)
        }
    }
}
