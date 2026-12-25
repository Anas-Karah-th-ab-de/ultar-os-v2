//! The light sleep of apps for who shows it (part of [`super::launcher`], re-exported there;
//! `docs/archiv/architecture/adr-wecken-und-ruhe.md`, section 5): which apps stand still, and
//! which woke so often that the launcher lets them run.

use super::launcher::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// What the light sleep does with a running app.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rest {
    /// It runs: it is in use, or nobody said that it is not.
    Awake,
    /// It stands still until it is needed.
    Asleep,
    /// It was woken more often than the launcher allows. It runs on without a window –
    /// that costs power – until the person opens it again.
    Throttled,
}

impl Rest {
    /// Stable lower-case word.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Awake => "awake",
            Self::Asleep => "asleep",
            Self::Throttled => "throttled",
        }
    }
}

/// One running app the light sleep is responsible for.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AppRest {
    /// App id.
    pub app: String,
    /// What it does now.
    pub rest: Rest,
    /// How often data on its connections or its own alarm woke it since it was started.
    pub wakes: u32,
}

/// `launcher.rests` – which apps sleep and which wake too often (the Settings app).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rests {}

/// Answer to [`Rests`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct RestsReply {
    /// Whether apps are put to sleep on this device at all (`[sleep] enabled`).
    pub enabled: bool,
    /// The running apps that may sleep, by id. An app not named here is never held.
    pub apps: Vec<AppRest>,
}

impl Message for Rests {
    const VERSION: u16 = 1;
}
impl Message for RestsReply {
    const VERSION: u16 = 1;
}

impl Call for Rests {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "rests";
    type Reply = RestsReply;
}
