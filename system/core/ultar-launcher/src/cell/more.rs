//! Further windows of a running app (OFFEN-PLAN 2.7, 9.2): the launcher tells the cell's first
//! process, its own code, to start the app's program once more in the same cell – with a URI to
//! open or empty. The new process has what the app has (user, view, rights, limits, network,
//! call filter): it is a child of the confined process, nothing is entered from outside.
//!
//! The way in is the cell's standard input, which only the launcher writes: one line per window.
//! The first process runs as the app's user, so the app could read or steal such a line; it names
//! only what this very app was asked to open.

use super::super::open::{check_text, OPEN_ENV};
use super::super::plan::ACTIVATION_ENV;
use super::super::spawn::RELAY_MARK;
use super::Program;
use std::process::{Command, Stdio};

/// Most processes of one cell started this way at a time.
pub const MAX_MORE: usize = 8;
/// Longest line kept.
const MAX_LINE: usize = 8192;

/// One further window.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct More {
    /// The compositor's activation token (0: none).
    pub token: u64,
    /// The URI to open.
    pub uri: Option<String>,
}

impl More {
    /// The line for the cell.
    pub fn render(&self) -> String {
        let uri = self.uri.as_deref().unwrap_or("");
        format!("{RELAY_MARK}open {} {uri}\n", self.token)
    }

    /// Reads one line; anything else than what [`Self::render`] writes is `None`.
    pub fn parse(line: &str) -> Option<Self> {
        let rest = line.strip_prefix(RELAY_MARK)?.strip_prefix("open ")?;
        let (token, uri) = rest.split_once(' ')?;
        let uri = (!uri.is_empty()).then(|| uri.to_owned());
        uri.as_deref().is_none_or(check_text).then_some(())?;
        let token = token.parse().ok()?;
        Some(Self { token, uri })
    }

    /// The program for this window: as the first one, but with its own token and URI.
    pub fn command(&self, program: &Program) -> Command {
        let mut command = Command::new(&program.exec);
        command
            .args(&program.args)
            .stdin(Stdio::null())
            .env_remove(super::STATUS_ENV)
            .env_remove(ACTIVATION_ENV)
            .env_remove(OPEN_ENV);
        if self.token != 0 {
            command.env(ACTIVATION_ENV, self.token.to_string());
        }
        if let Some(uri) = &self.uri {
            command.env(OPEN_ENV, uri);
        }
        command
    }
}

/// The lines that came so far.
#[derive(Default)]
pub struct Lines(Vec<u8>);

impl Lines {
    /// Takes `bytes`; the whole lines in them, read. A line that never ends is dropped.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<More> {
        self.0.extend_from_slice(bytes);
        let mut found = Vec::new();
        while let Some(end) = self.0.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.0.drain(..=end).collect();
            let line = std::str::from_utf8(&line[..end]).ok();
            found.extend(line.and_then(More::parse));
        }
        if self.0.len() > MAX_LINE {
            self.0.clear();
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_travels_as_one_line() {
        let uri = Some("files://documents/a b%20\u{645}.txt".to_owned());
        for more in [
            More { token: 7, uri },
            More {
                token: 0,
                uri: None,
            },
        ] {
            let line = more.render();
            let (first, rest) = line.as_bytes().split_at(5);
            let mut lines = Lines::default();
            assert!(lines.push(first).is_empty());
            assert_eq!(lines.push(rest), [more]);
        }
        let mut lines = Lines::default();
        let odd = b"open 1 x:\n@ultar open x y:\n@ultar open 1\n@ultar open 1 no-scheme\n@ultar open 1 \xff:\n";
        assert!(lines.push(odd).is_empty());
        assert!(lines.push(&[b'a'; 3 * MAX_LINE]).is_empty());
        assert!(lines.0.is_empty());
    }
}
