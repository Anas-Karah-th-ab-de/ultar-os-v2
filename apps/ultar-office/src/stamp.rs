//! Änderung von außen erkennen. Ein Bearbeiter (Text, Tabelle, Editor) merkt sich beim Öffnen
//! und nach jedem eigenen Speichern, wie seine Datei aussah – Änderungszeit und Größe –, und
//! vergleicht vor dem nächsten Speichern. Hat inzwischen ein anderes Programm die Datei
//! geschrieben, fragt er die Person („Überschreiben / Als Kopie speichern / Abbrechen“), statt
//! still zu überschreiben.
//!
//! Eine offen übergebene Datei (Systemauswahl, ohne Pfad) wird über ihren Deskriptor
//! verglichen; ersetzt ein anderes Programm sie durch eine neue Datei gleichen Namens oder löscht
//! sie, hat die offene Datei keinen Namen mehr – auch das gilt als Änderung.

use std::fs::{File, Metadata};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Wie eine Datei zuletzt aussah.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// Letzte Änderung (`None`, wo das Dateisystem keine nennt).
    modified: Option<SystemTime>,
    /// Größe in Bytes.
    len: u64,
    /// Die offene Datei hat keinen Namen mehr (ersetzt oder gelöscht).
    unlinked: bool,
}

impl Stamp {
    /// Die Datei unter `path`; `None`, wenn dort keine ist.
    pub fn of_path(path: &Path) -> Option<Stamp> {
        std::fs::metadata(path).ok().map(|m| Stamp::of(&m))
    }

    /// Die offene Datei `file`.
    pub fn of_file(file: &File) -> Option<Stamp> {
        file.metadata().ok().map(|m| Stamp::of(&m))
    }

    fn of(m: &Metadata) -> Stamp {
        Stamp {
            modified: m.modified().ok(),
            len: m.len(),
            unlinked: links(m) == 0,
        }
    }
}

#[cfg(unix)]
fn links(m: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::nlink(m)
}

#[cfg(not(unix))]
fn links(_: &Metadata) -> u64 {
    1
}

/// `true`, wenn die Datei jetzt (`now`) anders aussieht als beim Öffnen oder letzten Speichern
/// (`known`). Ohne gemerkten Stand oder ohne Datei gibt es nichts zu vergleichen: `false` (eine
/// verschwundene Datei legt das Speichern neu an oder meldet, warum es nicht geht).
pub fn changed(known: Option<Stamp>, now: Option<Stamp>) -> bool {
    matches!((known, now), (Some(k), Some(n)) if k != n)
}

/// `name` mit der Nummer `n` vor der Endung: `bericht.docx` → `bericht (2).docx`.
pub fn copy_name(name: &str, n: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
        _ => format!("{name} ({n})"),
    }
}

/// Ein freier Name für eine Kopie neben `path`: `name (2).ext`, `name (3).ext` …; `None`, wenn
/// `path` keinen Namen hat oder alle Nummern bis 999 vergeben sind.
pub fn copy_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    (2..1000)
        .map(|n| path.with_file_name(copy_name(name, n)))
        .find(|p| !p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("ultar-office-stamp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_write_from_outside_changes_the_stamp_and_reading_does_not() {
        let d = dir("path");
        let p = d.join("a.txt");
        std::fs::write(&p, "eins").unwrap();
        let known = Stamp::of_path(&p);
        let _ = std::fs::read(&p).unwrap();
        assert!(
            !changed(known, Stamp::of_path(&p)),
            "reading changes nothing"
        );
        std::fs::write(&p, "zwei!").unwrap();
        assert!(changed(known, Stamp::of_path(&p)), "another size");
        // the same size, only a later time of change
        let known = Stamp::of_path(&p);
        let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        f.set_modified(later).unwrap();
        assert!(changed(known, Stamp::of_path(&p)), "another time");
        // nothing known, or the file gone: nothing to ask about
        assert!(!changed(None, Stamp::of_path(&p)));
        std::fs::remove_file(&p).unwrap();
        assert!(!changed(known, Stamp::of_path(&p)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_open_file_replaced_under_its_name_counts_as_changed() {
        let d = dir("file");
        let p = d.join("a.txt");
        std::fs::write(&p, "eins").unwrap();
        let open = File::open(&p).unwrap();
        let known = Stamp::of_file(&open);
        assert!(!changed(known, Stamp::of_file(&open)));
        // another program saves "atomically": a new file renamed over the old one
        std::fs::write(d.join("neu.txt"), "eins").unwrap();
        std::fs::rename(d.join("neu.txt"), &p).unwrap();
        assert!(changed(known, Stamp::of_file(&open)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_copy_gets_the_first_free_number() {
        assert_eq!(copy_name("bericht.docx", 2), "bericht (2).docx");
        assert_eq!(copy_name("ملاحظات.txt", 3), "ملاحظات (3).txt");
        assert_eq!(copy_name("Makefile", 2), "Makefile (2)");
        assert_eq!(copy_name(".profile", 2), ".profile (2)");
        let d = dir("copy");
        let p = d.join("a.csv");
        std::fs::write(&p, "1").unwrap();
        assert_eq!(copy_path(&p), Some(d.join("a (2).csv")));
        std::fs::write(d.join("a (2).csv"), "2").unwrap();
        assert_eq!(copy_path(&p), Some(d.join("a (3).csv")));
        let _ = std::fs::remove_dir_all(&d);
    }
}
