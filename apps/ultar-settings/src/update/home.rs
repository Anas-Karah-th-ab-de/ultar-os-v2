//! The start page (UI plan §3.4, L6d) and "What changed?" (L6a): what they read, and their
//! clicks – a state card opens its area, "Show all" the history; "Take back" and "Install
//! now" are the clicks of the history and the Updates page ([`super::security`],
//! [`super::drivers`]).

use super::{open_area, Ctl, Outcome};
use crate::action::Act;
use crate::areas::index_of;
use crate::service::Ports;
use crate::state::State;
use ultar_ui::event::ActionKind;

/// Area id of "What changed?".
pub const HISTORY: &str = "history";

/// Reads everything the six cards and the last changes show: the network, sound, Bluetooth
/// and energy states, the security facts with the updater and the history, the storage and
/// the person (for the greeting). A service that cannot be read leaves its card saying so.
pub fn load(state: &mut State, ports: &mut Ports) {
    super::load_summary(state, ports);
    state.status.audio = ports.status.audio().ok();
    state.drivers.firmware = ports.update.progress();
    super::security::load(state, ports);
    super::more::load(state, ports, "storage");
    super::more::load(state, ports, "users");
}

/// `true` for the actions of this part.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::HomeCard(_) | Act::OpenHistory)
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if kind != ActionKind::Activated {
        return Outcome::default();
    }
    let area = match act {
        Act::HomeCard(area) => Some(area),
        Act::OpenHistory => index_of(HISTORY),
        _ => None,
    };
    match area {
        Some(area) => Outcome {
            nav: true,
            ..open_area(c.state, c.ports, area)
        },
        None => Outcome::default(),
    }
}
