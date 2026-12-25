//! The journal of a test: every decision of the gate as one line of a file in the person's own
//! folder, written before anything goes out – a line that cannot be written is a no. It names
//! places and addresses, never a path, a content or a credential. The last lines are kept in
//! memory too, for the report.

use crate::run::Shared;
use crate::words;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::apptest::JournalLine;
use ultar_prueffreigabe::{Entry, Journal, Verdict};

/// Longest file: more than the most requests of one approval need.
const MAX_FILE: usize = 16 * 1024 * 1024;
/// Lines of the report.
const SHOWN: usize = 200;

/// The journal of the test that runs.
pub struct Kept {
    file: std::fs::File,
    written: usize,
    shared: Arc<Mutex<Shared>>,
}

impl Kept {
    /// A new journal at `path`; the one of the test before goes.
    pub fn create(path: &Path, shared: Arc<Mutex<Shared>>) -> std::io::Result<Self> {
        let _ = std::fs::remove_file(path);
        let mut file = std::fs::OpenOptions::new();
        let file = file.write(true).create_new(true).mode(0o600).open(path)?;
        Ok(Self {
            file,
            written: 0,
            shared,
        })
    }
}

/// The decision as the file names it.
fn word(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Allowed(addr) => format!("allowed {addr}"),
        Verdict::Redirected => "redirected".into(),
        Verdict::Stopped => "stopped".into(),
        Verdict::Refused(why) => format!("refused {why:?}"),
    }
}

impl Journal for Kept {
    fn write(&mut self, entry: &Entry) -> bool {
        let line = format!(
            "{}\t{}\t{}\n",
            entry.at_ms,
            entry.place,
            word(&entry.verdict)
        );
        if self.written + line.len() > MAX_FILE || self.file.write_all(line.as_bytes()).is_err() {
            return false;
        }
        self.written += line.len();
        let Ok(mut shared) = self.shared.lock() else {
            return false;
        };
        if shared.journal.len() >= SHOWN {
            shared.journal.pop_front();
        }
        shared.journal.push_back(JournalLine {
            at_ms: entry.at_ms,
            place: words::clean(&entry.place, 300),
            decision: words::decision(&entry.verdict),
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_prueffreigabe::Denied;

    #[test]
    fn every_decision_is_a_line_and_a_full_disk_is_a_no() {
        let shared: Arc<Mutex<Shared>> = Arc::default();
        let dir = std::env::temp_dir().join(format!("apptest-journal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("journal");
        std::fs::write(&path, "of the test before").unwrap();
        let mut kept = Kept::create(&path, shared.clone()).unwrap();
        for (at_ms, verdict) in [
            (0, Verdict::Allowed("10.0.0.1:80".parse().unwrap())),
            (7, Verdict::Refused(Denied::Port)),
        ] {
            assert!(kept.write(&Entry {
                at_ms,
                place: "shop.test:80".into(),
                verdict,
            }));
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text,
            "0\tshop.test:80\tallowed 10.0.0.1:80\n7\tshop.test:80\trefused Port\n"
        );
        assert_eq!(shared.lock().unwrap().journal.len(), 2);
        let full = std::fs::OpenOptions::new().write(true).open("/dev/full");
        kept.file = full.unwrap();
        let entry = Entry {
            at_ms: 9,
            place: String::new(),
            verdict: Verdict::Stopped,
        };
        assert!(!kept.write(&entry));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
