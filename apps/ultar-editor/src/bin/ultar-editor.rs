//! `ultar-editor` – the text editor as a compositor client.
//!
//! ```text
//! ultar-editor [--compositor PATH] [--bus PATH] [--areas DIR] [--lang ar|en|de] [--light] [URI]
//! ```
//! `--compositor` defaults to `$ULTAR_COMPOSITOR`, `--bus` to `$ULTAR_BUS_SOCKET` (Ctrl+O and
//! Ctrl+Shift+S ask the person through the launcher's picker, `ultar-pick`, and get the file
//! open: to edit – Ctrl+S then saves into it – or a new one to save into), `--areas` to
//! `$ULTAR_AREAS` or `/areas`
//! (where the cell binds the user's places), the URI (`files://documents/a.txt`) to
//! `$ULTAR_OPEN_URI` (set by the launcher when Files opens a text file).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_editor::app::{Editor, Out};
use ultar_i18n::Lang;
use ultar_pick::{Offering, Picked, Picker, Purpose};
use ultar_printing::{BusPrinter, PrintPort};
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
/// The same while a save is under way (its end comes from another thread).
const POLL_SAVING: Duration = Duration::from_millis(30);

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

/// Hands what the picker brought (`launcher.pick`: the launcher starts the Files window
/// and hands the chosen file over open – the editor gets no path) to the editor.
fn deliver(picker: &Picker, editor: &mut Editor) -> Result<(), ultar_ui::ui::UiError> {
    while let Some(picked) = picker.take() {
        match picked {
            Picked::Open(file, name) => editor.picked_open(file, &name)?,
            Picked::Save(file, name) => editor.picked_save(file, &name)?,
            Picked::Failed => editor.pick_failed()?,
        }
    }
    Ok(())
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
    if let Some(data) = ultar_editor::recover::data_dir() {
        // the tabs of the last session, and unsaved text a window left (a crash, the end of
        // the person's session)
        let restored = editor.restore(&data, o.uri.is_some());
        restored.map_err(|e| format!("{e:?}"))?;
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
    let poll = if editor.saving() { POLL_SAVING } else { POLL };
    let actions = window.dispatch(Some(poll)).map_err(|e| e.to_string())?;
    let closing = window.window().close_requested();
    let keys = window.take_unhandled_keys();
    let pointer = window.take_pointer_events();
    let pasted = window.take_pasted();
    let from = paste_from(window);
    std::mem::swap(window.ui_mut(), &mut editor.ui);
    let result = (|| {
        if editor.ui.size() != *size {
            // the first real size: the line the address named (another device) is in sight
            let first = *size == Size::new(0.0, 0.0);
            *size = editor.ui.size();
            editor.rebuild()?;
            if first {
                editor.show_caret()?;
            }
        }
        editor.poll_save()?;
        editor.poll_print()?;
        deliver(picker, editor)?;
        editor.set_paste_from(from)?;
        // the text sees the pointer first: a click that answers a question must not also
        // land on the text below the question once it is gone
        for event in pointer {
            editor.pointer(event)?;
        }
        editor.actions(actions)?;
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
    window.set_typing(editor.text_focused()); // the on-screen keyboard, once a finger was there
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

/// Where the text in the clipboard comes from, when that is another device.
fn paste_from(window: &UiWindow) -> Option<ultar_editor::app::PasteFrom> {
    window
        .clipboard_origin()
        .map(|o| ultar_editor::app::PasteFrom {
            device: o.device,
            image: o.image,
            size: o.size,
            age_s: o.age_s,
        })
}

/// Does what the editor asked of the window; `false` for closing.
fn follow(window: &mut UiWindow, o: Out, picker: &Picker) -> Result<bool, String> {
    match o {
        Out::Close => return Ok(false),
        Out::Copy(text) => window.offer_text(text).map_err(|e| e.to_string())?,
        Out::Paste => window.request_paste().map_err(|e| e.to_string())?,
        // to edit: Ctrl+S then saves into the file the person chose
        Out::PickOpen => picker.ask(Purpose::Edit, String::new()),
        Out::PickSave(name) => picker.ask(Purpose::Save, ultar_pick::save_start(&name)),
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

/// What the device mesh was told last.
#[derive(Default)]
struct Shared {
    offering: Offering,
    file: Option<String>,
    /// The line last said, and the one the caret is in now since when.
    said: usize,
    now: (usize, Duration),
}

/// How long the caret stays in a line before the mesh hears of it: not every key is a call.
const SETTLED: Duration = Duration::from_millis(700);

/// Tells the device mesh which document is open, with the launcher's offer of its saved
/// file and the line the caret is in, so the person can continue there on another device.
/// Said again only when the editor shows another file, or another line for [`SETTLED`].
fn report(picker: &Picker, editor: &Editor, shared: &mut Shared, time: Duration) {
    let Some(bus) = picker.bus() else {
        return;
    };
    let line = editor.doc.caret().line;
    if shared.now.0 != line {
        shared.now = (line, time);
    }
    let moved = shared.said != line && time.saturating_sub(shared.now.1) >= SETTLED;
    let key = editor.doc.shared_key();
    let open = || editor.doc.shared_file();
    let file = shared.offering.id(bus, key.as_deref(), open);
    if shared.file == file && !moved {
        return;
    }
    if file.is_some() {
        let title = editor.doc.name().unwrap_or_default();
        let uri = ultar_editor::place::at_line(line);
        ultar_pick::report(bus, APP_ID, &title, Some(&uri), file.clone());
    }
    shared.file = file;
    shared.said = line;
}

fn run(o: Options) -> Result<(), String> {
    let picker = Picker::connect(o.bus.as_deref(), APP_ID);
    let (mut window, mut editor) = open(o)?;
    std::mem::swap(window.ui_mut(), &mut editor.ui);
    let printer = picker.bus().cloned().map(BusPrinter);
    let printer = printer.map(|b| Arc::new(b) as Arc<dyn PrintPort>);
    let offered = editor.set_printer(printer).map_err(|e| format!("{e:?}"));
    std::mem::swap(window.ui_mut(), &mut editor.ui);
    offered?;
    let mut size = Size::new(0.0, 0.0);
    let mut shared = Shared::default();
    let start = std::time::Instant::now();
    loop {
        match turn(&mut window, &mut editor, &mut size, &picker) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => {
                // the compositor is gone (the end of the session): the last words too
                editor.tick(Duration::MAX);
                return Err(e);
            }
        }
        report(&picker, &editor, &mut shared, start.elapsed());
        editor.tick(start.elapsed());
    }
    editor.closed();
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
