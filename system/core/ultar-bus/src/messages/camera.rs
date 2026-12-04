//! Contract of the camera service for apps from other systems (`ultar-camerad`,
//! `docs/integration/ultar-foreign.md` § Camera).
//!
//! The pictures never travel over the bus: an allowed app reads them from the service's
//! stream socket in its cell. The bus carries one call, made by the service for apps from
//! other systems (`ultar-foreign`) when an app it allows is about to use the camera. The
//! call starts the camera service where it is not running (it runs only while needed) and
//! makes it ask at once who is allowed.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "camera";

/// `camera.prepare` – an allowed app is about to connect to the stream socket.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Prepare {}

/// Answer to [`Prepare`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PrepareReply {
    /// Whether the device has a camera right now.
    pub present: bool,
}

impl Message for Prepare {
    const VERSION: u16 = 1;
}
impl Message for PrepareReply {
    const VERSION: u16 = 1;
}

impl Call for Prepare {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "prepare";
    type Reply = PrepareReply;
}
