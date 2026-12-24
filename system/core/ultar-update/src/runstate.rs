//! What the service knows about the running system and must not forget when it ends and is started
//! again (OFFEN-PLAN 3.6): whether the network is metered, which release was found, what the person was
//! already told, which drives were already looked at, and how often unprivileged callers asked.
//!
//! Without it a service that sleeps between two runs would wake up wrong: an unknown network counts as
//! metered (no automatic update), the same stick is offered again, the same news posted again, and an
//! app could get a fresh share of requests by waiting for the service to end.
//!
//! The file lives in a directory that ends with the system start (`/run`, `--run-dir`): after a restart
//! of the machine the network may be another one, and drives and news count anew – as before. It is a
//! memory aid, not a record: a missing or damaged file means "nothing known", and an entry that cannot be
//! written costs at most a repeated notification.

use crate::contract::Phase;
use crate::fsutil::{read_bounded, write_atomic};
use crate::service::lock;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Largest file that is read.
const MAX_BYTES: u64 = 64 * 1024;
/// Most drives and most requests that are kept.
const MAX_ENTRIES: usize = 64;
/// First line; another one is not read.
const HEADER: &str = "ultar-update-run 1";

/// What is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// What the network service said last (`None`: nothing yet).
    pub metered: Option<bool>,
    /// The release found last: version, critical, key of its notes.
    pub available: Option<(String, bool, String)>,
    /// The news posted last: phase and version.
    pub told: Option<(Phase, String)>,
    /// Drives that were already looked at and are still there.
    pub drives: Vec<String>,
    /// When unprivileged callers started jobs lately (Unix seconds).
    pub recent: Vec<u64>,
}

/// The phases news is posted about, by their name in the file.
const PHASES: [(&str, Phase); 2] = [
    ("available", Phase::Available),
    ("restart", Phase::RebootRequired),
];

fn plain(text: &str) -> bool {
    !text.is_empty() && text.len() <= 512 && !text.chars().any(char::is_control)
}

impl Kept {
    /// The file's text. Texts with control characters (line ends) are left out.
    fn text(&self) -> String {
        let mut out = format!("{HEADER}\n");
        let mut line = |key: &str, value: &str| {
            if plain(value) {
                out.push_str(&format!("{key}={value}\n"));
            }
        };
        if let Some(metered) = self.metered {
            line("metered", if metered { "yes" } else { "no" });
        }
        if let Some((version, critical, notes)) = &self.available {
            if plain(notes) && !version.contains(' ') {
                let critical = if *critical { "critical" } else { "normal" };
                line("available", &format!("{version} {critical} {notes}"));
            }
        }
        if let Some((phase, version)) = &self.told {
            if let Some((name, _)) = PHASES.iter().find(|p| p.1 == *phase) {
                line("told", &format!("{name} {version}"));
            }
        }
        let (drives, recent) = (self.drives.iter(), self.recent.iter());
        drives.take(MAX_ENTRIES).for_each(|id| line("drive", id));
        recent
            .take(MAX_ENTRIES)
            .for_each(|t| line("request", &t.to_string()));
        out
    }

    /// Reads [`Kept::text`]; `None` when any line is not understood.
    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let mut kept = Self::default();
        for line in lines {
            let (key, value) = line.split_once('=')?;
            if !plain(value) {
                return None;
            }
            match key {
                "metered" => kept.metered = Some(yes(value)?),
                "available" => {
                    let mut parts = value.splitn(3, ' ');
                    let version = parts.next()?.to_string();
                    let critical = match parts.next()? {
                        "critical" => true,
                        "normal" => false,
                        _ => return None,
                    };
                    kept.available = Some((version, critical, parts.next()?.to_string()));
                }
                "told" => {
                    let (name, version) = value.split_once(' ')?;
                    let phase = PHASES.iter().find(|p| p.0 == name)?.1;
                    kept.told = Some((phase, version.to_string()));
                }
                "drive" if kept.drives.len() < MAX_ENTRIES => kept.drives.push(value.to_string()),
                "request" if kept.recent.len() < MAX_ENTRIES => {
                    kept.recent.push(value.parse().ok()?);
                }
                _ => return None,
            }
        }
        Some(kept)
    }
}

fn yes(value: &str) -> Option<bool> {
    match value {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// The kept state with its file.
#[derive(Default)]
pub struct RunState {
    /// `None`: kept in memory only (no `--run-dir`).
    path: Option<PathBuf>,
    kept: Mutex<Kept>,
}

impl RunState {
    /// The state left in `dir` by the service's last run since the system started.
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("state");
        let kept = read_bounded(&path, MAX_BYTES)
            .ok()
            .flatten()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .and_then(|text| Kept::parse(&text))
            .unwrap_or_default();
        Self {
            path: Some(path),
            kept: Mutex::new(kept),
        }
    }

    /// The state now.
    pub fn get(&self) -> Kept {
        lock(&self.kept).clone()
    }

    /// Changes the state; the file is written only when something is different.
    pub fn change<R>(&self, edit: impl FnOnce(&mut Kept) -> R) -> R {
        let mut kept = lock(&self.kept);
        let before = kept.clone();
        let result = edit(&mut kept);
        if *kept != before {
            if let Some(path) = &self.path {
                let _ = write_atomic(path, kept.text().as_bytes());
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Kept {
        Kept {
            metered: Some(false),
            available: Some(("1.2.3".into(), true, "update.notes.1 2".into())),
            told: Some((Phase::RebootRequired, "1.2.3".into())),
            drives: vec!["usb-1".into(), "Stick = blau".into()],
            recent: vec![7, 9],
        }
    }

    #[test]
    fn a_new_run_knows_what_the_last_one_knew() {
        let dir = tempfile::tempdir().unwrap();
        let state = RunState::open(dir.path());
        assert_eq!(state.get(), Kept::default());
        state.change(|k| *k = full());
        assert_eq!(RunState::open(dir.path()).get(), full());
        // nothing different: nothing written
        std::fs::remove_file(dir.path().join("state")).unwrap();
        state.change(|k| k.metered = Some(false));
        assert!(!dir.path().join("state").exists());
    }

    #[test]
    fn what_is_not_understood_counts_as_nothing_known() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("state");
        let good = full().text();
        assert_eq!(Kept::parse(&good), Some(full()));
        for bad in [
            String::new(),
            good.replace(HEADER, "ultar-update-run 2"),
            format!("{good}metered=maybe\n"),
            format!("{good}strange=1\n"),
            format!("{good}request=-1\n"),
            format!("{good}told=other 1.0.0\n"),
            format!("{good}no separator\n"),
        ] {
            std::fs::write(&file, &bad).unwrap();
            assert_eq!(RunState::open(dir.path()).get(), Kept::default(), "{bad}");
        }
        std::fs::write(&file, [0xff; 10]).unwrap();
        assert_eq!(RunState::open(dir.path()).get(), Kept::default());
        std::fs::write(&file, vec![b'x'; 70_000]).unwrap();
        assert_eq!(RunState::open(dir.path()).get(), Kept::default());
    }

    #[test]
    fn a_name_with_a_line_end_adds_no_line() {
        let mut kept = full();
        kept.drives = vec!["a\nmetered=no".into(), "b".into()];
        let read = Kept::parse(&kept.text()).unwrap();
        assert_eq!(read.drives, ["b"]);
    }
}
