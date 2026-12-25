//! What the home screen's arranging does (OFFEN-PLAN 11.15), shared by the window of the tests
//! ([`crate::app::MobileApp`]) and the phone shell ([`crate::program::shell`]): "All apps",
//! a folder, the entries of an app's menu (long press), the folder's name and dropping a
//! dragged app ([`drop`]).

use crate::app::{apply_click, AppError, Effect, MobileApp};
use crate::click::Click;
use crate::model::drag::DropOn;
use crate::model::home::menu;
use crate::model::{Mobile, Screen};
use crate::view::Built;
use ultar_bus::messages::notify::OPEN_APP;
use ultar_ui::event::ActionKind;
use ultar_ui::geom::Point;
use ultar_ui::ui::NodeId;

/// What an action on the home screen's arranging means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeAction {
    /// Carry out this click.
    Click(Click),
    /// The open folder's name field changed (read its text).
    Rename,
}

/// The meaning of `kind` on `node` for the arranging (`None`: not one of its actions).
pub fn action(built: &Built, node: NodeId, kind: &ActionKind) -> Option<HomeAction> {
    match kind {
        // the long-press menu of an app's cell
        ActionKind::MenuChosen(item) => match built.click(node)? {
            Click::App(id) => Some(HomeAction::Click(Click::AppMenu(id.clone(), *item))),
            _ => None,
        },
        ActionKind::TextChanged if Some(node) == built.folder_name => Some(HomeAction::Rename),
        _ => None,
    }
}

/// Whether `click` is one of the arranging clicks ([`click`]).
pub fn owns(click: &Click) -> bool {
    matches!(
        click,
        Click::AllApps | Click::Folder(_) | Click::AppMenu(..)
    )
}

/// Carries out an arranging click; `true` when the model changed. Opening from the menu is a
/// tap on the app.
pub fn click(m: &mut Mobile, click: Click, per_page: usize, effects: &mut Vec<Effect>) -> bool {
    match click {
        Click::AllApps => m.go(Screen::Apps),
        Click::Folder(id) => m.open_folder(id),
        Click::AppMenu(id, menu::OPEN) => {
            return apply_click(m, Click::App(id), per_page, effects);
        }
        Click::AppMenu(app, item @ (menu::DETAILS | menu::REMOVE)) => {
            effects.push(Effect::Store(app, item == menu::REMOVE));
            return false;
        }
        Click::AppMenu(id, item) => return m.app_menu(&id, item),
        _ => return false,
    }
    true
}

impl MobileApp {
    /// An action of the arranging on `node` (the menu of an app, the folder's name).
    pub(crate) fn home_action(
        &mut self,
        node: NodeId,
        kind: &ActionKind,
        effects: &mut Vec<Effect>,
    ) -> Result<bool, AppError> {
        Ok(match action(&self.built, node, kind) {
            Some(HomeAction::Click(c)) => self.click(c, effects),
            Some(HomeAction::Rename) => rename(&mut self.model, self.ui.text(node)?),
            None => false,
        })
    }
}

/// A drag of `node` ended `delta` away over `target` (`None`: over nothing). On the home screen
/// and in an open folder a dragged app moves to the place it was dropped on
/// ([`Mobile::drop_app`]); dropped over nothing a sideways drag on the home screen turns the
/// page like a swipe (`rtl`: Arabic reading direction). `None`: not a drag of the arranging.
pub fn drop(
    m: &mut Mobile,
    built: &Built,
    (node, delta, target): (NodeId, Point, Option<NodeId>),
    rtl: bool,
    per_page: usize,
) -> Option<bool> {
    if !matches!(m.screen, Screen::Home | Screen::Folder) {
        return None;
    }
    let Some(Click::App(app)) = built.click(node).cloned() else {
        return None;
    };
    let on = match target {
        Some(t) if Some(t) == built.dock => Some(DropOn::Dock),
        Some(t) => match built.click(t) {
            Some(Click::App(other)) => Some(DropOn::App(other.clone())),
            Some(Click::Folder(id)) => Some(DropOn::Folder(*id)),
            _ => None,
        },
        None => None,
    };
    Some(match on {
        Some(on) => m.drop_app(&app, &on),
        None if m.screen == Screen::Home
            && delta.x.abs() >= crate::app::SWIPE
            && delta.x.abs() > delta.y.abs() =>
        {
            m.turn_page((delta.x < 0.0) != rtl, per_page);
            true
        }
        None => false,
    })
}

/// The open folder gets `name`; the tree is not built again (the field keeps what is typed).
pub fn rename(m: &mut Mobile, name: &str) -> bool {
    if let Some(id) = m.launcher.folder {
        m.launcher.layout.rename(id, name);
        m.launcher.dirty = true;
    }
    false
}

/// The notifications of the quick settings: dismiss one, clear all, or a button of one (the
/// app does the work through `notify.invoke`; the notification goes with the tap). "Open"
/// ([`OPEN_APP`]) opens the app, as a tap on its icon.
pub fn notes_click(m: &mut Mobile, click: Click, effects: &mut Vec<Effect>) {
    match click {
        Click::Dismiss(id) => {
            m.dismiss(id);
            effects.push(Effect::Dismiss(id));
        }
        Click::NoteAction(id, i) => {
            let note = m.notes.iter().find(|n| n.id == id);
            let pressed = note.and_then(|n| {
                let action = n.actions.get(i)?.0.clone();
                Some((action, n.app.clone(), n.sender.clone()))
            });
            if let Some((action, app, sender)) = pressed {
                m.dismiss(id);
                let opens = action == OPEN_APP;
                effects.push(Effect::Invoke(id, action, sender));
                if opens {
                    crate::app::open_app(m, &app, effects);
                }
            }
        }
        Click::ClearAll => {
            let ids = m.notes.drain(..).map(|n| n.id).collect();
            effects.push(Effect::ClearNotes(ids));
        }
        _ => {}
    }
}
