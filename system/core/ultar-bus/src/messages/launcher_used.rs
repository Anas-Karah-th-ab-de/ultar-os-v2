//! Files that apps opened or saved (part of [`super::launcher`], re-exported there; OFFEN-PLAN
//! 11.24 c): what the shell's "Recent" is made of besides its own openings.
//!
//! The launcher says it, no app does: it starts an app with a file and hands over what the
//! person chose in the picker, so it knows place and name itself. Only for an app that opens
//! files by its manifest – an attachment chosen in the browser is no opened file –, and only the
//! shell may hear it (bus policy). The shell keeps nothing while `search.history` is off.

use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// Topic `launcher.file_used` – an app got a file of the person's areas: it was started with it,
/// or the person chose it there to open, to edit or to save into.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FileUsed {
    /// The app id.
    pub app: String,
    /// The file: `files://<area>/<path>`, each part percent-encoded.
    pub uri: String,
    /// Its name (data).
    pub name: String,
    /// The new file was removed again (nothing was saved into it): to be forgotten.
    pub gone: bool,
}

impl Message for FileUsed {
    const VERSION: u16 = 1;
}

impl Topic for FileUsed {
    const TOPIC: &'static str = "launcher.file_used";
}
