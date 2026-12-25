//! Contract of the shell: which experience is currently shown, which apps show a window, whose
//! desktop it shows ([`ShellPerson`]), and the handbook's question about a section for the
//! helper ([`AskAbout`]).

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

/// `shell.windows` – which apps have windows (retained). Only the shell publishes it (it gets
/// the windows from the compositor) and only the launcher takes it, for the light sleep of
/// apps and to know whether an app that ended was closed: which app is looked at is nobody
/// else's business. Always the whole sets; sent when one changes, never per frame. It ends
/// with the shell: nobody knows then which app is looked at, and the launcher lets every app
/// go on until the next shell says it.
///
/// Each set holds the launcher's ids of the apps ([`app_set`]: sorted, each once, bounded).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ShellWindows {
    /// The apps that show at least one window that is not minimised.
    pub apps: Vec<String>,
    /// The apps that have a window at all (version 2).
    pub open: Vec<String>,
    /// Those of them that were asked to close every window they have (version 2).
    pub closing: Vec<String>,
}

/// One window, as [`ShellWindows::of_windows`] counts it.
#[derive(Clone, Copy, Debug)]
pub struct WindowOf<'a> {
    /// The launcher's id of its app.
    pub app: &'a str,
    /// It is minimised.
    pub minimised: bool,
    /// Its app was asked to close it.
    pub closing: bool,
}

impl ShellWindows {
    /// The report where the apps `ids` name show a window and no other app has one.
    pub fn of<I: IntoIterator<Item = S>, S: AsRef<str>>(ids: I) -> Self {
        let apps = app_set(ids);
        Self {
            open: apps.clone(),
            apps,
            closing: Vec::new(),
        }
    }

    /// The report for these windows.
    pub fn of_windows(windows: &[WindowOf<'_>]) -> Self {
        let stays = |app: &String| windows.iter().any(|w| w.app == app && !w.closing);
        let open = app_set(windows.iter().map(|w| w.app));
        Self {
            apps: app_set(windows.iter().filter(|w| !w.minimised).map(|w| w.app)),
            closing: open.iter().filter(|app| !stays(app)).cloned().collect(),
            open,
        }
    }

    /// Whether this is a report a shell makes; the launcher takes no other.
    pub fn is_valid(&self) -> bool {
        [&self.apps, &self.open, &self.closing]
            .into_iter()
            .all(|set| is_app_set(set))
    }
}

impl Message for ShellWindows {
    const VERSION: u16 = 2;
}

impl Topic for ShellWindows {
    const TOPIC: &'static str = "shell.windows";
    const RETAINED: bool = true;
    const WITH_SENDER: bool = true;
}

/// `shell.person` – whose desktop the shell shows (retained): said when the first picture for
/// that person is drawn. For each person the shell starts anew
/// (`docs/archiv/architecture/adr-personen.md`); the lock screen waits for this before it lifts the
/// lock for somebody who signed in, so nobody sees the desktop of the person before, nor an
/// empty one. Only the shell publishes it, only the lock screen takes it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ShellPerson {
    /// Account name; `None`: nobody's (nobody is signed in).
    pub user: Option<String>,
}

impl Message for ShellPerson {
    const VERSION: u16 = 1;
}

impl Topic for ShellPerson {
    const TOPIC: &'static str = "shell.person";
    const RETAINED: bool = true;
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
        let unsorted = vec!["b".to_owned(), "a".to_owned()];
        for wrong in 0..3 {
            let mut report = message.clone();
            let sets = [&mut report.apps, &mut report.open, &mut report.closing];
            sets.into_iter().nth(wrong).unwrap().clone_from(&unsorted);
            assert!(!report.is_valid(), "{wrong}");
        }
        assert_eq!(ShellWindows::TOPIC, "shell.windows");
        assert_eq!(ShellWindows::VERSION, 2);
    }

    #[test]
    fn an_app_is_closing_when_every_window_it_has_is() {
        let window = |app, minimised, closing| WindowOf {
            app,
            minimised,
            closing,
        };
        let report = ShellWindows::of_windows(&[
            window("files", false, true),
            window("editor", true, true),
            window("files", true, false),
            window("chat", true, false),
        ]);
        assert_eq!(report.apps, ["files"]);
        assert_eq!(report.open, ["chat", "editor", "files"]);
        assert_eq!(report.closing, ["editor"], "files keeps a window");
        assert!(report.is_valid());
        let none = ShellWindows::of_windows(&[]);
        assert_eq!(none, ShellWindows::default());
    }

    #[test]
    fn whose_desktop_is_shown_round_trips() {
        for user in [None, Some("leila".to_owned())] {
            let shown = ShellPerson { user };
            let back: ShellPerson = decode(&encode(&shown).unwrap()).unwrap();
            assert_eq!(back, shown);
        }
        assert_eq!(ShellPerson::TOPIC, "shell.person");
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
