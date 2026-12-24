//! Whose apps run in the background (part of [`super::launcher`], re-exported there; OFFEN-PLAN
//! 1.6).

use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// One running app without a window on the screen, and the person it runs for.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AppOwner {
    /// The app id.
    pub app: String,
    /// The account name of the person who was in front when the app was started, or who opened
    /// it again since.
    pub person: String,
}

/// Topic `launcher.owners` – whom the apps in the background run for, always the whole list
/// (retained). The settings service answers such an app with the values of its own person while
/// somebody else is in front. An app with a window on the screen is not listed: the person in
/// front uses it. Only that service may follow the topic (bus policy): who uses which app is
/// nobody else's business.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Owners {
    /// The apps, by id; one that nobody was signed in for is not listed.
    pub apps: Vec<AppOwner>,
}

impl Owners {
    /// The person `app` runs for.
    pub fn of(&self, app: &str) -> Option<&str> {
        let owner = self.apps.iter().find(|o| o.app == app)?;
        Some(owner.person.as_str())
    }
}

impl Message for Owners {
    const VERSION: u16 = 1;
}

impl Topic for Owners {
    const TOPIC: &'static str = "launcher.owners";
    const RETAINED: bool = true;
}
