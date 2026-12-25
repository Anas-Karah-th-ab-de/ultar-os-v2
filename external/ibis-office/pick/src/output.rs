//! The answer on standard output and the exit code: the other half of the contract.
//!
//! - `open`, chosen: exit 0, one line per entry with its absolute path (UTF-8, `\n`).
//! - `save`, confirmed: exit 0, line 1 the absolute path of the file, line 2 the index of
//!   the chosen format (from 0) or `-` when no format was offered.
//! - cancelled or closed: exit 1, nothing printed.
//! - an error (no compositor, a path that does not pass the last check): exit 2, a message
//!   on standard error, nothing on standard output.
//!
//! Every path is built from the root's own path and the checked names, and is checked once
//! more against the file system right before it is printed ([`Roots::existing`],
//! [`Roots::target`]).

use crate::place::{FsError, Roots};
use crate::state::Outcome;
use std::path::Path;

/// Exit code: something was chosen.
pub const EXIT_CHOSEN: u8 = 0;
/// Exit code: cancelled or closed.
pub const EXIT_CANCELLED: u8 = 1;
/// Exit code: an error.
pub const EXIT_ERROR: u8 = 2;

/// What the program ends with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The exit code.
    pub code: u8,
    /// The whole standard output.
    pub stdout: String,
}

/// One line of the answer: a path without anything that could forge another line.
pub(crate) fn line(path: &Path) -> Result<&str, FsError> {
    path.to_str()
        .filter(|p| path.is_absolute() && !p.chars().any(char::is_control))
        .ok_or(FsError::Outside)
}

/// The answer for `outcome`, with the last check of every path below `roots`.
pub fn answer(roots: &Roots, outcome: &Outcome) -> Result<Answer, FsError> {
    let mut stdout = String::new();
    match outcome {
        Outcome::Cancelled => {}
        Outcome::Opened { kind, locs } => {
            for loc in locs {
                stdout.push_str(line(&roots.existing(loc, *kind)?)?);
                stdout.push('\n');
            }
        }
        Outcome::Saved {
            folder,
            name,
            format,
        } => {
            stdout.push_str(line(&roots.target(folder, name)?)?);
            stdout.push('\n');
            match format {
                Some(index) => stdout.push_str(&index.to_string()),
                None => stdout.push('-'),
            }
            stdout.push('\n');
        }
    }
    let code = if stdout.is_empty() {
        EXIT_CANCELLED
    } else {
        EXIT_CHOSEN
    };
    Ok(Answer { code, stdout })
}
