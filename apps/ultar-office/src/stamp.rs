//! Änderung von außen erkennen. Ein Bearbeiter (Text, Tabelle, Editor) merkt sich beim Öffnen
//! und nach jedem eigenen Speichern, wie seine Datei aussah – Änderungszeit und Größe –, und
//! vergleicht vor dem nächsten Speichern. Hat inzwischen ein anderes Programm die Datei
//! geschrieben, fragt er die Person („Überschreiben / Als Kopie speichern / Abbrechen“), statt
//! still zu überschreiben.
//!
//! Gleiche Größe in derselben Zeitmarke (zwei Schreibvorgänge im selben Takt der Uhr, oder ein
//! Programm, das die Zeit zurückstellt) fällt an Zeit und Größe nicht auf. Dafür trägt der
//! Vermerk eine Prüfsumme des Inhalts; sie wird nur gerechnet, wenn der Vermerk genommen wird.
//!
//! Eine offen übergebene Datei (Systemauswahl, ohne Pfad) wird über ihren Deskriptor
//! verglichen; ersetzt ein anderes Programm sie durch eine neue Datei gleichen Namens oder löscht
//! sie, hat die offene Datei keinen Namen mehr – auch das gilt als Änderung.

use std::fs::{File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Größte Datei, deren Inhalt in den Vermerk eingeht; darüber zählen nur Zeit und Größe.
const MAX_SUM: u64 = 256 * 1024 * 1024;

/// Wie eine Datei zuletzt aussah.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// Letzte Änderung (`None`, wo das Dateisystem keine nennt).
    modified: Option<SystemTime>,
    /// Größe in Bytes.
    len: u64,
    /// Die offene Datei hat keinen Namen mehr (ersetzt oder gelöscht).
    unlinked: bool,
    /// Prüfsumme des Inhalts (`None`: nicht lesbar oder größer als [`MAX_SUM`]).
    sum: Option<u64>,
}

impl Stamp {
    /// Die Datei unter `path`; `None`, wenn dort keine ist.
    pub fn of_path(path: &Path) -> Option<Stamp> {
        let meta = std::fs::metadata(path).ok()?;
        // nur eine gewöhnliche Datei wird gelesen (ein FIFO hielte den Bearbeiter an)
        let file = meta.is_file().then(|| File::open(path).ok()).flatten();
        let sum = file.and_then(|f| sum_of(f, meta.len()));
        Some(Stamp::of(&meta, sum))
    }

    /// Die offene Datei `file`.
    pub fn of_file(file: &File) -> Option<Stamp> {
        let meta = file.metadata().ok()?;
        let sum = meta.is_file().then(|| sum_at(file, meta.len())).flatten();
        Some(Stamp::of(&meta, sum))
    }

    fn of(m: &Metadata, sum: Option<u64>) -> Stamp {
        Stamp {
            modified: m.modified().ok(),
            len: m.len(),
            unlinked: links(m) == 0,
            sum,
        }
    }
}

/// Prüfsumme (FNV-1a über 8-Byte-Worte) von allem, was `file` hergibt.
fn sum_of(file: impl Read, len: u64) -> Option<u64> {
    if len > MAX_SUM {
        return None;
    }
    let mut file = file.take(MAX_SUM);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        // volle Puffer: die Worte liegen immer an derselben Stelle, gleich wie read stückelt
        let mut n = 0;
        while n < buf.len() {
            match file.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(got) => n += got,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
        }
        for word in buf[..n].chunks(8) {
            let mut w = [0u8; 8];
            w[..word.len()].copy_from_slice(word);
            h = (h ^ u64::from_le_bytes(w)).wrapping_mul(0x0000_0100_0000_01b3);
            h ^= h >> 32;
        }
        if n < buf.len() {
            return Some(h);
        }
    }
}

/// [`sum_of`] der offenen Datei von vorn, ohne ihre Lesestelle zu bewegen.
#[cfg(unix)]
fn sum_at(file: &File, len: u64) -> Option<u64> {
    struct At<'a>(&'a File, u64);
    impl Read for At<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = std::os::unix::fs::FileExt::read_at(self.0, buf, self.1)?;
            self.1 += n as u64;
            Ok(n)
        }
    }
    sum_of(At(file, 0), len)
}

#[cfg(not(unix))]
fn sum_at(_: &File, _: u64) -> Option<u64> {
    None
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
/// verschwundene Datei legt das Speichern neu an oder meldet, warum es nicht geht). Der Inhalt
/// zählt nur, wenn er beide Male lesbar war.
pub fn changed(known: Option<Stamp>, now: Option<Stamp>) -> bool {
    let (Some(k), Some(n)) = (known, now) else {
        return false;
    };
    let same = Stamp { sum: None, ..k } == Stamp { sum: None, ..n };
    !same || matches!((k.sum, n.sum), (Some(a), Some(b)) if a != b)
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
    fn the_same_size_in_the_same_time_mark_is_noticed_by_the_content() {
        let d = dir("sum");
        let p = d.join("a.txt");
        std::fs::write(&p, "eins").unwrap();
        let open = File::open(&p).unwrap();
        let (by_path, by_file) = (Stamp::of_path(&p), Stamp::of_file(&open));
        let time = std::fs::metadata(&p).unwrap().modified().unwrap();
        // another program writes as many bytes; the time of change ends up the same
        std::fs::write(&p, "zwei").unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(time).unwrap();
        let now = std::fs::metadata(&p).unwrap();
        assert_eq!((now.modified().unwrap(), now.len()), (time, 4));
        assert!(changed(by_path, Stamp::of_path(&p)));
        assert!(changed(by_file, Stamp::of_file(&open)));
        // the same content again: nothing to ask about
        std::fs::write(&p, "eins").unwrap();
        f.set_modified(time).unwrap();
        assert!(!changed(by_path, Stamp::of_path(&p)));
        assert!(!changed(by_file, Stamp::of_file(&open)));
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
