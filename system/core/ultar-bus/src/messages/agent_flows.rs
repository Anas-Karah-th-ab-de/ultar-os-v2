//! `agent.flows`, `agent.flow_put`, `agent.flow_switch`, `agent.flow_delete` – the person's page of
//! the helper's routines ("flows", OFFEN-PLAN 5.10; Settings › Assistant › Routines, board
//! *HelperFlows*): list them, switch one on or off, keep a new or changed one, delete one.
//!
//! A routine that starts by itself (any trigger but [`FlowTrigger::Manual`]) is kept only after
//! the person agreed in the system dialog, which names the routine, its trigger and every step;
//! the helper asks there itself when it is kept. Only the person's own surface asks (Settings) –
//! never a paired device, voice control, an app or the helper. Names and steps are data the
//! person wrote: a surface shows them as text, never as markup. A folder is never a path here:
//! it is the id the folder watch gave ([`super::folder_watch`]) and the name the person saw.

use super::sysdialog::ActionSubject;
use crate::message::{Call, Message, Text};
use serde::{Deserialize, Serialize};

/// Longest name of a routine, in bytes.
pub const MAX_NAME: usize = 80;
/// Longest words of the steps, in bytes.
pub const MAX_WORDS: usize = 2000;

/// When a routine runs.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub enum FlowTrigger {
    /// Only when the person asks.
    #[default]
    Manual,
    /// Every this many minutes (5 to one week).
    Every {
        /// Minutes between two runs.
        minutes: u32,
    },
    /// Every day at this minute of the day (0 to 1439), in the person's time zone.
    Daily {
        /// Minute of the day.
        minute: u32,
    },
    /// A new message arrived (text message or chat).
    Message,
    /// A drive was put in or a paired device came in reach.
    Device,
    /// A new file arrived in a folder the person chose.
    Folder {
        /// The folder watch's id of the folder.
        id: String,
        /// Its shown name (data), e.g. "Documents › Invoices".
        name: String,
    },
}

/// Where a routine that started by itself came to a stand the last time.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FlowStuck {
    /// When (Unix seconds).
    pub at: u64,
    /// At which of its steps (from 1).
    pub step: u32,
    /// Why, as the person reads it.
    pub why: Text,
}

/// One routine as the page shows it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FlowInfo {
    /// Its id (from its name).
    pub id: String,
    /// Its name (data).
    pub name: String,
    /// When it runs.
    pub trigger: FlowTrigger,
    /// Switched on: it may start by itself (when agreed to).
    pub on: bool,
    /// The person agreed to its trigger in the system dialog.
    pub agreed: bool,
    /// Its steps, each as the action the system dialog names (its words are made from it).
    pub steps: Vec<ActionSubject>,
    /// When it last ran (Unix seconds; 0: never).
    pub last: u64,
    /// It started by itself and did not get through (`None`: it did, or it never started so).
    pub stuck: Option<FlowStuck>,
}

/// `agent.flows` – the routines.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Flows {}

/// Answer to [`Flows`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FlowList {
    /// The helper keeps nothing on this device (no folder): the page says so.
    pub kept_nowhere: bool,
    /// The routines, by name.
    pub flows: Vec<FlowInfo>,
}

/// `agent.flow_put` – keeps a routine (a new one, or the one of the same name anew). The steps
/// are the person's words: one step per line (or separated by `;`), each a request the helper
/// understands without a model ("mute", "volume 20") or a step as `tool arg=value`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FlowPut {
    /// Its name.
    pub name: String,
    /// When it runs.
    pub trigger: FlowTrigger,
    /// What it does, in the person's words.
    pub words: String,
}

/// How [`FlowPut`] went.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum FlowPutOutcome {
    /// Kept (and agreed to, when it starts by itself).
    Kept,
    /// The person did not agree in the system dialog: nothing was kept.
    NotConfirmed,
    /// Not kept: the reason (in English, for the log; the page shows [`FlowPutReply::text`]).
    Refused(String),
}

/// Answer to [`FlowPut`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FlowPutReply {
    /// How it went.
    pub outcome: FlowPutOutcome,
    /// The step that was not understood (the person's words), if that was the reason.
    pub not_understood: Option<String>,
}

/// `agent.flow_switch` – switches a routine on or off (off: it never starts by itself).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FlowSwitch {
    /// The routine's id.
    pub id: String,
    /// On or off.
    pub on: bool,
}

/// `agent.flow_delete` – removes a routine.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FlowDelete {
    /// The routine's id.
    pub id: String,
}

/// Answer to [`FlowSwitch`] and [`FlowDelete`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FlowDone {
    /// Done (false: there is no routine with that id, or it could not be written).
    pub ok: bool,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    Flows,
    FlowPut,
    FlowPutReply,
    FlowSwitch,
    FlowDelete,
    FlowDone
);

/// Version 2 (25.12.2026): the steps as actions, and where a routine came to a stand.
impl Message for FlowList {
    const VERSION: u16 = 2;
}

impl Call for Flows {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "flows";
    type Reply = FlowList;
}

impl Call for FlowPut {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "flow_put";
    type Reply = FlowPutReply;
}

impl Call for FlowSwitch {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "flow_switch";
    type Reply = FlowDone;
}

impl Call for FlowDelete {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "flow_delete";
    type Reply = FlowDone;
}
