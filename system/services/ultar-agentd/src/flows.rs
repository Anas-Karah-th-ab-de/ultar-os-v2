//! Flows: small automations the person asked for in words ("every morning mute the sound").
//!
//! A flow is a description, not a program: when it runs ([`Trigger`]) and which of the
//! helper's own tools it uses, in order ([`Step`]). Nothing is compiled and nothing new can
//! be reached: a flow has exactly the power the helper has, and a tool the person confirms
//! is confirmed at every run. What a flow does was stored earlier – by whatever request saved
//! it – so its steps count as data from outside (SECURITY-AUDIT S-13): every change but the
//! harmless ones ([`crate::untrusted::FREE_AFTER_DATA`]) is confirmed by the person in the system
//! dialog when it runs; a run nobody confirms ends at that step (the dialog's own time limit
//! bounds the wait). Each flow is one file (`<id>.uflow`, JSON) in the helper's
//! folder, so it survives a restart; when it last ran is kept next to it.
//!
//! A flow starts by itself (OFFEN-PLAN 5.10, decision of the owner 21.12.2026) at a time
//! ([`Trigger::Every`], [`Trigger::Daily`]), when a message arrives ([`Trigger::Message`]), a
//! device is connected ([`Trigger::Device`]) or a new file arrives in a folder the person chose
//! ([`Trigger::Folder`], told by the folder watch by the folder's id alone) – and only with the
//! person's agreement to exactly that trigger, given in the system dialog when the flow is kept
//! ([`Consent`]), and only while the person has it switched on ([`Flow::enabled`]). A flow without
//! it runs only when the person asks. What started it never enters it: a message's words, a
//! device's name or a file's name or content are not handed to the flow, whose steps stay what
//! was kept.
//!
//! No flow is kept that cannot work: each step is looked at as a call of its own would be before
//! the person is asked ([`crate::toolbox_check`]). One that started by itself and comes to a stand
//! all the same is told once and shown on its page until it goes well ([`Stuck`]).

use crate::tools::{self, Call, Limits, Outcome, Risk, Tool, Toolbox};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ultar_bus::messages::agent::{Area, Step as Taken, StepOutcome};
use ultar_bus::messages::agent_flows::FlowTrigger;
use ultar_bus::messages::sysdialog::ActionSubject;

/// Most steps of one flow.
pub const MAX_STEPS: usize = 20;
/// Most flows kept.
pub const MAX_FLOWS: usize = 50;
/// The shortest time between two runs of a repeating flow, in minutes.
pub const MIN_EVERY: u32 = 5;
const DAY: i64 = 24 * 60 * 60;
/// The tools that manage flows; a flow cannot use them (no flow starts or changes a flow).
pub const OWN_TOOLS: [&str; 4] = ["flows", "flow_save", "flow_run", "flow_delete"];
/// The tools that only look and yet make a step: the system tells the person what they find
/// ([`crate::plain::said`]). What the others find is for a model, and in a flow there is none.
pub const TELLING: [&str; 7] = [
    "battery",
    "storage",
    "sound_status",
    "devices",
    "updates",
    "recall",
    "tasks",
];

/// When a flow runs.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum Trigger {
    /// Only when the person asks for it.
    Manual,
    /// Every this many minutes.
    Every(u32),
    /// Every day at this minute of the day (0 to 1439), in the person's time zone.
    Daily(u32),
    /// A new message arrived (a text message or a chat message, as notified).
    Message,
    /// A device was connected: a USB drive or memory card put in, or a paired device of the
    /// mesh came in reach.
    Device,
    /// A new file arrived in a folder the person chose (Settings, system picker): the folder
    /// watch's id of it, and its shown name (data). Never a path.
    Folder {
        /// The folder watch's id.
        id: String,
        /// The name the person saw, e.g. "Documents › Invoices".
        name: String,
    },
}

impl Trigger {
    /// The kind as one word (for the audit log; no folder, no name).
    pub const fn kind(&self) -> &'static str {
        match self {
            Trigger::Manual => "manual",
            Trigger::Every(_) => "every",
            Trigger::Daily(_) => "daily",
            Trigger::Message => "message",
            Trigger::Device => "device",
            Trigger::Folder { .. } => "file",
        }
    }

    /// Started by an event, not by the clock or the person.
    pub const fn by_event(&self) -> bool {
        matches!(
            self,
            Trigger::Message | Trigger::Device | Trigger::Folder { .. }
        )
    }
}

