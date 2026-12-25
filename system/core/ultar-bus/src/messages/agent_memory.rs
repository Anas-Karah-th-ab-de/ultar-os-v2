//! `agent.memory`, `agent.memory_forget`, `agent.memory_edit` – the person reads, changes and
//! removes what they told the helper to keep (OFFEN-PLAN 5.3a, HELFER-AYO-PLAN H5): the notes
//! ("remember …") and the tasks, with the number each one has. The helper keeps nothing on its
//! own; every entry exists because the person asked for it, and the person sees and removes
//! every one of them here.
//!
//! Only the person's own surface asks (Settings, "What the helper knows") – never a paired
//! device, voice control, an app or the helper itself. The entries are data the person wrote:
//! a surface shows them as text, never as markup.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// `agent.memory` – the notes and tasks the helper keeps for the person.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Memory {}

/// One note.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct MemoryNote {
    /// Its number (the same the helper names it by).
    pub id: u32,
    /// When it was kept (Unix seconds).
    pub at: u64,
    /// What to remember: one line.
    pub text: String,
    /// When the helper last looked it up for a request (Unix seconds, to the day; `None`: never).
    pub used: Option<u64>,
}

/// One task.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct MemoryTask {
    /// Its number.
    pub id: u32,
    /// When it was added (Unix seconds).
    pub at: u64,
    /// What is to do: one line.
    pub text: String,
    /// It is done.
    pub done: bool,
    /// When it is due (Unix seconds; `None`: no time). A due task that is not done shows as a
    /// reminder card once, when its time has come.
    pub due: Option<u64>,
}

/// Answer to [`Memory`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct MemoryList {
    /// The helper keeps nothing on this device (no folder): the page says so.
    pub kept_nowhere: bool,
    /// The notes, oldest first.
    pub notes: Vec<MemoryNote>,
    /// The tasks, oldest first.
    pub tasks: Vec<MemoryTask>,
}

impl MemoryList {
    /// The answer of a helper that keeps nothing on this device.
    pub fn nowhere() -> Self {
        Self {
            kept_nowhere: true,
            ..Self::default()
        }
    }
}

/// Which list an entry is on.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MemoryKind {
    /// The notes.
    #[default]
    Note,
    /// The tasks.
    Task,
}

/// `agent.memory_forget` – removes one entry, or every entry of one list.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MemoryForget {
    /// The list.
    pub kind: MemoryKind,
    /// The entry's number; `None`: every entry of the list.
    pub id: Option<u32>,
}

/// Answer to [`MemoryForget`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MemoryForgotten {
    /// How many entries were removed (0: there was none with that number).
    pub removed: u32,
}

/// `agent.memory_edit` – the person changes the words of one entry (one line, at most
/// [`MAX_ENTRY`] bytes; white space and control characters become single spaces).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct MemoryEdit {
    /// The list.
    pub kind: MemoryKind,
    /// The entry's number.
    pub id: u32,
    /// The new words.
    pub text: String,
}

/// Answer to [`MemoryEdit`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemoryEdited {
    /// Changed.
    Done,
    /// There is no entry with that number.
    NoEntry,
    /// The words are empty or longer than [`MAX_ENTRY`].
    BadText,
    /// It could not be written (or nothing is kept on this device).
    Failed,
}

/// Longest words of one entry, in bytes (the helper's own limit).
pub const MAX_ENTRY: usize = 400;

/// `sysdialog.memory_forget` – Settings asks the person in the system dialog (trusted frame)
/// before it forgets what the helper keeps (boards HelperMemory, CompactHelperMemory): one entry
/// (its words shown as plain text) or every note and task. No answer in time counts as no. The
/// helper never asks this: only Settings may (bus policy).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AskForget {
    /// The words of the one entry (data, at most [`MAX_ENTRY`] bytes shown); `None`: every note
    /// and task.
    pub entry: Option<String>,
}

/// Answer to [`AskForget`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ForgetReply {
    /// The person said yes.
    pub forget: bool,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    Memory,
    MemoryForget,
    MemoryForgotten,
    MemoryEdit,
    MemoryEdited,
    AskForget,
    ForgetReply
);

/// Version 2 (25.12.2026): when a note was last used.
impl Message for MemoryList {
    const VERSION: u16 = 2;
}

impl Call for Memory {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "memory";
    type Reply = MemoryList;
}

impl Call for MemoryForget {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "memory_forget";
    type Reply = MemoryForgotten;
}

impl Call for AskForget {
    const SERVICE: &'static str = super::sysdialog::SERVICE;
    const METHOD: &'static str = "memory_forget";
    type Reply = ForgetReply;
}

impl Call for MemoryEdit {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "memory_edit";
    type Reply = MemoryEdited;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_question_and_its_answer_round_trip() {
        for entry in [None, Some("call the bank".to_owned())] {
            let ask = AskForget { entry };
            assert_eq!(decode::<AskForget>(&encode(&ask).unwrap()).unwrap(), ask);
        }
        let yes = ForgetReply { forget: true };
        assert_eq!(decode::<ForgetReply>(&encode(&yes).unwrap()).unwrap(), yes);
        assert_eq!(<AskForget as Call>::SERVICE, "sysdialog");
    }
}
