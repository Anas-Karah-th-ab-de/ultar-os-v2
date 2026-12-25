//! The printers the person added: one checked state file of the device (`printers2.state`,
//! svckit store: 0600, atomic, CRC-checked), each with the key it is known by when the way to
//! it is encrypted ([`crate::tls`]). A damaged file counts as no printers and is kept until the
//! next change replaces it. Printers kept before 24.12.2026 (no keys, less said about each) are
//! read once more and stay.

use crate::address::{self, Target, HTTPS_PORT, IPP_PORT};
use crate::tls::Key;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ultar_bus::messages::print::{Format, Printer, MAX_PRINTERS};
use ultar_svckit::store;

/// A kept printer.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// What the apps see of it.
    pub printer: Printer,
    /// The key it is known by (`None`: it cannot encrypt).
    pub key: Option<Key>,
}

/// The kept printers.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Book {
    /// The number the next printer gets.
    pub next: u32,
    /// In the order they were added.
    pub entries: Vec<Entry>,
}

/// A printer as it was kept before 24.12.2026.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct OldPrinter {
    id: u32,
    name: String,
    address: String,
    formats: Vec<Format>,
    color: bool,
    duplex: bool,
    resolutions: Vec<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct OldBook {
    next: u32,
    printers: Vec<OldPrinter>,
}

impl From<OldBook> for Book {
    fn from(old: OldBook) -> Book {
        let entry = |p: OldPrinter| Entry {
            printer: Printer {
                id: p.id,
                name: p.name,
                address: p.address,
                formats: p.formats,
                color: p.color,
                duplex: p.duplex,
                resolutions: p.resolutions,
                ..Printer::default()
            },
            key: None,
        };
        Book {
            next: old.next,
            entries: old.printers.into_iter().map(entry).collect(),
        }
    }
}

/// The printer used last (`None`: none yet).
pub fn last(dir: &Path) -> Option<u32> {
    store::load(&last_file(dir)).ok()
}

/// Notes that the printer `id` took a job.
pub fn used(dir: &Path, id: u32) {
    // not kept: the next dialog starts with the first printer
    let _ = store::save(&last_file(dir), &id);
}

fn last_file(dir: &Path) -> PathBuf {
    dir.join("last.state")
}

impl Book {
    /// The book of `dir` (empty when there is none or it is damaged).
    pub fn load(dir: &Path) -> Book {
        store::load::<Book>(&file(dir)).unwrap_or_else(|_| {
            let old = store::load::<OldBook>(&old_file(dir));
            old.map(Book::from).unwrap_or_default()
        })
    }

    /// Writes the book into `dir`.
    pub fn save(&self, dir: &Path) -> bool {
        let saved = store::save(&file(dir), self).is_ok();
        if saved {
            let _ = std::fs::remove_file(old_file(dir));
        }
        saved
    }

    /// The printers as the apps see them.
    pub fn printers(&self) -> Vec<Printer> {
        self.entries.iter().map(|e| e.printer.clone()).collect()
    }

    /// The printer `id`.
    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|e| e.printer.id == id)
    }

    /// The kept printer at `target`, however it is reached.
    pub fn known(&self, target: &Target) -> Option<&Entry> {
        let there = place(&target.uri());
        let mut entries = self.entries.iter();
        entries.find(|e| place(&e.printer.address) == there)
    }

    /// Adds `printer`, known by `key` (a new number), or, when it is known – the same host and
    /// path, whether encrypted or not –, renews that one; `None` when [`MAX_PRINTERS`] are
    /// kept.
    pub fn add(&mut self, mut printer: Printer, key: Option<Key>) -> Option<Printer> {
        let same = |e: &Entry| place(&e.printer.address) == place(&printer.address);
        if let Some(old) = self.entries.iter_mut().find(|e| same(e)) {
            printer.id = old.printer.id;
            *old = Entry {
                printer: printer.clone(),
                key,
            };
            return Some(printer);
        }
        if self.entries.len() >= MAX_PRINTERS {
            return None;
        }
        self.next = self.next.max(1);
        printer.id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        self.entries.push(Entry {
            printer: printer.clone(),
            key,
        });
        Some(printer)
    }

    /// The person accepted `key` as the new one of printer `id`; whether it was there.
    pub fn trust(&mut self, id: u32, key: Key) -> bool {
        let entry = self.entries.iter_mut().find(|e| e.printer.id == id);
        entry.map(|e| e.key = Some(key)).is_some()
    }

    /// Forgets the printer `id`; whether it was there.
    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.printer.id != id);
        self.entries.len() != before
    }
}