/// Something that happened on the device that may start a flow. It carries only what is
/// needed to match a trigger – never words of a message or the content of a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// A message arrived.
    Message,
    /// A device was connected.
    Device,
    /// Something new is in the watched folder with this id.
    Folder(String),
}

/// The trigger as the bus and the system dialog say it.
pub fn on_bus(trigger: &Trigger) -> FlowTrigger {
    match trigger {
        Trigger::Manual => FlowTrigger::Manual,
        Trigger::Every(minutes) => FlowTrigger::Every { minutes: *minutes },
        Trigger::Daily(minute) => FlowTrigger::Daily { minute: *minute },
        Trigger::Message => FlowTrigger::Message,
        Trigger::Device => FlowTrigger::Device,
        Trigger::Folder { id, name } => FlowTrigger::Folder {
            id: id.clone(),
            name: name.clone(),
        },
    }
}

/// Whether `event` starts a flow with `trigger`.
pub fn fires(trigger: &Trigger, event: &Event) -> bool {
    match (trigger, event) {
        (Trigger::Message, Event::Message) | (Trigger::Device, Event::Device) => true,
        (Trigger::Folder { id, .. }, Event::Folder(told)) => id == told,
        _ => false,
    }
}

/// The person's agreement that a flow starts by itself with `trigger` (given in the system
/// dialog when the flow was kept). It holds for exactly this trigger and these steps: keeping
/// the flow again asks again.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Consent {
    /// The trigger agreed to.
    pub trigger: Trigger,
    /// When (Unix seconds).
    pub at: u64,
}

/// One step: a tool of the helper with its arguments.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Step {
    /// The tool.
    pub tool: String,
    /// Its arguments by name.
    #[serde(default)]
    pub args: BTreeMap<String, String>,
}

impl Step {
    /// The step as it is written: `tool arg=value …`.
    pub fn line(&self) -> String {
        let args: Vec<String> = self.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("{} {}", self.tool, args.join(" "))
            .trim()
            .to_owned()
    }
}

/// One flow.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Flow {
    /// Its name, as the person calls it.
    pub name: String,
    /// When it runs.
    pub trigger: Trigger,
    /// What it does, in order.
    pub steps: Vec<Step>,
    /// The person's agreement to its trigger (`None`: it runs only when asked; flows kept
    /// before 21.12.2026 have none and wait for being kept again).
    #[serde(default)]
    pub consent: Option<Consent>,
    /// Switched on by the person (Settings); off it never starts by itself.
    #[serde(default = "on")]
    pub enabled: bool,
    /// The steps as the person agreed to them in the dialog (empty: kept before 25.12.2026).
    #[serde(default)]
    pub shown: Vec<ActionSubject>,
}

fn on() -> bool {
    true
}

impl Flow {
    /// Whether the flow may start by itself: it has a trigger other than [`Trigger::Manual`]
    /// and the person agreed to exactly that trigger.
    pub fn starts_itself(&self) -> bool {
        self.enabled
            && self.trigger != Trigger::Manual
            && self
                .consent
                .as_ref()
                .is_some_and(|c| c.trigger == self.trigger)
    }

    /// Its steps as the dialog named them; of a flow from before, the tools with their arguments.
    pub fn as_shown(&self) -> Vec<ActionSubject> {
        if self.shown.len() == self.steps.len() {
            return self.shown.clone();
        }
        let plain = |step: &Step| {
            let args: Vec<(&str, &str)> = (step.args.iter())
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            ActionSubject::new(&step.tool, &args)
        };
        self.steps.iter().map(plain).collect()
    }
}

/// Whether a new flow may use `tool`: it changes something, or the person is told what it finds.
/// The small steps of the workshop belong to a talk.
pub fn fits(tool: &Tool) -> bool {
    let part_of_a_talk = crate::untrusted::CONFINED_AFTER_DATA.contains(&tool.name)
        || (tool.risk == Risk::Reads && !TELLING.contains(&tool.name));
    !part_of_a_talk && !OWN_TOOLS.contains(&tool.name)
}

/// The file name part of `name`: lower-case letters and digits, the rest becomes `-`.
pub fn id_of(name: &str) -> String {
    let mapped = name.trim().to_lowercase();
    let id: String = mapped
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    id.trim_matches('-').chars().take(40).collect()
}

