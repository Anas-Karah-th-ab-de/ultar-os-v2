//! Why something was not read, copied or unpacked, and what the person is told of it: the file
//! is damaged, there is no room, or the device could not write. The system log has the kernel's
//! reason.
//!
//! Until 25.12.2026 everything that ended the unpacking of a component was „damaged“: on a disk
//! that took no new file any more (G1) the Store deleted a good download, and nothing said what
//! the kernel had answered.

use crate::cellrun::{Ran, WORK_FAILED};
use std::error::Error;
use std::io::ErrorKind;
use std::path::Path;
use ultar_bus::messages::foreign::Failure;

/// `ENOENT`, `EEXIST`, `ENOTDIR`, `EISDIR`: names of an archive that do not fit together.
const NAMES: [i32; 4] = [2, 17, 20, 21];
/// `ENOSPC`.
const NO_SPACE: i32 = 28;
/// `EDQUOT`: the room of a user or a folder is used up.
const OVER_QUOTA: i32 = 122;
/// With this much room left „no space“ means something else (the file system has no entry left, the
/// disk has a fault): the person would delete files for nothing.
const ROOMY: u64 = 256 << 20;
/// With less than this, a cell that did not come about had no room for folders of its own.
const FULL: u64 = 1 << 20;
/// Most characters of a reason in the log.
const MAX_SAID: usize = 300;

/// What went wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// What was read cannot be read, or is not what it claims to be.
    Source,
    /// The kernel refused to write: its error number (0: it named none).
    Device(i32),
    /// The cell that was to do the work did not come about, or took too long.
    Cell,
}

/// What went wrong and what was said about it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fault {
    /// What went wrong.
    pub cause: Cause,
    /// The reason, for the system log.
    pub said: String,
}

