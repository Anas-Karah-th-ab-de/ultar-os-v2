//! Keys of the shell (DESKTOP-SPEC §5.4, as on Windows where the function exists): Super =
//! the start surface, Super+Tab = overview, Super+A = all apps (the start surface's groups),
//! Super+S / Super+R = search (the start surface's field), Super+X = the
//! quick menu, Super+D = show desktop and back, Super+M = minimise all, Super+Shift+M =
//! bring them back, Super+N = calendar and notifications, Super+K = continue on another
//! device, Super+P = display modes (steps; Enter confirms, Esc cancels), Super+1…9 = app n
//! of the bar, Super+I = Settings, Super+E = Files, Print or Super+Shift+S = screenshot,
//! Super+H = the helper, Super+Shift+H = ask it what is on the screen, Super+V = what was
//! copied last. Esc closes what is open. The compositor sends none of them while the session is locked, and keeps
//! Super+Space for the input language.

use super::bar::{calendar, launch, search, FILES, SETTINGS};
use super::system_menu::{restore_desktop, show_desktop};
use super::Opening;
use super::{Effect, Outcome, Shell};
use crate::model::services::Call;
use crate::model::{Open, StartView};
use crate::view::projection::MODES;
use crate::view::Target;
use ultar_ui::event::Key;

/// Linux key codes of the shortcuts.
mod code {
    pub const SUPER_L: u16 = 125;
    pub const SUPER_R: u16 = 126;
    pub const TAB: u16 = 15;
    pub const A: u16 = 30;
    pub const S: u16 = 31;
    pub const D: u16 = 32;
    pub const X: u16 = 45;
    pub const V: u16 = 47;
    pub const N: u16 = 49;
    pub const R: u16 = 19;
    pub const P: u16 = 25;
    pub const I: u16 = 23;
    pub const E: u16 = 18;
    pub const M: u16 = 50;
    pub const H: u16 = 35;
    pub const K: u16 = 37;
    pub const PRINT: u16 = 99;
    pub const ONE: u16 = 2;
    pub const NINE: u16 = 10;
}

pub(super) fn on_shell_key(s: &mut Shell, key: u16, shift: bool) -> Outcome {
    match key {
        code::SUPER_L | code::SUPER_R => super::start::toggle(s, StartView::Home),
        code::TAB => s.toggle(Open::Overview),
        code::A => super::start::toggle(s, StartView::All),
        code::X => s.toggle(Open::SystemMenu),
        // The screenshot: Print, and Super+Shift+S (the whole screen, no region yet).
        code::PRINT => screenshot(s),
        code::S if shift => screenshot(s),
        // No "Run" dialog: Super+R opens the search too (it starts apps and commands).
        code::S | code::R => search(s),
        code::D => show_desktop(s, true),
        code::V => s.toggle(Open::Clips),
        code::N => calendar(s),
        // Incognito of the helper: Super+Shift+P.
        code::P if shift => super::helper::incognito(s),
        code::P => step_projection(s),
        code::I => launch(s, SETTINGS, Opening::start()),
        code::E => launch(s, FILES, Opening::start()),
        // Board MeshSend: Super+K (Windows' "cast": on to another device).
        code::K => super::handoff::send(s, None),
        code::M if shift => restore_desktop(s),
        code::M => show_desktop(s, false),
        // The quick question.
        // "What is on the screen?": Super+Shift+H
        code::H if shift => super::helper::look(s),
        code::H => super::helper::toggle(s),
        n @ code::ONE..=code::NINE => {
            let index = usize::from(n - code::ONE);
            match s.d.bar_apps().get(index) {
                Some(tile) => {
                    let app = tile.app.id.clone();
                    match tile.waiting().or(tile.windows.last()) {
                        Some(w) => {
                            s.d.open = Open::None;
                            Outcome::effect_and_close(Effect::Window(
                                w.id,
                                ultar_surface::proto::WindowAction::Activate,
                            ))
                        }
                        None => launch(s, &app, Opening::start()),
                    }
                }
                None => Outcome::none(),
            }
        }
        _ => Outcome::none(),
    }
}

/// The screenshot service saves it into the person's Pictures (the call of `qs.shot`);
/// nothing while the shell is not on the bus.
fn screenshot(s: &Shell) -> Outcome {
    if s.d.presence.bus {
        Outcome::effect(Effect::Service(Call::Screenshot))
    } else {
        Outcome::none()
    }
}

/// Super+P: opens the panel at the current mode, then steps through the four.
fn step_projection(s: &mut Shell) -> Outcome {
    s.d.open = match s.d.open {
        Open::Projection(mode) => Open::Projection((mode + 1) % MODES.len()),
        _ => Open::Projection(s.projection),
    };
    Outcome::surfaces()
}

/// A key the popup did not use itself; `focused`: what has the keys in it.
pub(super) fn on_popup_key(s: &mut Shell, key: &Key, focused: Option<&Target>) -> Outcome {
    if let Some(out) = super::clips::on_key(s, key, focused) {
        return out;
    }
    match (s.d.open, key) {
        // Esc in the join dialog: back to the networks.
        (Open::Quick(crate::model::QuickPage::WifiJoin), Key::Escape) => super::network::cancel(s),
        (Open::Helper, Key::Escape) => super::helper::escape(s),
        (_, Key::Escape) => s.close(),
        (Open::Projection(_), Key::Enter) => confirm_projection(s),
        _ => Outcome::none(),
    }
}

/// Enter or a click: the highlighted mode; the "keep?" dialog follows from the settings
/// service.
pub(super) fn confirm_projection(s: &mut Shell) -> Outcome {
    let Open::Projection(mode) = s.d.open else {
        return Outcome::none();
    };
    s.projection = mode;
    s.d.open = Open::None;
    Outcome::effect_and_close(Effect::DisplayMode(mode))
}
