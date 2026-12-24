//! Contract of the camera service for apps from other systems (`ultar-camerad`,
//! `docs/archiv/integration/ultar-foreign.md` § Camera).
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

/// `camera.apps` – the system apps the person allowed the camera "always" in the system dialog;
/// for Settings › Apps, where it can be taken back (OFFEN-PLAN 7.10a).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Apps {}

/// Answer to [`Apps`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AppsReply {
    /// Launcher ids, sorted.
    pub apps: Vec<String>,
}

/// `camera.forget` – takes the camera of a system app back ("always" and "this time"); pictures
/// it gets now end. The next time it asks, the person is asked again.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Forget {
    /// The launcher's id of the app.
    pub app: String,
}

/// Answer to [`Forget`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Forgotten {
    /// The app has the camera no more, also after a restart (`false`: no app id, or the
    /// service could not write it down).
    pub ok: bool,
}

macro_rules! call {
    ($call:ty, $method:literal, $reply:ty) => {
        impl Message for $call {
            const VERSION: u16 = 1;
        }
        impl Message for $reply {
            const VERSION: u16 = 1;
        }
        impl Call for $call {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
            type Reply = $reply;
        }
    };
}
call!(Apps, "apps", AppsReply);
call!(Forget, "forget", Forgotten);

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
