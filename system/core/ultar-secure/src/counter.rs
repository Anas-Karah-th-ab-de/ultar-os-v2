//! Zähler, der nur wächst, in zwei Dateien — die zuletzt gestartete Fassung (Rollback-Schutz).
//!
//! Dasselbe Dateiformat wie der monotone Speicher des Updaters (docs/archiv/SYSTEM-UPDATE.md §3):
//! `<Dezimalzahl> <sha256 hex der Dezimalzahl>\n` in `<name>.a` und `<name>.b`. Lesen nimmt die
//! größere gültige Kopie; eine beschädigte oder fehlende Kopie wird beim nächsten Schreiben
//! ersetzt. Beide vorhanden, aber beschädigt → Fehler (der Aufrufer hält an, statt 0 anzunehmen).
//!
//! GRENZE: Der Zähler liegt auf der Platte, nicht in einem TPM. Wer die Platte beschreiben kann,
//! kann beide Dateien löschen (dann gilt 0) oder mit einem kleineren Wert neu schreiben — die
//! Prüfsumme ist kein Geheimnis. Der Zähler hält also ein altes, echt signiertes Abbild nur
//! gegen Angreifer ohne Schreibzugriff auf diesen Speicher auf (docs/archiv/SECURITY-THREAT-MODEL.md).

use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 128;

/// Warum der Zähler nicht gelesen oder geschrieben werden kann.
#[derive(Debug)]
pub enum CounterError {
    /// Dateien vorhanden, aber keine gültige Kopie.
    Corrupt,
    Io(io::Error),
}

impl From<io::Error> for CounterError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Copy {
    Missing,
    Damaged,
    Valid(u64),
}

/// Ein Zähler in `<dir>/<name>.a` und `<dir>/<name>.b`.
#[derive(Debug, Clone)]
pub struct Counter {
    first: PathBuf,
    second: PathBuf,
}

fn encode(value: u64) -> String {
    let text = value.to_string();
    let digest = hex::encode(Sha256::digest(text.as_bytes()));
    format!("{text} {digest}\n")
}

fn decode(bytes: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(bytes).ok()?;
    let (number, _) = text.split_once(' ')?;
    let value: u64 = number.parse().ok()?;
    // Nur die eine kanonische Schreibweise gilt; "007" oder "+7" sind Schaden.
    (encode(value) == text).then_some(value)
}

/// Datei bis `max` Bytes lesen. None = fehlt; größer als `max` = InvalidData.
pub fn read_bounded(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(bytes))
}

fn read_copy(path: &Path) -> io::Result<Copy> {
    match read_bounded(path, MAX_FILE) {
        Ok(None) => Ok(Copy::Missing),
        Ok(Some(bytes)) => Ok(decode(&bytes).map_or(Copy::Damaged, Copy::Valid)),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Ok(Copy::Damaged),
        Err(e) => Err(e),
    }
}

/// Erst daneben schreiben und sichern, dann umbenennen: nie eine halbe Datei unter dem Namen.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent() {
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

impl Counter {
    /// Der Zähler `name` in `dir` (angelegt wird erst beim ersten Schreiben).
    pub fn new(dir: &Path, name: &str) -> Self {
        Self {
            first: dir.join(format!("{name}.a")),
            second: dir.join(format!("{name}.b")),
        }
    }

    /// Der gespeicherte Wert. 0, wenn keine Datei da ist (erster Start).
    pub fn get(&self) -> Result<u64, CounterError> {
        match (read_copy(&self.first)?, read_copy(&self.second)?) {
            (Copy::Valid(a), Copy::Valid(b)) => Ok(a.max(b)),
            (Copy::Valid(v), _) | (_, Copy::Valid(v)) => Ok(v),
            (Copy::Missing, Copy::Missing) => Ok(0),
            _ => Err(CounterError::Corrupt),
        }
    }

    /// Hebt den Wert auf `value`, wenn das mehr ist; senkt nie. Gibt den geltenden Wert zurück.
    /// Erst die eine, dann die andere Kopie: fällt dazwischen der Strom aus, gilt die neue.
    pub fn raise(&self, value: u64) -> Result<u64, CounterError> {
        let target = self.get()?.max(value);
        let text = encode(target);
        for path in [&self.first, &self.second] {
            if read_copy(path)? != Copy::Valid(target) {
                if let Some(dir) = path.parent() {
                    fs::create_dir_all(dir)?;
                }
                write_atomic(path, text.as_bytes())?;
            }
        }
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counter() -> (tempfile::TempDir, Counter) {
        let dir = tempfile::tempdir().unwrap();
        let counter = Counter::new(&dir.path().join("ultar"), "verity-rollback");
        (dir, counter)
    }

    #[test]
    fn starts_at_zero_and_only_grows() {
        let (_dir, c) = counter();
        assert_eq!(c.get().unwrap(), 0);
        assert_eq!(c.raise(5).unwrap(), 5);
        assert_eq!(c.raise(3).unwrap(), 5);
        assert_eq!(c.get().unwrap(), 5);
        assert_eq!(c.raise(u64::MAX).unwrap(), u64::MAX);
        assert_eq!(c.raise(1).unwrap(), u64::MAX);
    }

    #[test]
    fn one_damaged_or_missing_copy_is_tolerated_and_repaired() {
        for victim in 0..2 {
            let (_dir, c) = counter();
            c.raise(7).unwrap();
            let paths = [&c.first, &c.second];
            fs::write(paths[victim], b"9 not-a-digest\n").unwrap();
            assert_eq!(c.get().unwrap(), 7);
            fs::remove_file(paths[victim]).unwrap();
            assert_eq!(c.get().unwrap(), 7);
            assert_eq!(c.raise(7).unwrap(), 7);
            assert_eq!(fs::read(paths[victim]).unwrap(), encode(7).as_bytes());
        }
    }

    #[test]
    fn no_valid_copy_left_is_an_error_not_zero() {
        let (_dir, c) = counter();
        c.raise(7).unwrap();
        fs::write(&c.first, b"").unwrap();
        fs::write(&c.second, vec![b'1'; 500]).unwrap();
        assert!(matches!(c.get(), Err(CounterError::Corrupt)));
        assert!(matches!(c.raise(9), Err(CounterError::Corrupt)));
        fs::remove_file(&c.second).unwrap();
        assert!(matches!(c.get(), Err(CounterError::Corrupt)));
    }

    #[test]
    fn only_the_canonical_spelling_is_valid() {
        assert_eq!(decode(encode(42).as_bytes()), Some(42));
        let digest = hex::encode(Sha256::digest(b"042"));
        assert_eq!(decode(format!("042 {digest}\n").as_bytes()), None);
        assert_eq!(decode(encode(42).trim_end().as_bytes()), None);
        assert_eq!(decode(b"42\n"), None);
    }

    #[test]
    fn same_file_format_as_the_updater_store() {
        // sha256("5") — der Updater schreibt für den Wert 5 genau diese Zeile.
        assert_eq!(
            encode(5),
            "5 ef2d127de37b942baad06145e54b0c619a1f22327b2ebbcfbec78f5564afe39d\n"
        );
    }
}
