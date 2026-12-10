//! The ways back on the real system ([`crate::undo`], SECURITY-AUDIT S-13): the state before a
//! change is read from the services, the way back is kept, and `agent.undo` uses it as a step of
//! the helper like any other.

use crate::audit::Entry;
use crate::toolbox::{flag, BusTools};
use crate::toolbox_system::shown;
use crate::tools::{self, Call, Limits, Outcome, Risk, Tool};
use crate::undo::{back_of, Change};
use std::time::Duration;
use ultar_bus::messages::agent::{StepOutcome, UndoOutcome, UndoStep};
use ultar_bus::messages::audio::AudioState;
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::net::NetState;
use ultar_bus::{Message, Topic};
use ultar_service::log::{Level, Record};

/// Longest wait for a service's state before a change: a state the bus keeps arrives at once;
/// without it the change is not held up, it is only named irreversible.
const LOOK_TIME: Duration = Duration::from_millis(500);
/// Key of the record that says whether a change can be taken back.
pub const KEY_REVERSIBLE: &str = "agent.audit.reversible";

impl BusTools<'_> {
    fn current<T: Topic + Message>(&self) -> Option<T> {
        let state = self.client.subscribe::<T>().ok()?;
        state.recv_timeout(LOOK_TIME).ok()
    }

    /// The state `call` changes, as text (`None`: a tool without a checked state, or the
    /// service does not tell).
    fn state_of(&self, call: &Call) -> Option<String> {
        Some(match call.tool.as_str() {
            "wifi" => self.current::<NetState>()?.wifi_on.to_string(),
            "airplane" => self.current::<NetState>()?.airplane.to_string(),
            "bluetooth" => self.current::<BluetoothState>()?.on.to_string(),
            "mute" => self.current::<AudioState>()?.muted.to_string(),
            "set_volume" => self.current::<AudioState>()?.volume_percent.to_string(),
            "setting_set" => shown(&self.item(call.arg("key"))?.1.value),
            _ => return None,
        })
    }

    /// The state a change of `call` that was done left: the settings answer at once, the
    /// switches and the volume are what the call asked for (their services tell it a moment
    /// later).
    fn left_by(&self, call: &Call) -> Option<String> {
        match call.tool.as_str() {
            "setting_set" => self.state_of(call),
            "set_volume" => call
                .arg("percent")
                .parse::<u8>()
                .ok()
                .map(|p| p.to_string()),
            _ => flag(call.arg("on")).map(|on| on.to_string()),
        }
    }

    /// Before `call` of `tool` runs: the state it changes, for its way back.
    pub(crate) fn before_change(&self, tool: &Tool, call: &Call) -> Option<String> {
        (self.undo.is_some() && tool.risk == Risk::Changes)
            .then(|| self.state_of(call))
            .flatten()
    }

    /// After `call` of `tool` ran with `outcome`: a change that was done is kept with its way
    /// back (or as irreversible), and the audit log says which.
    pub(crate) fn after_change(
        &self,
        tool: &'static Tool,
        call: &Call,
        before: Option<String>,
        outcome: &Outcome,
    ) {
        let Some(journal) = &self.undo else {
            return;
        };
        if tool.risk != Risk::Changes || outcome.0 != StepOutcome::Done {
            return;
        }
        let left = before.as_ref().and_then(|_| self.left_by(call));
        let back = back_of(call, before, left);
        let record = Record::new(Level::Info, KEY_REVERSIBLE)
            .count("request", self.id)
            .word("tool", tool.name)
            .flag("reversible", back.is_some());
        self.audit.write(record);
        journal.note(
            self.id,
            Change {
                tool: tool.name,
                back,
            },
        );
    }

    /// Takes `changes` back, in their order (newest first): each way back is a step of the
    /// helper (audit log first, confirmed where its tool asks, closed where `limits` close it),
    /// used only while the state is still what the change left.
    pub(crate) fn take_back(&self, changes: &[Change], limits: &Limits) -> Vec<UndoStep> {
        let one = |change: &Change| {
            let outcome = match &change.back {
                None => UndoOutcome::Irreversible,
                Some(back) => self.back_one(&back.call, back.left.as_deref(), limits),
            };
            UndoStep {
                tool: change.tool.to_owned(),
                outcome,
            }
        };
        changes.iter().map(one).collect()
    }

    fn back_one(&self, call: &Call, left: Option<&str>, limits: &Limits) -> UndoOutcome {
        let Some(tool) = tools::find(&call.tool) else {
            return UndoOutcome::Irreversible;
        };
        if let Some(why) = limits.closes(tool) {
            self.audit_step(call, StepOutcome::NotAllowed, why);
            return UndoOutcome::NotAllowed;
        }
        if left.is_some_and(|left| self.state_of(call).as_deref() != Some(left)) {
            return UndoOutcome::ChangedSince;
        }
        let (outcome, told) = tools::use_tool(tool, call, self);
        self.audit_step(call, outcome, &told);
        match outcome {
            StepOutcome::Done => UndoOutcome::Undone,
            StepOutcome::Failed => UndoOutcome::Failed,
            StepOutcome::NotConfirmed => UndoOutcome::NotConfirmed,
            StepOutcome::NotAllowed => UndoOutcome::NotAllowed,
        }
    }

    fn audit_step(&self, call: &Call, outcome: StepOutcome, told: &str) {
        use crate::tools::Toolbox;
        self.audit(&Entry::step(call, outcome, told));
    }
}
