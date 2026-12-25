//! How an app ended (part of the contract of [`super::launcher`]), and what an app says with it.

use serde::{Deserialize, Serialize};

/// The exit code of an app of the system that cannot do what it was started for and has told the
/// person why with a notification of its own: the launcher adds nothing then ("could not be
/// opened", "try again"). An app whose notification did not get through ends with another code.
pub const EXIT_TOLD: u8 = 79;

/// How an instance ended.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit {
    /// The app returned this exit code.
    Code(i32),
    /// A signal with this number ended it.
    Signal(i32),
    /// The cell could not be built; the code names the step
    /// (`ultar-launcher`'s cell failure codes 110–127).
    Setup(i32),
}
