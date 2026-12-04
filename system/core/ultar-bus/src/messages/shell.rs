//! Contract of the shell: which experience is currently shown, and which apps show a window.

use super::app_set::{app_set, is_app_set};
use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// The two experiences that run on the one compositor.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// Touch-first single-window experience.
    #[default]
    Mobile,
    /// Windowed experience with keyboard and pointer.
    Desktop,
}

/// `shell.mode` – the active experience (retained, so applications that
/// start later lay themselves out correctly right away).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ShellMode {
    /// Experience now in effect.
    pub mode: Mode,
}

impl Message for ShellMode {
    const VERSION: u16 = 1;
}

impl Topic for ShellMode {
    const TOPIC: &'static str = "shell.mode";
    const RETAINED: bool = true;
}

/// `shell.windows` – the apps that show at least one window that is not minimised
/// (retained). Only the shell publishes it (it gets the windows from the compositor) and
/// only the launcher takes it, for the light sleep of apps: which app is looked at is
/// nobody else's business. Always the whole set; sent when the set changes, never per
/// frame.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ShellWindows {
    /// The launcher's ids of those apps ([`app_set`]: sorted, each once, bounded).
    pub apps: Vec<String>,
}

impl ShellWindows {
    /// The report for the apps `ids` name.
    pub fn of<I: IntoIterator<Item = S>, S: AsRef<str>>(ids: I) -> Self {
        Self { apps: app_set(ids) }
    }

    /// Whether this is a report a shell makes; the launcher takes no other.
    pub fn is_valid(&self) -> bool {
        is_app_set(&self.apps)
    }
}

impl Message for ShellWindows {
    const VERSION: u16 = 1;
}

impl Topic for ShellWindows {
    const TOPIC: &'static str = "shell.windows";
    const RETAINED: bool = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn shell_mode_round_trips() {
        for mode in [Mode::Mobile, Mode::Desktop] {
            let message = ShellMode { mode };
            assert_eq!(
                decode::<ShellMode>(&encode(&message).unwrap()).unwrap(),
                message
            );
        }
        assert_eq!(ShellMode::default().mode, Mode::Mobile);
    }

    #[test]
    fn shell_windows_round_trip_as_a_checked_set() {
        let message = ShellWindows::of(["files", "foreign.apk-chat", "files"]);
        assert_eq!(message.apps, ["files", "foreign.apk-chat"]);
        assert_eq!(
            decode::<ShellWindows>(&encode(&message).unwrap()).unwrap(),
            message
        );
        assert!(message.is_valid() && ShellWindows::default().is_valid());
        let unsorted = ShellWindows {
            apps: vec!["b".into(), "a".into()],
        };
        assert!(!unsorted.is_valid());
        assert_eq!(ShellWindows::TOPIC, "shell.windows");
        assert_eq!(ShellWindows::VERSION, 1);
    }
}
