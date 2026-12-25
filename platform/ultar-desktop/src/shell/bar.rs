//! Clicks on the bar (CLICKS.md: Main / DesktopBottom, `shell.*`).

use super::Opening;
use super::{Effect, Outcome, Shell};
use crate::model::{Open, QuickPage, StartView};
use crate::view::Target;
use ultar_surface::proto::{WindowAction, WindowState};
use ultar_ui::event::ActionKind;

/// App id of Files (trash, drives).
pub const FILES: &str = "org.ultar.files";
/// The trash, as Files opens it (`[open] schemes` of Files).
pub const TRASH_URI: &str = "trash:///";
/// App id of Settings.
pub const SETTINGS: &str = "org.ultar.settings";
/// The Calendar app (appointments, `calendar://event/<id>`).
pub const CALENDAR: &str = crate::model::apps::CALENDAR;
/// The Store (app pages and removal, `store://app/<id>`).
pub const STORE: &str = "org.ultar.store";

pub(super) fn on_bar(s: &mut Shell, target: &Target, kind: &ActionKind) -> Outcome {
    match (target, kind) {
        (Target::App(i), ActionKind::MiddleClicked) => new_window(s, *i),
        // shell.status.network: a click on the network symbol (always the first status
        // icon) opens the Wi-Fi page; on another symbol, the tiles.
        (Target::Status, ActionKind::Selected(0)) => super::network::wifi_from_bar(s),
        (Target::Status, ActionKind::Selected(_)) => activated(s, target),
        (_, ActionKind::Activated) => activated(s, target),
        _ => Outcome::none(),
    }
}

fn activated(s: &mut Shell, target: &Target) -> Outcome {
    match target {
        // shell.trash: the trash in Files.
        Target::Trash => launch(s, FILES, Opening::uri(TRASH_URI)),
        Target::Drive(i) => match s.d.svc.drives.as_ref().and_then(|d| d.get(*i)) {
            Some(drive) => {
                let uri = drive.uri.clone();
                launch(s, FILES, Opening::uri(uri))
            }
            None => Outcome::none(),
        },
        // shell.more_drives: every drive on "This device" of Files.
        Target::MoreDrives => {
            let page = format!("{}?action=device", super::HOME_URI);
            launch(s, FILES, Opening::uri(page))
        }
        // shell.start: the start surface; a second click closes.
        Target::Start => super::start::toggle(s, StartView::Home),
        // shell.overview (top bar): opens; a second click closes.
        Target::Overview => s.toggle(Open::Overview),
        // shell.apps (dock): every app, in the start surface's groups.
        Target::AllApps => super::start::toggle(s, StartView::All),
        Target::Search => search(s),
        Target::App(i) => app_clicked(s, *i),
        Target::Keyboard => s.toggle(Open::KeyboardMenu),
        // shell.appmenu: the menu of the active app.
        Target::AppMenu => s.toggle(Open::AppMenu),
        Target::Status => s.toggle(Open::Quick(QuickPage::Tiles)),
        Target::Clock => calendar(s),
        // The shield: Settings › Privacy & security, where every line says what it is.
        Target::Shield => launch(s, SETTINGS, Opening::settings_page("privacy")),
        Target::Recording => s.toggle(Open::SignsMenu),
        _ => Outcome::none(),
    }
}

/// shell.search (and Super+S): the start surface with the caret in its field (never
/// closes it).
pub(super) fn search(s: &mut Shell) -> Outcome {
    super::start::search(s)
}

/// shell.clock (and Super+N): the calendar and notifications; a second time closes.
pub(super) fn calendar(s: &mut Shell) -> Outcome {
    // The sheet lists every notification: the banners go.
    s.d.notes.hide_banners();
    s.toggle(Open::Calendar)
}

/// Starts an app (the click's token goes with it); closes what is open. The assistant is no
/// package of the launcher: its tile, pin, search hit or menu opens the shell's helper sheet
/// (asking the launcher for it ended in "unknown app" and a banner, nothing opened).
pub(super) fn launch(s: &mut Shell, app: &str, open: Opening) -> Outcome {
    if app == crate::model::apps::ASSISTANT {
        s.d.open = Open::Helper;
        return Outcome::surfaces();
    }
    s.d.open = Open::None;
    Outcome::effect_and_close(Effect::Launch {
        app: app.to_owned(),
        open,
    })
}

/// shell.app click: start it, raise its window, or – with several windows – choose one. A
/// window that waits behind the one in use (the tile is marked) comes first.
fn app_clicked(s: &mut Shell, index: usize) -> Outcome {
    let tiles = s.d.bar_apps();
    let Some(tile) = tiles.get(index) else {
        return Outcome::none();
    };
    if let Some(waiting) = tile.waiting() {
        s.d.open = Open::None;
        return Outcome::effect_and_close(Effect::Window(waiting.id, WindowAction::Activate));
    }
    match tile.windows.as_slice() {
        [] => {
            // a start from the bar goes into "Recent" too (G1 18.12., OFFEN-PLAN 11.24 (c))
            let app = tile.app.id.clone();
            let mut out = launch(s, &app, Opening::start());
            let record = crate::model::history::Record::App(app);
            out.effects.extend(super::history::remember(s, record));
            out
        }
        [w] => {
            // Its only window: raise it, or minimise it when it is in front (taskbar habit).
            let action = if w.focused && w.state != WindowState::Minimized {
                WindowAction::Minimize
            } else {
                WindowAction::Activate
            };
            s.d.open = Open::None;
            Outcome::effect_and_close(Effect::Window(w.id, action))
        }
        _ => {
            s.d.open = Open::TileMenu(index);
            Outcome::surfaces()
        }
    }
}

/// Middle click: a new window of the app.
fn new_window(s: &mut Shell, index: usize) -> Outcome {
    match s.d.bar_apps().get(index) {
        Some(tile) => {
            let app = tile.app.id.clone();
            launch(s, &app, Opening::new_window())
        }
        None => Outcome::none(),
    }
}
