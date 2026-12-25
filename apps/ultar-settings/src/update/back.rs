//! Back by keyboard (UI-UMBAU S15): Escape, or Alt with the arrow towards the start edge
//! (DESKTOP-SPEC §2 "Pfeil-Anfang → zurück": Alt+Left in English, Alt+Right in Arabic),
//! does what the page's back button does – one level up: a page below an area to that area,
//! a compact page to the list of areas.

use super::{Ctl, Outcome};
use crate::action::Act;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers};

/// The back buttons, the one of a page below an area first.
const BACK_BUTTONS: [Act; 8] = [
    Act::PageBack,
    Act::NightBack,
    Act::MemoryBack,
    Act::MeshBack,
    Act::ForeignBack,
    Act::AccountBack,
    // the problem solver's back button, the area in the breadcrumb of a page below it
    Act::Crumb(1),
    Act::Back,
];

/// The keys the window hands to the app before the widget tree moves the focus with them
/// (`UiWindow::set_shortcuts`): Alt with a left or right arrow.
pub fn is_shortcut(event: &Event) -> bool {
    matches!(
        event,
        Event::Key {
            key: Key::ArrowLeft | Key::ArrowRight, // physical: both arrows, the app decides
            modifiers,
        } if modifiers.alt && !modifiers.ctrl && !modifiers.shift && !modifiers.meta
    )
}

/// `true` for Alt with the arrow pointing to the start edge of the reading direction.
pub fn is_alt_back(key: Key, modifiers: Modifiers, rtl: bool) -> bool {
    let start = if rtl { Key::ArrowRight } else { Key::ArrowLeft }; // physical: per direction
    modifiers.alt && !modifiers.ctrl && !modifiers.shift && !modifiers.meta && key == start
}

/// Goes one level up like the page's back button (`None`: the page has none – a wide area
/// page is the top level).
pub fn back(c: &mut Ctl<'_>) -> Option<Outcome> {
    if c.state.dialog.is_some() {
        return None;
    }
    let node = BACK_BUTTONS.iter().find_map(|act| c.view.node(*act))?;
    Some(super::handle(c, node, ActionKind::Activated))
}
