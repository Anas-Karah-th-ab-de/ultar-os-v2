//! An address for an app that runs already (part of [`super::launcher`], re-exported there).

use super::launcher::SERVICE;
use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Topic `launcher.opening` – an address waits for `app`, which runs already. The address itself
/// is not said here: only that app gets it ([`TakeOpening`]).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct OpeningWaits {
    /// The app id.
    pub app: String,
}

/// `launcher.take_opening` – the address that waits for the calling app (known by its
/// identity), given once.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TakeOpening {}

/// Answer to [`TakeOpening`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct TakeOpeningReply {
    /// The address, of a scheme the app declares; `None`: none waits.
    pub uri: Option<String>,
    /// The compositor's token of the action that asked for it: the app's window may take the
    /// focus with it.
    pub activation_token: Option<u64>,
}

impl Message for OpeningWaits {
    const VERSION: u16 = 1;
}
impl Message for TakeOpening {
    const VERSION: u16 = 1;
}
impl Message for TakeOpeningReply {
    const VERSION: u16 = 1;
}

impl Topic for OpeningWaits {
    const TOPIC: &'static str = "launcher.opening";
}

impl Call for TakeOpening {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "take_opening";
    type Reply = TakeOpeningReply;
}