/// The error number of the kernel in `e`. The reader of archives wraps what the kernel said, and
/// where it makes a directory or a link it keeps only the words, with the number as the standard
/// library writes it: „… (os error 28) when creating dir …“.
fn number(e: &std::io::Error) -> Option<i32> {
    if let Some(n) = e.raw_os_error() {
        return Some(n);
    }
    let mut inner = e.get_ref().map(|i| i as &(dyn Error + 'static));
    while let Some(i) = inner {
        if let Some(io) = i.downcast_ref::<std::io::Error>() {
            return number(io);
        }
        inner = i.source();
    }
    let said = words(e);
    let (_, rest) = said.split_once("(os error ")?;
    rest.split_once(')')?.0.parse().ok()
}

/// The error with everything it wraps, in one line.
fn words(e: &std::io::Error) -> String {
    let mut out = e.to_string();
    let mut inner = Error::source(e);
    while let Some(i) = inner {
        let more = i.to_string();
        if !out.ends_with(&more) {
            out = format!("{out}: {more}");
        }
        inner = i.source();
    }
    out
}

impl Fault {
    /// A fault with its reason (one line, not too long).
    pub fn new(cause: Cause, said: &str) -> Self {
        let plain = |c: char| if c.is_control() { ' ' } else { c };
        Self {
            cause,
            said: said.chars().map(plain).take(MAX_SAID).collect(),
        }
    }

    /// A read that failed.
    pub fn reading(e: &std::io::Error) -> Self {
        Self::new(Cause::Source, &words(e))
    }

    /// A write that failed.
    pub fn writing(e: &std::io::Error) -> Self {
        let errno = number(e).unwrap_or(match e.kind() {
            ErrorKind::StorageFull => NO_SPACE,
            ErrorKind::QuotaExceeded => OVER_QUOTA,
            _ => 0,
        });
        Self::new(Cause::Device(errno), &words(e))
    }

    /// Unpacking failed. The digest of the archive was checked before: with an error number it was
    /// the kernel, without one, or with one about names, the archive.
    pub fn unpacking(e: &std::io::Error) -> Self {
        let said = Self::writing(e);
        match said.cause {
            Cause::Device(0) => Self::reading(e),
            Cause::Device(n) if NAMES.contains(&n) => Self::reading(e),
            _ => said,
        }
    }

    /// How a cell of the service's own work (unpacking, emptying) ended.
    pub fn of_cell(ran: &std::io::Result<Ran>) -> Result<(), Self> {
        let ran = ran
            .as_ref()
            .map_err(|e| Self::new(Cause::Cell, &format!("not started: {}", words(e))))?;
        let said = String::from_utf8_lossy(&ran.output);
        match ran.code {
            Some(0) => Ok(()),
            Some(WORK_FAILED) => Err(Self::read(&said)),
            code => Err(Self::new(
                Cause::Cell,
                &format!("code {code:?} {}", said.trim()),
            )),
        }
    }

    /// The fault a cell wrote as its last line (`Display`).
    fn read(output: &str) -> Self {
        let line = output.trim().lines().next_back().unwrap_or_default();
        let fault = line.split_once(": ").and_then(|(kind, said)| {
            let cause = match kind {
                "source" => Cause::Source,
                "cell" => Cause::Cell,
                _ => Cause::Device(kind.strip_prefix("errno ")?.parse().ok()?),
            };
            Some(Self::new(cause, said))
        });
        fault.unwrap_or_else(|| Self::new(Cause::Cell, line))
    }

    /// What the person is told; `free`: the bytes free where it was written.
    pub fn failure(&self, free: u64) -> Failure {
        match self.cause {
            Cause::Source => Failure::Damaged,
            Cause::Device(OVER_QUOTA) => Failure::Space,
            Cause::Device(NO_SPACE) if free < ROOMY => Failure::Space,
            Cause::Device(_) => Failure::NotWritten,
            Cause::Cell if free < FULL => Failure::Space,
            Cause::Cell => Failure::Internal,
        }
    }

    /// Names the fault in the system log (the service's standard error) and says what the person is
    /// told. `root`: where the service writes.
    pub fn report(&self, root: &Path, what: &str) -> Failure {
        let free = free(root);
        let failure = self.failure(free);
        eprintln!(
            "foreign: {what}: {failure:?}: {self} ({} MiB free)",
            free >> 20
        );
        failure
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.cause {
            Cause::Source => write!(f, "source: {}", self.said),
            Cause::Device(n) => write!(f, "errno {n}: {}", self.said),
            Cause::Cell => write!(f, "cell: {}", self.said),
        }
    }
}

/// One word for a failure in the system log.
pub const fn word(failure: Failure) -> &'static str {
    match failure {
        Failure::Damaged => "damaged",
        Failure::Refused => "refused",
        Failure::NoPrograms => "no_programs",
        Failure::Network => "network",
        Failure::Space => "space",
        Failure::Launcher => "launcher",
        Failure::NoConfirmation => "no_confirmation",
        Failure::SignerChanged => "signer_changed",
        Failure::Older => "older",
        Failure::Internal => "internal",
        Failure::NotWritten => "not_written",
    }
}

/// Free bytes where the service keeps what it installs.
pub fn free(root: &Path) -> u64 {
    rustix::fs::statvfs(root).map_or(0, |s| s.f_bavail.saturating_mul(s.f_frsize))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An error as the reader of archives makes them: its own words, the kernel's error inside.
    #[derive(Debug)]
    struct Wrapped(&'static str, std::io::Error);

    impl std::fmt::Display for Wrapped {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl Error for Wrapped {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            Some(&self.1)
        }
    }

    fn wrapped(what: &'static str, e: std::io::Error) -> std::io::Error {
        std::io::Error::new(e.kind(), Wrapped(what, e))
    }

    #[test]
    fn a_refusal_of_the_kernel_is_found_below_the_words_of_the_archive_reader() {
        let os = std::io::Error::from_raw_os_error;
        let deep = wrapped("failed to unpack `a`", wrapped("into `b`", os(NO_SPACE)));
        let fault = Fault::unpacking(&deep);
        assert_eq!(fault.cause, Cause::Device(NO_SPACE));
        assert!(
            fault.said.starts_with("failed to unpack `a`: into `b`: "),
            "{}",
            fault.said
        );
        let direct = std::io::Error::other(os(5));
        assert_eq!(Fault::unpacking(&direct).cause, Cause::Device(5));
        // (a directory or a link: only words are left of it)
        let text = format!("{} when creating dir /usr", os(NO_SPACE));
        let worded = std::io::Error::new(ErrorKind::StorageFull, text);
        let dir = wrapped("failed to unpack `/usr`", worded);
        assert_eq!(Fault::unpacking(&dir).cause, Cause::Device(NO_SPACE));
        // the archive itself: no error number
        let gz = std::io::Error::new(ErrorKind::InvalidInput, "corrupt deflate stream");
        assert_eq!(Fault::unpacking(&gz).cause, Cause::Source);
        let torn = wrapped("failed to iterate", ErrorKind::UnexpectedEof.into());
        assert_eq!(Fault::unpacking(&torn).cause, Cause::Source);
        for kind in [
            ErrorKind::InvalidData,
            ErrorKind::UnexpectedEof,
            ErrorKind::Other,
        ] {
            assert_eq!(Fault::unpacking(&kind.into()).cause, Cause::Source);
        }
        // a file where a folder is to be: names of the archive, not the disk
        for errno in NAMES {
            assert_eq!(Fault::unpacking(&os(errno)).cause, Cause::Source);
            assert_eq!(Fault::writing(&os(errno)).cause, Cause::Device(errno));
        }
        // an error that lost its number on the way
        let full = Fault::unpacking(&ErrorKind::StorageFull.into());
        assert_eq!(full.cause, Cause::Device(NO_SPACE));
        assert_eq!(Fault::unpacking(&os(12)).cause, Cause::Device(12));
    }

    #[test]
    fn no_space_is_said_only_where_there_is_none() {
        let device = |n, free| Fault::new(Cause::Device(n), "").failure(free);
        assert_eq!(device(NO_SPACE, 0), Failure::Space);
        assert_eq!(device(NO_SPACE, ROOMY - 1), Failure::Space);
        // 100 GiB free and still „no space“: the disk takes no new file (G1, 25.12.2026)
        assert_eq!(device(NO_SPACE, 100 << 30), Failure::NotWritten);
        assert_eq!(device(OVER_QUOTA, 100 << 30), Failure::Space);
        for n in [5, 30, 0] {
            assert_eq!(device(n, 0), Failure::NotWritten, "errno {n}");
        }
        assert_eq!(Fault::new(Cause::Source, "").failure(0), Failure::Damaged);
        // a cell that did not start or ran out of time; on a full disk it had no room for its own
        let cell = Fault::new(Cause::Cell, "");
        assert_eq!(cell.failure(FULL), Failure::Internal);
        assert_eq!(cell.failure(0), Failure::Space);
    }

    #[test]
    fn what_a_cell_says_reaches_the_service() {
        let ran = |code, output: &str| {
            Ok(Ran {
                code,
                output: output.as_bytes().to_vec(),
            })
        };
        assert_eq!(Fault::of_cell(&ran(Some(0), "")), Ok(()));
        for cause in [Cause::Device(28), Cause::Source, Cause::Cell] {
            let fault = Fault::new(cause, "failed to unpack `/usr/x`: it is so: really");
            let line = format!("{fault}\n");
            assert_eq!(Fault::of_cell(&ran(Some(WORK_FAILED), &line)), Err(fault));
        }
        // a cell that did not come about (a step of its view), or was ended: neither the archive
        // nor the disk is blamed
        let cause = |r| Fault::of_cell(&r).map_err(|f| f.cause);
        assert_eq!(cause(ran(Some(148), "")), Err(Cause::Cell));
        assert_eq!(cause(ran(None, "errno 28: x")), Err(Cause::Cell));
        assert_eq!(cause(ran(Some(WORK_FAILED), "nonsense")), Err(Cause::Cell));
        let gone = Err(std::io::Error::from_raw_os_error(2));
        assert_eq!(cause(gone), Err(Cause::Cell));
    }

    #[test]
    fn a_reason_stays_one_line_of_the_log() {
        let fault = Fault::new(Cause::Source, &format!("a\nforeign: b{}", "c".repeat(999)));
        assert!(!fault.said.contains('\n') && fault.said.chars().count() == MAX_SAID);
    }
}
