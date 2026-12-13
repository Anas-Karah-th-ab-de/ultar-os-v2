//! The app's window: shows the logic of `src/lib.rs` with `ultar-ui` widgets and keeps the
//! state in the app's own data area. It runs only in the app's own cell, after the person
//! installed the app; the Code-Werkstatt builds it but never runs it.

use std::path::PathBuf;
use std::time::Duration;
use ultar_i18n::{Lang, Translator};
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::event::ActionKind;
use ultar_ui::layout::{Flex, Padding};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, Space, ThemeKind};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label, List, ListItem, Text, TextField};
use ultar_ui::Size;

/// The app's name in its window.
const TITLE: &str = "@NAME@";
const POLL: Duration = Duration::from_millis(100);

fn data_file() -> PathBuf {
    let data = std::env::var_os("ULTAR_APP_DATA").unwrap_or_else(|| "/data".into());
    PathBuf::from(data).join("state.json")
}

/// The window's nodes that mean something.
struct Nodes {
    field: NodeId,
    add: NodeId,
    items: Vec<NodeId>,
}

fn build(ui: &mut Ui, state: &logik::State, typed: &str) -> Result<Nodes, UiError> {
    ui.clear();
    ui.set_root_flex(Flex::column().gap(Space::S12).padding(Padding::all(Space::S16)));
    let root = ui.root();
    ui.add(root, Text::new(Label::data(TITLE)))?;
    let field = ui.add(root, TextField::new(Label::data("New entry")).text(typed).labelled())?;
    let add = ui.add(root, Button::new(Label::data("Add")).variant(ButtonVariant::Primary))?;
    let list = ui.add(root, List::new().name(Label::data("Entries")))?;
    let mut items = Vec::new();
    for entry in &state.entries {
        items.push(ui.add(list, ListItem::new(Label::data(&entry.text)))?);
    }
    Ok(Nodes { field, add, items })
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let file = data_file();
    let mut state = logik::State::from_json(&std::fs::read_to_string(&file).unwrap_or_default());
    let lang = Lang::from_env();
    let env = PaintEnv::new(lang, ThemeKind::Dark).with_session(false);
    let ui = Ui::new(env, InputMode::Pointer, Size::new(720.0, 560.0), Translator::new(lang))?;
    let socket = std::env::var("ULTAR_COMPOSITOR_SOCKET")
        .unwrap_or_else(|_| "/run/ultar/ui/compositor".to_owned());
    let app_id = std::env::var("ULTAR_APP_ID").unwrap_or_else(|_| "local.app".to_owned());
    let client = Client::connect(std::path::Path::new(&socket), &app_id)?;
    let mut win = UiWindow::new(client, &WindowConfig::toplevel(TITLE), ui)?;
    let mut typed = String::new();
    let mut nodes = build(win.ui_mut(), &state, &typed)?;
    loop {
        let actions = win.dispatch(Some(POLL))?;
        if win.window().close_requested() {
            return Ok(());
        }
        let mut changed = false;
        for a in actions {
            if a.node == nodes.field && a.kind == ActionKind::TextChanged {
                typed = win.ui_mut().text(a.node).unwrap_or_default().to_owned();
            } else if a.node == nodes.add && a.kind == ActionKind::Activated {
                changed |= state.add(&typed);
                typed.clear();
            } else if let Some(n) = nodes.items.iter().position(|&i| i == a.node) {
                state.remove(n);
                changed = true;
            }
        }
        if changed {
            std::fs::write(&file, state.to_json())?;
            nodes = build(win.ui_mut(), &state, &typed)?;
        }
        win.draw()?;
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{TITLE}: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
