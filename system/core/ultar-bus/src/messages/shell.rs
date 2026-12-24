//! Contract of the shell: which experience is currently shown, which apps show a window, and
//! the handbook's question about a section for the helper ([`AskAbout`]).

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
/// frame. It ends with the shell: nobody knows then which app is looked at, and the launcher
/// lets every app go on until the next shell says it.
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
    const WITH_SENDER: bool = true;
}

/// Longest section id of the handbook in [`AskAbout`].
pub const MAX_SECTION: usize = 40;

/// `shell.ask_about` – the handbook asks the shell to open the helper's sheet with a question
/// about one of its sections (board ManualReader, "Ask the helper about this"). It names the
/// section by its id only (`fix-sound`); the shell writes the question in its own words into
/// the helper's field, and the person sends it – no text of an app ever becomes a request.
/// Only the handbook may publish it (bus policy), only the shell takes it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AskAbout {
    /// The section's id: lower-case letters, digits and `-`, at most [`MAX_SECTION`] bytes.
    pub section: String,
}

impl AskAbout {
    /// Whether the id has the shape of a section id.
    pub fn is_valid(&self) -> bool {
        !self.section.is_empty()
            && self.section.len() <= MAX_SECTION
            && self
                .section
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    }
}

impl Message for AskAbout {
    const VERSION: u16 = 1;
}

impl Topic for AskAbout {
    const TOPIC: &'static str = "shell.ask_about";
    const RETAINED: bool = false;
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

    #[test]
    fn a_question_about_a_section_names_only_its_id() {
        let ask = AskAbout {
            section: "fix-sound".into(),
        };
        assert!(ask.is_valid());
        assert_eq!(decode::<AskAbout>(&encode(&ask).unwrap()).unwrap(), ask);
        for bad in ["", "Fix", "fix sound", "../x", &"a".repeat(41)] {
            let ask = AskAbout {
                section: bad.to_owned(),
            };
            assert!(!ask.is_valid(), "{bad}");
        }
        assert_eq!(AskAbout::TOPIC, "shell.ask_about");
    }
}
