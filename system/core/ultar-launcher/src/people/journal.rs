//! Whose files and app data are in place, and how far an exchange got: one small file,
//! written whole or not at all (`<people_root>/state`, `0600`).
//!
//! ```text
//! ultar-people 1
//! front 1000 anas
//! ```
//!
//! `front A`: everything in place is A's. `out A B`: A's things are being put away – what still
//! lies in place is A's. `in B`: nothing of A is left in place, B's things are being put there –
//! what lies in place is B's. So at every moment each entry in place has exactly one owner, also
//! after a power cut between two moves; [`super::swap`] finishes or takes back from there.

use crate::atomic;
use std::path::{Path, PathBuf};

const MAGIC: &str = "ultar-people 1";
/// Name of the file below the people's root.
pub const FILE: &str = "state";
/// Largest file read.
const MAX_BYTES: u64 = 1024;
/// What stands for a name nobody said yet.
const NO_NAME: &str = "-";
/// Longest account name (`ultar_bus::messages::account_local::MAX_NAME`).
const MAX_NAME: usize = ultar_bus::messages::account_local::MAX_NAME;

/// A person as the launcher knows them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Person {
    /// Kernel user id: never given to another account, the name of the person's folder.
    pub uid: u32,
    /// Account name; empty: not said yet (the first administrator of a device that did not
    /// tell people apart before, until they sign in).
    pub name: String,
}

/// Whether `name` is an account name as the account service makes them.
pub fn is_account(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c);
    name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(plain)
}

/// How far an exchange got.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Everything in place is this person's.
    Front(Person),
    /// The first person's things are being put away for the second's.
    Out(Person, Person),
    /// This person's things are being put in place.
    In(Person),
}

fn words(p: &Person) -> String {
    let name = if p.name.is_empty() { NO_NAME } else { &p.name };
    format!("{} {name}", p.uid)
}

fn person(uid: &str, name: &str) -> Option<Person> {
    let uid = uid.parse().ok().filter(|uid| *uid > 0)?;
    let name = match name {
        NO_NAME => String::new(),
        name => is_account(name).then(|| name.to_owned())?,
    };
    Some(Person { uid, name })
}

impl Phase {
    fn render(&self) -> String {
        let line = match self {
            Self::Front(p) => format!("front {}", words(p)),
            Self::Out(from, to) => format!("out {} {}", words(from), words(to)),
            Self::In(p) => format!("in {}", words(p)),
        };
        format!("{MAGIC}\n{line}\n")
    }

    fn parse(text: &str) -> Option<Self> {
        let line = text.strip_prefix(MAGIC)?.strip_prefix('\n')?;
        let line = line.strip_suffix('\n').filter(|l| !l.contains('\n'))?;
        let words: Vec<&str> = line.split(' ').collect();
        match words[..] {
            ["front", uid, name] => person(uid, name).map(Self::Front),
            ["in", uid, name] => person(uid, name).map(Self::In),
            ["out", uid, name, uid_to, name_to] => {
                let (from, to) = (person(uid, name)?, person(uid_to, name_to)?);
                (from.uid != to.uid).then_some(Self::Out(from, to))
            }
            _ => None,
        }
    }
}

fn file(root: &Path) -> PathBuf {
    root.join(FILE)
}

/// What the file below `root` says; `Ok(None)`: there is none (nobody signed in here since
/// people are told apart). A file that cannot be read or understood is an error: whose the
/// things in place are is then not known, and nobody gets them.
pub fn read(root: &Path) -> std::io::Result<Option<Phase>> {
    let bytes = match atomic::read(&file(root), MAX_BYTES) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(Phase::parse)
        .map(Some)
        .ok_or_else(|| std::io::ErrorKind::InvalidData.into())
}

/// Writes `phase` (synced before it returns).
pub fn write(root: &Path, phase: &Phase) -> std::io::Result<()> {
    atomic::write(&file(root), phase.render().as_bytes(), 0o600)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(uid: u32, name: &str) -> Person {
        let name = name.to_owned();
        Person { uid, name }
    }

    #[test]
    fn every_phase_is_read_as_it_was_written() {
        for phase in [
            Phase::Front(p(1000, "anas")),
            Phase::Front(p(1000, "")),
            Phase::Out(p(1000, "anas"), p(1002, "leila.k-2")),
            Phase::Out(p(1000, ""), p(1002, "leila")),
            Phase::In(p(1002, "leila")),
        ] {
            assert_eq!(Phase::parse(&phase.render()), Some(phase));
        }
    }

    #[test]
    fn a_file_that_says_something_else_is_no_answer() {
        for bad in [
            "",
            "ultar-people 1\n",
            "ultar-people 2\nfront 1000 anas\n",
            "ultar-people 1\nfront 1000\n",
            "ultar-people 1\nfront 0 root\n",
            "ultar-people 1\nfront x anas\n",
            "ultar-people 1\nfront 1000 ../x\n",
            "ultar-people 1\nfront 1000 Anas\n",
            "ultar-people 1\nfront 1000 anas\nfront 1001 leila\n",
            "ultar-people 1\nfront 1000 anas",
            "ultar-people 1\nout 1000 anas 1000 anas\n",
            "ultar-people 1\nout 1000 anas\n",
            "ultar-people 1\nback 1000 anas\n",
        ] {
            assert_eq!(Phase::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_missing_file_is_nobody_and_a_damaged_one_an_error() {
        let dir = std::env::temp_dir().join(format!("ulaunch-people-j-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir).unwrap(), None);
        let phase = Phase::In(p(1002, "leila"));
        write(&dir, &phase).unwrap();
        assert_eq!(read(&dir).unwrap(), Some(phase));
        std::fs::write(dir.join(FILE), b"ultar-people 1\nfront 10").unwrap();
        assert!(read(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