/// Reads "manual", "every 15m", "every 2h", "daily 07:30", "on message" or "on device". A folder
/// is never typed: the person chooses it in Settings.
pub fn parse_trigger(text: &str) -> Option<Trigger> {
    let text = text.trim().to_lowercase();
    match text.as_str() {
        "" | "manual" => return Some(Trigger::Manual),
        "on message" => return Some(Trigger::Message),
        "on device" => return Some(Trigger::Device),
        _ => {}
    }
    if let Some(rest) = text.strip_prefix("every ") {
        let rest = rest.trim();
        let (number, unit) = rest.split_at(rest.len().checked_sub(1)?);
        let n: u32 = number.trim().parse().ok()?;
        let minutes = match unit {
            "m" => n,
            "h" => n.checked_mul(60)?,
            _ => return None,
        };
        return (MIN_EVERY..=7 * 24 * 60)
            .contains(&minutes)
            .then_some(Trigger::Every(minutes));
    }
    let (h, m) = text.strip_prefix("daily ")?.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(Trigger::Daily(h * 60 + m))
}

/// The trigger in the words [`parse_trigger`] reads.
pub fn trigger_words(trigger: &Trigger) -> String {
    match trigger {
        Trigger::Manual => "manual".to_owned(),
        Trigger::Every(m) if m % 60 == 0 => format!("every {}h", m / 60),
        Trigger::Every(m) => format!("every {m}m"),
        Trigger::Daily(m) => format!("daily {:02}:{:02}", m / 60, m % 60),
        Trigger::Message => "on message".to_owned(),
        Trigger::Device => "on device".to_owned(),
        Trigger::Folder { name, .. } => format!("on new file in {name}"),
    }
}

/// How steps are written, for a model that wrote them another way: with an example it gets them
/// right (one made `["tool","open_app","app","files"]` of them – test device, 25.12.2026).
pub const STEPS_FORM: &str = "steps are your own tools with their arguments, separated by ;, \
     like: set_volume percent=20; setting_set key=appearance.theme value=dark";

/// Reads steps written as `tool arg=value arg=value; tool; …` (a value may hold spaces up
/// to the next `name=`).
pub fn parse_steps(text: &str) -> Option<Vec<Step>> {
    // a model may hand the steps over as a JSON list of such texts: read as one text
    let listed: Option<Vec<String>> = serde_json::from_str(text.trim()).ok();
    let text = listed.map_or_else(|| text.to_owned(), |l| l.join("; "));
    let mut steps = Vec::new();
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let mut words = part.split_whitespace();
        let tool = words.next()?.to_owned();
        let mut args: BTreeMap<String, String> = BTreeMap::new();
        let mut last: Option<String> = None;
        for word in words {
            match (word.split_once('='), &last) {
                (Some((k, v)), _) if !k.is_empty() => {
                    args.insert(k.to_owned(), v.to_owned());
                    last = Some(k.to_owned());
                }
                (_, Some(k)) => {
                    let value = args.entry(k.clone()).or_default();
                    value.push(' ');
                    value.push_str(word);
                }
                _ => return None,
            }
        }
        steps.push(Step { tool, args });
    }
    Some(steps)
}

