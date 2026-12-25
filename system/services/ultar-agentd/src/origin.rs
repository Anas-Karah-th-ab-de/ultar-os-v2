//! Where a request comes from, and what that closes (SECURITY-AUDIT S-05, plan 5.3).
//!
//! The bus names the caller of every request; the broker checked it, the request cannot
//! claim another. Four ways in:
//!
//! * **typed** (`agent.ask` of the shell): the person in front of the device.
//! * **spoken** (`agent.ask_voice` of voice control): whoever is in the room.
//! * **a paired device** (`agent.ask` of `system.mesh`): someone elsewhere – the person's own
//!   device, but neither here nor checked by this device. Its words are data from outside: every
//!   change but the harmless ones is confirmed by the person here in the system dialog first
//!   ([`crate::untrusted`]), as after a web page.
//! * **a stored flow** (its trigger): nobody asked just now; what it was told to do was stored
//!   earlier and counts as data from outside as well (S-13).
//!
//! Whether anybody is at the device comes from the lock screen (`lock.state`): while the
//! session is locked a typed, spoken or remote request reaches only the harmless tools that
//! look ([`crate::tools::LOCKED_CLOSED`]). Until the lock screen told it, the state is unknown:
//! a spoken request and one of a paired device are then taken as made at a locked device (fail
//! closed); a typed one is not – only the person's own session shows the shell. A flow is not
//! closed by the lock here: it does not start at all while the session is locked or its state
//! is unknown – it waits until the person is back (OFFEN-PLAN 5.10, `service_flows.rs`) – and
//! each of its changes waits for the person's confirmation anyway.
//! The origin is in the audit log with every request (`origin`, `locked`, `outside`).

use crate::tools::Limits;
use ultar_bus::messages::agent::AskMode;

/// The bus identity of the device mesh: its requests come from a paired device.
pub const MESH: &str = "system.mesh";

/// Where a request comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    /// Typed in the shell.
    Ask,
    /// Spoken; `locked`: voice control heard it while it took the screen for locked.
    Voice {
        /// Voice control took the screen for locked.
        locked: bool,
    },
    /// From a paired device (through the mesh).
    Mesh,
    /// A stored flow, started by its trigger.
    Flow,
    /// The person takes the changes of a request back (`agent.undo`, the shell or Settings).
    Undo,
    /// The person said "Do it" to what the helper proposed (`agent.suggestion_answer`).
    Suggestion,
}

impl Origin {
    /// The origin of a request of `caller` (its bus identity); `voice`: it came as
    /// `agent.ask_voice`, with the lock state voice control saw.
    pub fn of(caller: &str, voice: Option<bool>) -> Self {
        match voice {
            _ if caller == MESH => Self::Mesh,
            Some(locked) => Self::Voice { locked },
            None => Self::Ask,
        }
    }

