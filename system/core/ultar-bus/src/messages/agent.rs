//! Contract of the local helper (`ultar-agentd`): the person asks in words, the helper
//! answers and does what was asked through the system bus – with its own narrow rights,
//! and only after the person confirmed anything dangerous in the system dialog.
//!
//! Where the helper thinks depends on the device: with its own model, with the model of a
//! paired device that lends it, or – when neither exists – with the smallest help: fixed
//! commands it understands without a model.

use crate::message::{Call, Message, Text, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "agent";

/// Longest request in bytes.
pub const MAX_REQUEST: usize = 4096;

/// Where the helper thinks.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub enum Brain {
    /// No model anywhere: fixed commands only.
    #[default]
    Minimal,
    /// The model of this device.
    Local,
    /// The model of a paired device (its id).
    Mesh(String),
    /// A provider's model in the internet, with the person's own key: the last way,
    /// only while neither this device nor a paired one has a model.
    Cloud,
}

/// `agent.state` – what the helper can do right now (retained). Version 2: with `loading`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AgentState {
    /// Where it thinks.
    pub brain: Brain,
    /// Name of the lending device while [`Brain::Mesh`] (data).
    pub lender: String,
    /// The model of this device is being loaded: the next answer comes when that is done
    /// (only with [`Brain::Local`]).
    pub loading: bool,
}

/// How a request is meant (the tabs of the quick question).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AskMode {
    /// As the helper is set up: it answers, and acts where the person allowed acting.
    #[default]
    Auto,
    /// Answer only: the helper looks and explains, it changes nothing.
    General,
    /// About what is on the screen (answered from what the helper may see).
    Screen,
    /// Do something on this device.
    Act,
    /// About the marked passage that comes along ([`Ask::attach`]).
    Clip,
}

/// Longest passage that comes along with a request, in bytes.
pub const MAX_ATTACH: usize = 8192;

/// `agent.ask` – one request of the person.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Ask {
    /// What the person wrote or said.
    pub text: String,
    /// How it is meant.
    pub mode: AskMode,
    /// A passage that comes along (the marked text for [`AskMode::Clip`]; empty: none).
    pub attach: String,
}

impl Ask {
    /// A plain request.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            mode: AskMode::Auto,
            attach: String::new(),
        }
    }
}

/// `agent.cancel` – stop what the helper is doing now (Esc, "Stop"): every request being
/// answered ends at once with what was done so far; no further tool is used for it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cancel {}

/// Answer to [`Cancel`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cancelled {
    /// Requests that were stopped.
    pub stopped: u32,
}

/// Where a card of the helper stands.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CardState {
    /// The helper works on it.
    #[default]
    Working,
    /// It waits for the person (a confirmation in the system dialog).
    NeedsYou,
    /// Answered.
    Done,
    /// The person stopped it.
    Stopped,
}

/// `agent.card` – one request as a card in the corner of the screen (not retained): it
/// appears when the helper starts on the request and changes until the answer is there.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Card {
    /// Number of the request (the same card changes under one number).
    pub id: u64,
    /// Where it stands.
    pub state: CardState,
    /// What was asked (data; empty while incognito).
    pub request: String,
    /// What the helper says ([`CardState::Done`], [`CardState::Stopped`]; without a key there is
    /// nothing to say and nothing is shown), or the tool that waits as its one verbatim argument
    /// ([`CardState::NeedsYou`]).
    pub text: Text,
}

/// `agent.ask_voice` – a request the person spoke; the voice control service calls this, so
/// the helper knows it came in by voice and answers aloud. Same reply as [`Ask`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AskVoice {
    /// What the person said.
    pub text: String,
    /// The screen was locked when it was said: the helper then only looks and explains, it
    /// changes nothing and ends nothing (the harmless requests only).
    pub locked: bool,
}

/// How a step went.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepOutcome {
    /// Done.
    Done,
    /// The system refused or failed.
    Failed,
    /// The person did not confirm it.
    NotConfirmed,
    /// The helper may not do this.
    NotAllowed,
}

/// Why a step failed, where the person can be told more than that it did.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Why {
    /// There is no more to say than how it went ([`Step::outcome`]).
    #[default]
    Unsaid,
    /// The file it was to work on is not there.
    NoFile,
}

/// One thing the helper did for a request.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Step {
    /// The tool (stable name, e.g. `open_app`).
    pub tool: String,
    /// How it went.
    pub outcome: StepOutcome,
    /// The part of the system it touched.
    pub area: Area,
    /// What it was used on, in short (data: an app id, `key = value`; may be empty).
    pub detail: String,
    /// Why it failed; steps kept before, and those of an older paired device, do not say.
    #[serde(default)]
    pub why: Why,
}

impl Step {
    /// A step of `tool` without detail.
    pub fn new(tool: &str, outcome: StepOutcome, area: Area) -> Self {
        Self {
            tool: tool.to_owned(),
            outcome,
            area,
            detail: String::new(),
            why: Why::default(),
        }
    }
}

/// Answer to [`Ask`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Answer {
    /// What the helper says: a text of its catalogue, or the model's words as its one
    /// verbatim argument.
    pub text: Text,
    /// Where it thought.
    pub brain: Brain,
    /// What it did, in order.
    pub steps: Vec<Step>,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(AskVoice, Cancel, Cancelled, Card);

// Version 2: a request says how it is meant and may bring a passage along.
impl Message for Ask {
    const VERSION: u16 = 2;
}

// Version 2: a step names its area and what it was used on; version 3: why it failed.
impl Message for Step {
    const VERSION: u16 = 3;
}
impl Message for Answer {
    const VERSION: u16 = 3;
}

pub use super::agent_memory::*;
pub use super::agent_reach::*;
pub use super::agent_undo::*;

impl Message for AgentState {
    const VERSION: u16 = 2;
}

impl Topic for AgentState {
    const TOPIC: &'static str = "agent.state";
    const RETAINED: bool = true;
}

impl Call for Ask {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "ask";
    type Reply = Answer;
}

impl Call for Cancel {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "cancel";
    type Reply = Cancelled;
}

impl Topic for Card {
    const TOPIC: &'static str = "agent.card";
}

impl Call for AskVoice {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "ask_voice";
    type Reply = Answer;
}

/// The helper's texts (keys `agent.*`, in [`Answer::text`]) as a catalog part, for the surface
/// that shows its answers and for the helper itself: Arabic and English built in, every other
/// language from the part `ultar-bus-agent` of its language pack.
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-agent", "locales/agent");

/// The built-in sources of [`PART`] by language tag, Arabic first.
pub const LOCALES: [(&str, &str); 2] = [("ar", PART.ar), ("en", PART.en)];

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(source: &str) -> Vec<&str> {
        let mut keys: Vec<&str> = source
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains(" = "))
            .filter_map(|l| l.split(" = ").next())
            .collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn the_part_has_the_same_keys_in_every_language() {
        assert_eq!(PART.name, "ultar-bus-agent");
        let reference = keys(PART.ar);
        assert!(reference.len() > 10);
        // English is built in; German comes as the part `ultar-bus-agent` of its pack
        let german = include_str!("../../locales/agent/de.ftl");
        for source in [PART.en, german] {
            assert_eq!(keys(source), reference);
        }
        assert_eq!(LOCALES.map(|(tag, _)| tag), ["ar", "en"]);
    }
}