/// An address without what says how it is reached: a printer that was added before it could
/// encrypt is the same one afterwards, also when it encrypts at another port.
fn place(address: &str) -> (String, String) {
    let Some(target) = address::parse(address) else {
        return (address.to_owned(), String::new());
    };
    let host = if [IPP_PORT, HTTPS_PORT].contains(&target.port) {
        target.host
    } else {
        target.authority()
    };
    (host, target.path)
}

fn file(dir: &Path) -> PathBuf {
    dir.join("printers2.state")
}

fn old_file(dir: &Path) -> PathBuf {
    dir.join("printers.state")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printer(address: &str) -> Printer {
        Printer {
            address: address.into(),
            ..Printer::default()
        }
    }

    #[test]
    fn printers_are_numbered_renewed_bounded_and_kept() {
        let dir = std::env::temp_dir().join(format!("printd-book-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut book = Book::load(&dir);
        assert_eq!(
            book.add(printer("ipp://a:631/ipp/print"), None).unwrap().id,
            1
        );
        assert_eq!(
            book.add(printer("ipp://b:631/ipp/print"), None).unwrap().id,
            2
        );
        let mut renamed = printer("ipp://a:631/ipp/print");
        renamed.name = "Büro".into();
        assert_eq!(
            book.add(renamed, None).unwrap().id,
            1,
            "same address, same number"
        );
        assert_eq!(book.printers().len(), 2);
        for i in 2..MAX_PRINTERS {
            assert!(book
                .add(printer(&format!("ipp://h{i}:631/ipp/print")), None)
                .is_some());
        }
        assert!(book
            .add(printer("ipp://full:631/ipp/print"), None)
            .is_none());
        assert!(book.save(&dir));
        let back = Book::load(&dir);
        assert_eq!(back, book);
        assert_eq!(back.get(1).unwrap().printer.name, "Büro");
        let mut back = back;
        assert!(back.remove(1) && !back.remove(1));
        assert_eq!(
            back.add(printer("ipp://new:631/ipp/print"), None)
                .unwrap()
                .id,
            17,
            "numbers are not reused"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_printer_that_encrypts_now_is_the_same_one_and_keeps_its_key() {
        let mut book = Book::default();
        book.add(printer("ipp://a:631/ipp/print"), None);
        let key = Some([7; 32]);
        let again = book.add(printer("ipps://a:443/ipp/print"), key).unwrap();
        assert_eq!((again.id, book.entries.len()), (1, 1));
        assert_eq!(book.get(1).unwrap().key, key);
        assert!(book.trust(1, [8; 32]) && !book.trust(2, [8; 32]));
        assert_eq!(book.get(1).unwrap().key, Some([8; 32]));
        // two test printers at one address, another path: others
        assert_eq!(
            book.add(printer("ipp://a:8631/ipp/print"), None)
                .unwrap()
                .id,
            2
        );
        assert_eq!(book.add(printer("ipp://a:631/ipp/2"), None).unwrap().id, 3);
    }

    #[test]
    fn printers_kept_before_there_were_keys_stay() {
        let dir = std::env::temp_dir().join(format!("printd-old-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = OldBook {
            next: 5,
            printers: vec![OldPrinter {
                id: 4,
                name: "Büro".into(),
                address: "ipp://192.168.1.20:631/ipp/print".into(),
                formats: vec![Format::Pdf],
                duplex: true,
                ..OldPrinter::default()
            }],
        };
        store::save(&old_file(&dir), &old).unwrap();
        let mut book = Book::load(&dir);
        let kept = book.get(4).unwrap();
        assert_eq!((kept.printer.name.as_str(), kept.key), ("Büro", None));
        assert!(kept.printer.duplex && !kept.printer.secure);
        book.add(printer("ipp://b:631/ipp/print"), None);
        assert!(book.save(&dir) && !old_file(&dir).exists());
        assert_eq!(Book::load(&dir), book);
        let _ = std::fs::remove_dir_all(dir);
    }
}