/// The steps of the person's words: one step per line (or separated by `;` or `؛`), each either a
/// step as `tool arg=value` or a request the helper understands without a model ("mute",
/// "volume 20", "wifi off"). `Err`: the first part that is neither (the person's words).
pub fn steps_from_words(words: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for part in words
        .split(['\n', ';', '؛'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let first = part.split_whitespace().next().unwrap_or("");
        let as_step = crate::tools::find(first)
            .and_then(|_| parse_steps(part))
            .filter(|s| s.len() == 1);
        let step = match as_step {
            Some(mut one) => one.remove(0),
            None => match crate::minimal::understand(part) {
                Some(call) => Step {
                    tool: call.tool,
                    args: call.args,
                },
                None => return Err(part.to_owned()),
            },
        };
        steps.push(step);
    }
    Ok(steps)
}

/// Why `flow` cannot be kept, in words for the model (`None`: it is sound).
pub fn fault(flow: &Flow) -> Option<String> {
    if id_of(&flow.name).is_empty() {
        return Some("the flow needs a name".to_owned());
    }
    if flow.steps.is_empty() || flow.steps.len() > MAX_STEPS {
        return Some(format!("a flow has 1 to {MAX_STEPS} steps"));
    }
    for step in &flow.steps {
        let Some(tool) = tools::find(&step.tool) else {
            let near = tools::unknown(&step.tool);
            return Some(format!("{}: {near}; {STEPS_FORM}", step.tool));
        };
        if OWN_TOOLS.contains(&tool.name) {
            return Some(format!("a flow cannot use {}", tool.name));
        }
        if let Some(arg) = step.args.keys().find(|a| !tool.args.contains(&a.as_str())) {
            return Some(format!("{} has no argument {arg}", tool.name));
        }
        if let Some(arg) = tool.args.iter().find(|a| !step.args.contains_key(**a)) {
            return Some(format!("{} needs the argument {arg}", tool.name));
        }
    }
    None
}

/// Whether a flow with `trigger` that last ran at `last` (Unix seconds, 0: never; a new
/// flow counts as run when it was saved) is due at `now`, `offset_s` seconds east of UTC.
pub fn due(trigger: &Trigger, last: u64, now: u64, offset_s: i32) -> bool {
    match *trigger {
        Trigger::Manual | Trigger::Message | Trigger::Device | Trigger::Folder { .. } => false,
        Trigger::Every(minutes) => now >= last.saturating_add(u64::from(minutes) * 60),
        Trigger::Daily(minute) => {
            let local = i64::try_from(now).unwrap_or(0) + i64::from(offset_s);
            let today = local.div_euclid(DAY) * DAY + i64::from(minute) * 60;
            // the latest moment the flow should have run, back in UTC
            let moment = if local >= today { today } else { today - DAY } - i64::from(offset_s);
            i64::try_from(last).unwrap_or(0) < moment
        }
    }
}

/// How one run went.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Report {
    /// Steps done.
    pub done: usize,
    /// Every step was done.
    pub ok: bool,
    /// What the last step used said (the reason, when a step failed).
    pub told: String,
    /// Each step that was used, as the list of what the helper did shows it.
    pub steps: Vec<Taken>,
}

impl Report {
    /// How the last step went (a flow that was stopped before one: not confirmed).
    pub fn outcome(&self) -> StepOutcome {
        let last = self.steps.last().map(|step| step.outcome);
        last.unwrap_or(StepOutcome::NotConfirmed)
    }
}

/// Runs `flow` with `toolbox`: step after step, ending at the first one that is not done.
/// A tool the person closed (`limits`) is not used: the run ends there with the reason.
pub fn run(flow: &Flow, toolbox: &dyn Toolbox, limits: &Limits) -> Report {
    let mut report = Report {
        done: 0,
        ok: true,
        told: String::new(),
        steps: Vec::new(),
    };
    for step in &flow.steps {
        if toolbox.stopped() {
            report.ok = false;
            report.told = "stopped".to_owned();
            break;
        }
        // stored earlier: data from outside, a change waits for the person (S-13)
        let call = Call {
            tool: step.tool.clone(),
            args: step.args.clone(),
            tainted: true,
        };
        let tool = tools::find(&step.tool).filter(|t| !OWN_TOOLS.contains(&t.name));
        let (outcome, told): Outcome = match tool.map(|t| (t, limits.closes(t))) {
            Some((tool, None)) => tools::use_tool(tool, &call, toolbox),
            Some((_, Some(why))) => (StepOutcome::NotAllowed, why.to_owned()),
            None => (StepOutcome::NotAllowed, "no such tool".to_owned()),
        };
        // the audit log gets every step of a flow as of a request (P6.8)
        toolbox.audit(&crate::audit::Entry::step(&call, outcome, &told));
        let area = tool.map_or(Area::Help, |t| t.area);
        report.steps.push(Taken {
            detail: crate::plain::used_on(&call),
            ..Taken::new(&step.tool, outcome, area)
        });
        report.told = told;
        if outcome != StepOutcome::Done {
            report.ok = false;
            if report.told.is_empty() {
                report.told = format!("{} failed", step.tool);
            }
            break;
        }
        report.done += 1;
    }
    report
}

#[path = "flows_store.rs"]
mod store;
pub use store::{Store, Stuck};

#[cfg(test)]
#[path = "flows_tests.rs"]
mod tests;
