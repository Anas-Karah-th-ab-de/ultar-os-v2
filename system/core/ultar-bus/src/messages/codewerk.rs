//! Contract of the Code-Werkstatt's helper service (`ultar-codewerk-agent`, in the cell of the
//! app `km-code-craft.codewerk`): the tools the helper uses to program an app in Rust (stage W3
//! of docs/archiv/WERKSTATT-PLAN.md) and to study a Windows program and rebuild it (stage W5).
//!
//! One call, [`Act`], carries the tool's name and its arguments; the service knows a fixed list
//! of tools ([`TOOLS`]) and refuses every other name. The answer is short text for the model,
//! in a fixed form; what the service read from a file (source, an analysed program) is data.
//!
//! Places are named as `files://documents/<path>` like the App-Builder's: a code project is a
//! folder below `files://documents/Apps/`, a rebuild order a folder below
//! `files://documents/Werkstatt/`. The project is packed, signed and installed by the
//! App-Builder (`appbuilder.build_package` / `install_package`), which the person confirms.
//!
//! Who may call is the bus policy's matter (the helper only).

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "codewerk";
/// The app whose cell offers the service (the launcher's id).
pub const APP: &str = "km-code-craft.codewerk";
/// How long a caller waits for an answer: a first build compiles the app kit of the toolchain.
pub const CALL_TIMEOUT_MS: u64 = 20 * 60 * 1000;
/// Most arguments of one call.
pub const MAX_ARGS: usize = 8;
/// Longest argument (a source file written whole).
pub const MAX_ARG: usize = 64 * 1024;
/// Longest answer text.
pub const MAX_TEXT: usize = 12 * 1024;

/// Every tool of the service. `code_*` program an app (W3), `win_inspect`, `win_analyze` and `rebuild_*`
/// study a Windows program and keep the rebuild order (W5).
pub const TOOLS: [&str; 13] = [
    "code_start",
    "code_files",
    "code_read",
    "code_write",
    "code_edit",
    "code_search",
    "code_test",
    "code_build",
    "win_inspect",
    "win_analyze",
    "rebuild_start",
    "rebuild_note",
    "rebuild_compare",
];

/// `Service(code)`: no such tool, or its arguments are too many or too long.
pub const ERROR_TOOL: u32 = 1;

/// Whether `tool` is one of [`TOOLS`].
pub fn tool_known(tool: &str) -> bool {
    TOOLS.contains(&tool)
}

/// Whether `args` fit: at most [`MAX_ARGS`], names of letters and `_`, values at most
/// [`MAX_ARG`] bytes without NUL.
pub fn args_ok(args: &[(String, String)]) -> bool {
    args.len() <= MAX_ARGS
        && args.iter().all(|(k, v)| {
            !k.is_empty()
                && k.len() <= 32
                && k.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                && v.len() <= MAX_ARG
                && !v.contains('\0')
        })
}

/// `codewerk.act` – one tool with its arguments.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Act {
    /// One of [`TOOLS`].
    pub tool: String,
    /// Its arguments by name.
    pub args: Vec<(String, String)>,
}

/// Reply to [`Act`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Done {
    /// The tool did what it was asked (a build passed, a write was kept).
    pub ok: bool,
    /// What it tells the model, at most [`MAX_TEXT`] bytes.
    pub text: String,
}

impl Message for Act {
    const VERSION: u16 = 1;
}
impl Message for Done {
    const VERSION: u16 = 1;
}

impl Call for Act {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "act";
    type Reply = Done;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_tools_and_short_arguments_pass() {
        assert!(tool_known("code_build") && !tool_known("rm"));
        let ok = vec![("project".to_owned(), "files://documents/Apps/x".to_owned())];
        assert!(args_ok(&ok));
        assert!(!args_ok(&[("Project".to_owned(), String::new())]));
        assert!(!args_ok(&[("text".to_owned(), "a\0b".to_owned())]));
        assert!(!args_ok(&[("text".to_owned(), "x".repeat(MAX_ARG + 1))]));
    }
}
