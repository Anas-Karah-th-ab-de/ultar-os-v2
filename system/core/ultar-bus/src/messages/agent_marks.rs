//! Contract of the badge "Helper" (UI plan §3.4, rule R8): while the helper takes a step in
//! an app (its document, its window), it says which app; the shell marks that app's windows
//! (`Request::MarkWindow`, drawn by the compositor) and takes the mark away when the step
//! ends. Only the helper publishes it (bus policy).
//!
//! | Name | Kind | Retained | Owner |
//! |---|---|---|---|
//! | `agent.operating` | topic | yes | `ultar-agentd` |

use super::app_set::MAX_APP_ID;
use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// `agent.operating` – the app the helper operates in the step running now (the launcher's
/// id); `None`: no step in an app.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Operating {
    /// The launcher's id of the app.
    pub app: Option<String>,
}

impl Operating {
    /// A step in `app` begins.
    pub fn of(app: &str) -> Self {
        Self {
            app: Some(app.to_owned()),
        }
    }

    /// The app, when the report names a valid id (anything else marks nothing).
    pub fn app(&self) -> Option<&str> {
        self.app
            .as_deref()
            .filter(|a| !a.is_empty() && a.len() <= MAX_APP_ID)
    }
}

impl Message for Operating {
    const VERSION: u16 = 1;
}

impl Topic for Operating {
    const TOPIC: &'static str = "agent.operating";
    const RETAINED: bool = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_valid_id_marks_anything() {
        assert_eq!(Operating::of("office-suite").app(), Some("office-suite"));
        assert_eq!(Operating::default().app(), None);
        assert_eq!(Operating::of("").app(), None);
        assert_eq!(Operating::of(&"x".repeat(MAX_APP_ID + 1)).app(), None);
    }
}
