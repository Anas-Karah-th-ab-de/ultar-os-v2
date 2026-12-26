//! What an installation leaves behind for whoever comes after it: the log of the remote installation on the medium
//! ([`Log`]), the text for its reason ([`reason_key`]) and the mark that writing has begun ([`Begun`]).

use std::path::{Path, PathBuf};

/// The log beside the spec: how a remote installation went.
pub const LOG_NAME: &str = "ultar-fern.log";
/// Largest log written.
const MAX_LOG_BYTES: u64 = 64 * 1024;
/// The line after which the target disk is no longer as it was.
pub const WRITING: &str = "writing";

/// The prepared log file beside the spec. Every line is written at once, in place and padded with spaces to
/// the length the file has: the kernel writes a file of `ULTAR-INSTALL` only at its own length (register
/// N-16), so `fern-stick.sh put` and the device check put an empty one (4 KiB of spaces) there – and an
/// installer that hangs or is ended leaves the last step it reached. What does not fit is cut at the front:
/// the reason stands at the end. An earlier start's lines stay: a medium started twice finds its password
/// blackened, and only the first start's lines tell why. The lines are the ones of the console – steps,
/// disks, partition names and the reason, never a value of the spec's `password`.
#[derive(Debug)]
pub struct Log {
    file: std::fs::File,
    len: usize,
    lines: Vec<String>,
}

impl Log {
    /// Opens the prepared file at `path`; an error when there is none (it is never created).
    pub fn open(path: &Path) -> std::io::Result<Log> {
        use std::io::Read;
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)?;
        let len = file.metadata()?.len();
        if len > MAX_LOG_BYTES {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let mut old = Vec::new();
        Read::by_ref(&mut file)
            .take(MAX_LOG_BYTES)
            .read_to_end(&mut old)?;
        let mut lines: Vec<String> = String::from_utf8_lossy(&old)
            .lines()
            .map(|l| l.trim_end().to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        lines.push("--- start of the medium".to_owned());
        Ok(Log {
            file,
            len: len as usize,
            lines,
        })
    }

    /// Adds `line` and writes the file.
    pub fn add(&mut self, line: &str) -> std::io::Result<()> {
        use std::io::{Seek, SeekFrom, Write};
        self.lines.push(line.to_owned());
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&log_bytes(&self.lines, self.len))?;
        self.file.sync_all()
    }
}

/// The last lines that fit into `len` bytes, then spaces and a line end.
fn log_bytes(lines: &[String], len: usize) -> Vec<u8> {
    let mut first = lines.len();
    let mut used = 1;
    while first > 0 && used + lines[first - 1].len() < len {
        used += lines[first - 1].len() + 1;
        first -= 1;
    }
    let mut out = Vec::with_capacity(len);
    for line in &lines[first..] {
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
    out.resize(len.saturating_sub(1), b' ');
    out.resize(len, b'\n');
    out
}

/// The catalog key that explains `reason` (an error of the remote installation): the key it names
/// itself (a step's or the engine's), otherwise the group it belongs to.
pub fn reason_key(reason: &str) -> &str {
    if let Some(at) = reason.find("installer.") {
        let key = &reason[at..];
        let end = key
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_'))
            .unwrap_or(key.len());
        return key[..end].trim_end_matches('.');
    }
    if reason.starts_with("spec: ") {
        "installer.remote.spec"
    } else {
        "installer.remote.disk"
    }
}

/// Whether an installation has begun to write to a disk since the machine started: a file in the installer's
/// directory below `/run` (memory, `dirs` in `installer.toml`). An installer that ended while writing is started
/// again by init and would otherwise say "nothing has been written" when it is cancelled.
#[derive(Debug, Clone, Default)]
pub struct Begun(Option<PathBuf>);

impl Begun {
    /// The mark in directory `state`; `None`: nothing is remembered beyond this process.
    pub fn new(state: Option<&Path>) -> Begun {
        Begun(state.map(|d| d.join("writing")))
    }

    /// Sets the mark: before the first byte is written.
    pub fn set(&self) -> std::io::Result<()> {
        self.0.as_ref().map_or(Ok(()), |p| std::fs::write(p, b""))
    }

    /// Whether it was set, by this process or an earlier one.
    pub fn is_set(&self) -> bool {
        self.0.as_ref().is_some_and(|p| p.exists())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The log keeps the file's length (the kernel writes the medium's start partition only so), ends with the
    /// reason also when it is too short for everything, and is not created where none was prepared.
    #[test]
    fn the_log_is_written_in_place_and_keeps_the_reason() {
        let dir = std::env::temp_dir().join(format!("fernlog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(LOG_NAME);
        let lines: Vec<String> = (0..40)
            .map(|i| format!("step={i}"))
            .chain(["failed: step Encryption refused: installer.reason.tpm".to_owned()])
            .collect();
        let write = |lines: &[String]| {
            let mut log = Log::open(&path)?;
            lines.iter().try_for_each(|l| log.add(l))
        };
        assert_eq!(
            write(&lines).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        for len in [4096usize, 100, 1, 0] {
            std::fs::write(&path, vec![b' '; len]).unwrap();
            write(&lines).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(text.len(), len);
            assert_eq!(text.contains("installer.reason.tpm"), len >= 100, "{len}");
            assert_eq!(
                text.starts_with("--- start of the medium\nstep=0\n"),
                len == 4096,
                "{len}"
            );
        }
        // ended in the middle: the last step is there; the second start of the same medium adds its lines
        std::fs::write(&path, vec![b' '; 4096]).unwrap();
        write(&lines[..2]).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .trim_end()
            .ends_with("step=1"));
        write(&["failed: spec: password missing".to_owned()]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.len(), 4096);
        assert!(
            text.find("step=1") < text.find("password missing"),
            "{text}"
        );
        assert_eq!(text.matches("--- start").count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_reason_has_a_text() {
        use crate::engine::EngineError;
        use crate::headless::{HeadlessError, SpecError};
        use crate::wizard::Step;
        let tr = crate::i18n::translator(ultar_i18n::Lang::Ar);
        let reasons = [
            HeadlessError::Blocked(Step::Encryption, "installer.reason.tpm").to_string(),
            HeadlessError::NoSuchDisk.to_string(),
            HeadlessError::EraseNotConfirmed.to_string(),
            HeadlessError::Required.to_string(),
            HeadlessError::Ambiguous.to_string(),
            HeadlessError::NoModel.to_string(),
            EngineError::TargetChanged.to_string(),
            EngineError::Gpt.to_string(),
            format!("spec: {}", SpecError::Missing("password")),
        ];
        for r in &reasons {
            assert!(tr.has(reason_key(r)), "{r}: {}", reason_key(r));
        }
        assert_eq!(reason_key(&reasons[0]), "installer.reason.tpm");
        assert_eq!(reason_key(&reasons[5]), "installer.remote.model");
        assert_eq!(reason_key(&reasons[6]), "installer.error.target_changed");
        assert_eq!(reason_key(&reasons[8]), "installer.remote.spec");
    }

    /// The next process sees the mark; without a directory there is none, and one that cannot be written is said.
    #[test]
    fn the_mark_outlives_the_process_that_set_it() {
        let dir = std::env::temp_dir().join(format!("begun-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!Begun::new(Some(&dir)).is_set());
        Begun::new(Some(&dir)).set().unwrap();
        assert!(Begun::new(Some(&dir)).is_set());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(Begun::new(Some(&dir)).set().is_err());
        let none = Begun::new(None);
        assert!(none.set().is_ok() && !none.is_set());
    }
}