    /// The word in the audit log.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Voice { .. } => "voice",
            Self::Mesh => "mesh",
            Self::Flow => "flow",
            Self::Undo => "undo",
            Self::Suggestion => "suggestion",
        }
    }

    /// Whether nobody is known to be at the device for a request of this origin, with the
    /// session `device_locked` (`None`: the lock screen has not told yet).
    pub const fn locked(self, device_locked: Option<bool>) -> bool {
        match (self, device_locked) {
            (Self::Flow, _) => false,
            (_, Some(true)) | (Self::Voice { locked: true }, _) => true,
            (Self::Voice { .. } | Self::Mesh, None) => true,
            (Self::Ask | Self::Undo | Self::Suggestion, None) | (_, Some(false)) => false,
        }
    }

    /// What is open for one request of this origin: the person's `base` limits, closed further
    /// by the lock, by data from outside, by "answer only" (`mode`) and by incognito.
    pub fn limits(
        self,
        base: &Limits,
        device_locked: Option<bool>,
        mode: AskMode,
        incognito: bool,
    ) -> Limits {
        let mut limits = base.clone();
        limits.locked = self.locked(device_locked);
        limits.from_outside = matches!(self, Self::Mesh | Self::Flow);
        limits.read_only |= matches!(mode, AskMode::General | AskMode::Screen | AskMode::Clip);
        // the person asked about the screen right here (the tab "On the screen",
        // Super+Shift+H): the helper may look once, after the system dialog – never for a
        // request by voice, from a paired device or a flow, never while locked or incognito
        if mode == AskMode::Screen && self == Self::Ask && !limits.locked {
            limits.see_screen = true;
        }
        limits.see_screen &= !incognito;
        limits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{find, TOOLS};

    const STATES: [Option<bool>; 3] = [None, Some(false), Some(true)];

    #[test]
    fn the_caller_decides_where_a_request_comes_from() {
        assert_eq!(Origin::of("system.shell", None), Origin::Ask);
        assert_eq!(
            Origin::of("system.voiced", Some(true)),
            Origin::Voice { locked: true }
        );
        // the mesh is a paired device, also if it came as a spoken request
        assert_eq!(Origin::of(MESH, None), Origin::Mesh);
        assert_eq!(Origin::of(MESH, Some(false)), Origin::Mesh);
        let words: Vec<&str> = [Origin::Ask, Origin::Voice { locked: false }, Origin::Mesh]
            .iter()
            .chain(&[Origin::Flow])
            .map(|o| o.word())
            .collect();
        assert_eq!(words, ["ask", "voice", "mesh", "flow"]);
    }

    #[test]
    fn a_locked_or_unknown_device_closes_every_change_for_a_paired_device() {
        let open = Limits::default();
        for state in STATES {
            let mesh = Origin::Mesh.limits(&open, state, AskMode::Auto, false);
            assert!(mesh.from_outside, "{state:?}");
            assert_eq!(mesh.locked, state != Some(false), "{state:?}");
        }
        // locked or unknown: nothing but harmless looking, whatever the tool
        let mesh = Origin::Mesh.limits(&open, None, AskMode::Act, false);
        for tool in TOOLS.iter() {
            let harmless = tool.risk == crate::tools::Risk::Reads
                && !crate::tools::LOCKED_CLOSED.contains(&tool.name);
            assert_eq!(mesh.closes(tool).is_none(), harmless, "{}", tool.name);
        }
        assert!(mesh.closes(find("recall").unwrap()).is_some());
        assert!(mesh.closes(find("battery").unwrap()).is_none());
    }

    #[test]
    fn the_lock_state_of_the_device_closes_typed_and_spoken_requests_too() {
        let open = Limits::default();
        let ask = |state| Origin::Ask.limits(&open, state, AskMode::Auto, false);
        assert!(!ask(None).locked && !ask(Some(false)).locked && ask(Some(true)).locked);
        assert!(!ask(Some(true)).from_outside);
        let voice = |locked, state| {
            Origin::Voice { locked }
                .limits(&open, state, AskMode::Auto, false)
                .locked
        };
        // unknown is locked for a voice; voice control's own word counts too
        assert!(voice(false, None) && voice(true, Some(false)) && voice(false, Some(true)));
        assert!(!voice(false, Some(false)));
        // taking back is the person's own request: as typed
        let undo = |state| Origin::Undo.limits(&open, state, AskMode::Act, false);
        assert!(!undo(None).locked && undo(Some(true)).locked && !undo(None).from_outside);
        assert_eq!(Origin::Undo.word(), "undo");
        // a flow is not closed by the lock, but every change of it is from outside
        for state in STATES {
            let flow = Origin::Flow.limits(&open, state, AskMode::Act, false);
            assert!(!flow.locked && flow.from_outside);
        }
    }

    #[test]
    fn answer_only_and_incognito_close_what_they_close_for_every_origin() {
        let base = Limits {
            see_screen: true,
            ..Limits::default()
        };
        for origin in [Origin::Ask, Origin::Mesh, Origin::Flow] {
            let general = origin.limits(&base, Some(false), AskMode::General, false);
            assert!(general.read_only && general.see_screen);
            let quiet = origin.limits(&base, Some(false), AskMode::Act, true);
            assert!(!quiet.read_only && !quiet.see_screen);
        }
        // what the person switched off stays off
        let look = Limits {
            read_only: true,
            ..Limits::default()
        };
        assert!(
            Origin::Ask
                .limits(&look, None, AskMode::Act, false)
                .read_only
        );
    }

    #[test]
    fn asking_about_the_screen_lets_only_the_person_at_the_device_look_once() {
        // the setting is off: the helper does not look on its own
        let off = Limits::default();
        let asked = Origin::Ask.limits(&off, Some(false), AskMode::Screen, false);
        assert!(asked.see_screen && asked.read_only);
        assert!(
            Origin::Ask
                .limits(&off, None, AskMode::Screen, false)
                .see_screen
        );
        // not while locked, not incognito, not by voice, a paired device or a flow
        assert!(
            !Origin::Ask
                .limits(&off, Some(true), AskMode::Screen, false)
                .see_screen
        );
        assert!(
            !Origin::Ask
                .limits(&off, Some(false), AskMode::Screen, true)
                .see_screen
        );
        for origin in [Origin::Voice { locked: false }, Origin::Mesh, Origin::Flow] {
            assert!(
                !origin
                    .limits(&off, Some(false), AskMode::Screen, false)
                    .see_screen
            );
        }
        // any other tab leaves the setting as it is
        assert!(
            !Origin::Ask
                .limits(&off, Some(false), AskMode::General, false)
                .see_screen
        );
    }
}
