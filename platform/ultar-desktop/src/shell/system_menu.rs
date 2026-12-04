//! The quick menu of Super+X, as on Windows (also the secondary button on the start
//! button): places of Settings, the system apps, search, show desktop, lock, and the power
//! menu. Only what works now is listed – an app that is not installed, or anything to start
//! while the launcher does not answer, is left out instead of shown as a dead line.
//! "Show desktop" (Super+D, Super+M, Super+Shift+M) lives here too.

use super::bar::{launch, search, FILES, SETTINGS};
use super::desk::TERMINAL;
use super::{Effect, Opening, Outcome, Shell};
use crate::model::Open;
use ultar_surface::proto::{ShellWindow, WindowAction, WindowState, ALL_WORKSPACES};
use ultar_ui::widgets::{Label, Menu, MenuItem};

/// App id of Drives.
const DISKS: &str = "org.ultar.disks";

/// Item ids start here (index into [`ENTRIES`]).
const BASE: u32 = 500;

/// What an entry does.
#[derive(Debug, Clone, Copy)]
enum Go {
    /// A page of Settings (`settings://<page>`), with its text.
    Page(&'static str, &'static str),
    /// An app, under its own name.
    App(&'static str),
    /// The search.
    Search,
    /// Show the desktop.
    Desk,
    /// Lock the screen.
    Lock,
    /// The power menu (suspend, restart, power off, sign out, switch user).
    Power,
}

/// The entries in Windows' order, each with its group (a line separates the groups).
const ENTRIES: [(Go, u8); 13] = [
    (Go::Page("apps", "desk.sys.apps"), 0),
    (Go::Page("power", "desk.sys.power"), 0),
    (Go::Page("about", "desk.sys.about"), 0),
    (Go::Page("drivers", "desk.sys.drivers"), 0),
    (Go::Page("network", "desk.sys.network"), 0),
    (Go::App(DISKS), 0),
    (Go::App(TERMINAL), 0),
    (Go::App(SETTINGS), 1),
    (Go::App(FILES), 1),
    (Go::Search, 1),
    (Go::Desk, 2),
    (Go::Lock, 2),
    (Go::Power, 2),
];

/// The text of an entry, or `None` while it cannot work.
fn label(s: &Shell, go: Go) -> Option<Label> {
    let app = |id: &str| {
        let installed = s.d.catalog.iter().find(|a| a.id == id);
        installed.filter(|_| s.d.presence.launcher)
    };
    match go {
        Go::Page(_, key) => app(SETTINGS).map(|_| Label::key(key)),
        Go::App(id) => app(id).map(|a| a.label()),
        Go::Search => Some(Label::key("desk.bar.search")),
        Go::Desk => Some(Label::key("desk.sys.desktop")),
        Go::Lock => Some(Label::key("desk.qs.lock")),
        Go::Power => Some(Label::key("desk.sys.shutdown")),
    }
}

/// The menu.
pub(super) fn menu(s: &Shell) -> Menu {
    let mut items: Vec<MenuItem> = Vec::with_capacity(ENTRIES.len());
    let mut last = None;
    for (i, (go, group)) in ENTRIES.iter().enumerate() {
        let Some(label) = label(s, *go) else {
            continue;
        };
        let item = MenuItem::new(BASE + i as u32, label);
        items.push(if last.is_some_and(|g| g != *group) {
            item.separated()
        } else {
            item
        });
        last = Some(*group);
    }
    Menu::new(items)
}

/// A chosen entry (the menu is closed already).
pub(super) fn chosen(s: &mut Shell, id: u32) -> Outcome {
    let entry = id.checked_sub(BASE).and_then(|i| ENTRIES.get(i as usize));
    let Some((go, _)) = entry.filter(|(go, _)| label(s, *go).is_some()) else {
        return Outcome::none();
    };
    match *go {
        Go::Page(page, _) => launch(s, SETTINGS, Opening::settings_page(page)),
        Go::App(app) => launch(s, app, Opening::start()),
        Go::Search => search(s),
        Go::Desk => show_desktop(s, true),
        Go::Lock => Outcome::effect_and_close(Effect::Lock),
        // The same menu the quick settings open: its entries, its calls.
        Go::Power => {
            s.d.open = Open::PowerMenu;
            Outcome::surfaces()
        }
    }
}

/// The windows of the shown workspace (and those on all).
fn here(s: &Shell) -> impl Iterator<Item = &ShellWindow> {
    let current = s.d.overview.workspaces.map_or(0, |w| w.0);
    let shown = move |w: &&ShellWindow| w.workspace == current || w.workspace == ALL_WORKSPACES;
    s.d.windows.iter().filter(shown)
}

/// Show desktop: minimises every window of the shown workspace (Super+M, Super+D). With
/// none open and `toggle` (Super+D again), those it minimised come back.
pub(super) fn show_desktop(s: &mut Shell, toggle: bool) -> Outcome {
    let open: Vec<u32> = here(s)
        .filter(|w| w.state != WindowState::Minimized)
        .map(|w| w.id)
        .collect();
    if open.is_empty() {
        return if toggle {
            restore_desktop(s)
        } else {
            closed(s, Vec::new())
        };
    }
    s.desk_peek.clone_from(&open);
    let hide = |id| Effect::Window(id, WindowAction::Minimize);
    closed(s, open.into_iter().map(hide).collect())
}

/// Super+Shift+M (and the way back of Super+D): the windows "show desktop" minimised come
/// back, bottom first, so the one that was in front is in front again.
pub(super) fn restore_desktop(s: &mut Shell) -> Outcome {
    let back = std::mem::take(&mut s.desk_peek);
    let effects = here(s)
        .filter(|w| w.state == WindowState::Minimized && back.contains(&w.id))
        .map(|w| Effect::Window(w.id, WindowAction::Activate))
        .collect();
    closed(s, effects)
}

/// The effects, with whatever is open closed.
fn closed(s: &mut Shell, effects: Vec<Effect>) -> Outcome {
    s.d.open = Open::None;
    Outcome {
        effects,
        bar: true,
        popup: true,
    }
}
