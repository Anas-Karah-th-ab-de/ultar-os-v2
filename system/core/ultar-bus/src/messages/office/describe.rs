//! `office.describe`: what a tool of the office program is for and which arguments it takes,
//! as the program itself says it. With it a caller knows the form of a call before it makes
//! one: the helper's model sees the arguments, and a call that cannot work is refused before
//! the person is asked about it.

use super::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Most tools of one question; more are not answered.
pub const MAX_DESCRIBED: usize = 32;
/// Longest line about a tool, in bytes.
pub const MAX_ABOUT: usize = 600;
/// Largest description of a tool's arguments, in bytes; a larger one is left out.
pub const MAX_SCHEMA: usize = 8 * 1024;

/// `office.describe` – these tools as the office program describes them. Nothing is read or
/// changed for it: the program is only asked for its own list.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Describe {
    /// The names, at most [`MAX_DESCRIBED`].
    pub tools: Vec<String>,
}

/// One tool in the words of the office program.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Described {
    /// Its name.
    pub name: String,
    /// It changes the document (`office.change`); otherwise it only reads (`office.read`).
    pub changes: bool,
    /// It works on an opened document: the call names one in `place`.
    pub document: bool,
    /// What it does: one line of data, at most [`MAX_ABOUT`] bytes.
    pub about: String,
    /// Its arguments as JSON Schema (the text of an object, at most [`MAX_SCHEMA`] bytes),
    /// the way a caller sends them: without `document_id` – the service opens `place` itself –
    /// and with `path` as a `files://` address. Empty when the program's own is larger.
    pub schema: String,
}

/// Answer to [`Describe`]: the tools asked for, in that order. A name that is missing here is
/// none of the program.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Description {
    /// The tools.
    pub tools: Vec<Described>,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(Describe, Description);

impl Call for Describe {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "describe";
    type Reply = Description;
}
