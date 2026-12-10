//! The printers the person added: one checked state file of the device (`printers.state`,
//! svckit store: 0600, atomic, CRC-checked). A damaged file counts as no printers and is kept
//! until the next change replaces it.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ultar_bus::messages::print::{Printer, MAX_PRINTERS};
use ultar_svckit::store;

/// The kept printers.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Book {
    /// The number the next printer gets.
    pub next: u32,
    /// In the order they were added.
    pub printers: Vec<Printer>,
}

impl Book {
    /// The book of `dir` (empty when there is none or it is damaged).
    pub fn load(dir: &Path) -> Book {
        store::load::<Book>(&file(dir)).unwrap_or_default()
    }

    /// Writes the book into `dir`.
    pub fn save(&self, dir: &Path) -> bool {
        store::save(&file(dir), self).is_ok()
    }

    /// The printer `id`.
    pub fn get(&self, id: u32) -> Option<&Printer> {
        self.printers.iter().find(|p| p.id == id)
    }

    /// Adds `printer` (a new number) or, when its address is known, renews that one;
    /// `None` when [`MAX_PRINTERS`] are kept.
    pub fn add(&mut self, mut printer: Printer) -> Option<Printer> {
        if let Some(old) = self
            .printers
            .iter_mut()
            .find(|p| p.address == printer.address)
        {
            printer.id = old.id;
            *old = printer.clone();
            return Some(printer);
        }
        if self.printers.len() >= MAX_PRINTERS {
            return None;
        }
        self.next = self.next.max(1);
        printer.id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        self.printers.push(printer.clone());
        Some(printer)
    }

    /// Forgets the printer `id`; whether it was there.
    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.printers.len();
        self.printers.retain(|p| p.id != id);
        self.printers.len() != before
    }
}

fn file(dir: &Path) -> PathBuf {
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
        assert_eq!(book.add(printer("ipp://a:631/ipp/print")).unwrap().id, 1);
        assert_eq!(book.add(printer("ipp://b:631/ipp/print")).unwrap().id, 2);
        let mut renamed = printer("ipp://a:631/ipp/print");
        renamed.name = "Büro".into();
        assert_eq!(
            book.add(renamed).unwrap().id,
            1,
            "same address, same number"
        );
        assert_eq!(book.printers.len(), 2);
        for i in 2..MAX_PRINTERS {
            assert!(book
                .add(printer(&format!("ipp://h{i}:631/ipp/print")))
                .is_some());
        }
        assert!(book.add(printer("ipp://full:631/ipp/print")).is_none());
        assert!(book.save(&dir));
        let back = Book::load(&dir);
        assert_eq!(back, book);
        assert_eq!(back.get(1).unwrap().name, "Büro");
        let mut back = back;
        assert!(back.remove(1) && !back.remove(1));
        assert_eq!(
            back.add(printer("ipp://new:631/ipp/print")).unwrap().id,
            17,
            "numbers are not reused"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
