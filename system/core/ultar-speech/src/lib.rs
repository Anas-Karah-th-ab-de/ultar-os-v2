//! # ultar-speech – the program that speaks, and the cell it speaks in
//!
//! The screen reader and voice control speak with eSpeak NG (package `espeak-ng`, GPL: a program of
//! its own, only its command line and the sound it writes are used,
//! `docs/archiv/integration/ultar-reader.md`). This crate starts it for both:
//!
//! * which of its voices speaks a language, how fast, and signs by their names ([`Words`]);
//! * the text goes in on standard input with a line end after it – the program takes the last byte
//!   of its input for one and drops it, whatever it is. Its own commands inside a text (a control
//!   character that sets pitch or volume, `[[` for bare sounds) are taken out: what stands on the
//!   screen is read, not obeyed;
//! * sound comes out on standard output as a WAV stream;
//! * the program of the image runs in a cell ([`cell`]): it has these two pipes and nothing else –
//!   no file, no network, no other process. It reads the text of every window, mail and web page,
//!   which anybody may have written.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod cell;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// The program of the package `espeak-ng` in the image. It needs no library and carries the sounds
/// and dictionaries of its languages in itself (`tools/sprachausgabe/baue-espeak.sh`).
const PROGRAM: &str = "/pkg/espeak-ng/bin/espeak-ng";

/// What is to be said.
#[derive(Clone, Copy, Debug)]
pub struct Words<'a> {
    /// The text.
    pub text: &'a str,
    /// Its language, a tag like `de` or `en`.
    pub lang: &'a str,
    /// Words a minute (`None`: the pace of the program).
    pub pace: Option<u32>,
    /// Signs are called by their names.
    pub signs: bool,
}

/// The program that speaks.
#[derive(Clone, Debug)]
pub struct Speaker {
    program: PathBuf,
    data: Option<PathBuf>,
    cell: bool,
}

impl Speaker {
    /// The program of the image, in its cell.
    pub fn shipped() -> Self {
        Self {
            program: PROGRAM.into(),
            data: None,
            cell: true,
        }
    }

    /// Another program that takes the same command line, with the folder of its data (`None`: it
    /// knows): the stand-ins of the tests, which open files of their own and so run without the
    /// cell. No service file of the image names one (`ultar-init/tests/shipped_services.rs`).
    pub fn other(program: PathBuf, data: Option<PathBuf>) -> Self {
        Self {
            program,
            data,
            cell: false,
        }
    }

    /// There is a program that speaks on this device.
    pub fn there(&self) -> bool {
        self.program.is_file()
    }

    /// Starts to say `words`; the sound comes on the standard output of the child, which the caller
    /// ends and waits for.
    pub fn start(&self, words: &Words) -> io::Result<Child> {
        let voice = voice_of(words.lang).ok_or(io::ErrorKind::InvalidInput)?;
        let mut command = if self.cell {
            cell::command(&self.program)?
        } else {
            Command::new(&self.program)
        };
        command.args(["-v", voice]);
        if let Some(pace) = words.pace {
            command.args(["-s", &pace.to_string()]);
        }
        command.args(["--stdout", "--stdin"]);
        if words.signs {
            command.arg("--punct");
        }
        if let Some(data) = &self.data {
            command.arg(format!("--path={}", data.display()));
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            // it reads everything before it speaks; a broken pipe shows as no sound
            let _ = stdin.write_all(plain(words.text).as_bytes());
        }
        Ok(child)
    }
}

/// The program's voice for a language tag (`en` is the American one); a tag with anything but
/// letters and `-` has none.
pub fn voice_of(lang: &str) -> Option<&str> {
    let plain = |c: char| c.is_ascii_alphabetic() || c == '-';
    match lang {
        "en" => Some("en-us"),
        "" => None,
        tag if tag.len() <= 12 && tag.chars().all(plain) => Some(tag),
        _ => None,
    }
}

/// The text as the program is to read it: without its own commands, with a line end after it (see
/// the crate documentation).
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    for c in text.chars() {
        if c == '[' && out.ends_with('[') {
            out.push(' ');
        }
        out.push(if c.is_control() && c != '\n' { ' ' } else { c });
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_has_a_voice_and_nothing_else_reaches_the_command_line() {
        assert_eq!(voice_of("de"), Some("de"));
        assert_eq!(voice_of("en"), Some("en-us"));
        assert_eq!(voice_of("ar"), Some("ar"));
        assert_eq!(voice_of("pt-br"), Some("pt-br"));
        for bad in ["", "de --path=/data", "de;x", "../de", "دي"] {
            assert_eq!(voice_of(bad), None, "{bad}");
        }
        assert_eq!(voice_of("sprache-zu-lang"), None);
    }

    #[test]
    fn a_text_ends_with_a_line_end_and_carries_no_command() {
        assert_eq!(plain("a"), "a\n");
        assert_eq!(plain("Ende\n"), "Ende\n\n");
        // Ctrl-A 100 p sets the pitch, a zero byte ends the text
        assert_eq!(plain("vor\u{1}100p\0nach\tdem"), "vor 100p nach dem\n");
        assert_eq!(plain("[[rule]] [[[x"), "[ [rule]] [ [ [x\n");
    }

    #[test]
    fn a_text_of_no_voice_starts_nothing() {
        let words = Words {
            text: "x",
            lang: "../de",
            pace: None,
            signs: false,
        };
        let nobody = Speaker::other("/nonexistent/espeak-ng".into(), None);
        assert!(!nobody.there());
        let why = nobody.start(&words).map(|_| ()).unwrap_err();
        assert_eq!(why.kind(), io::ErrorKind::InvalidInput);
    }
}
