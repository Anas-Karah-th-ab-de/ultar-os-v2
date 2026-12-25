//! The book of a production line: one line per device, each carrying the digest of everything
//! before it, so no entry can be changed or taken out unnoticed. A number is written here, on the
//! disk, before a certificate with it exists; a device that comes twice gets its old number.

use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use ultar_ident::maker::{Certificate, Key, Line};
use ultar_ident::SerialNumber;

const FILE: &str = "book.txt";

/// The book in a folder, held by one program at a time.
pub struct Book {
    folder: PathBuf,
    text: String,
    /// The devices in the order they were made.
    pub entries: Vec<Certificate>,
    _lock: File,
}

fn wrong(text: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Key> {
    ultar_signer::hex_decode(text)?.try_into().ok()
}

/// The digest of the book up to here and the new entry.
fn seal(before: &str, entry: &str) -> String {
    let mut h = Sha256::new();
    h.update(before.as_bytes());
    h.update(entry.as_bytes());
    hex(&h.finalize())
}

fn entry(line: &str) -> Option<(Certificate, &str)> {
    let (entry, _) = line.rsplit_once(' ')?;
    let mut words = entry.split(' ');
    let found = Certificate {
        serial: SerialNumber::parse(words.next()?)?,
        key: unhex(words.next()?)?,
        made: words.next()?.parse().ok()?,
    };
    words.next().is_none().then_some((found, entry))
}

impl Book {
    /// Opens the book in `folder` (made when it is missing) and checks every entry.
    pub fn open(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(folder.join("lock"))?;
        lock.lock()?;
        let text = match fs::read_to_string(folder.join(FILE)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            other => other?,
        };
        let mut book = Self {
            folder: folder.to_owned(),
            text: String::new(),
            entries: Vec::new(),
            _lock: lock,
        };
        for (n, line) in text.split_inclusive('\n').enumerate() {
            let n = n + 1;
            let (found, entry) = line
                .strip_suffix('\n')
                .and_then(entry)
                .ok_or_else(|| wrong(format!("{FILE}, line {n}: not an entry")))?;
            if line.trim_end() != format!("{entry} {}", seal(&book.text, entry)) {
                return Err(wrong(format!("{FILE}, line {n}: changed, or one before")));
            }
            if let Some(e) = book.twice(&found) {
                return Err(wrong(format!("{FILE}, line {n}: {} twice", e.serial)));
            }
            book.text.push_str(line);
            book.entries.push(found);
        }
        Ok(book)
    }

    /// An entry with the number or the key of `new`.
    fn twice(&self, new: &Certificate) -> Option<&Certificate> {
        let (model, number) = (new.serial.model(), new.serial.number());
        self.entries.iter().find(|e| {
            let serial = &e.serial;
            e.key == new.key || serial.model() == model && serial.number() == number
        })
    }

    /// The device with this key.
    pub fn of(&self, key: &Key) -> Option<&Certificate> {
        self.entries.iter().find(|e| e.key == *key)
    }

    /// The next free number the line may give; `None`: it is used up.
    pub fn next(&self, line: &Line) -> Option<u32> {
        let (from, until) = line.numbers;
        let used = self.entries.iter().map(|e| &e.serial);
        let last = used
            .filter(|s| s.model() == line.model && (from..=until).contains(&s.number()))
            .map(SerialNumber::number)
            .max();
        let next = last.map_or(Some(from), |n| n.checked_add(1))?;
        (next <= until).then_some(next)
    }

    /// Writes a device in; on the disk when this returns.
    pub fn add(&mut self, new: Certificate) -> io::Result<()> {
        if let Some(e) = self.twice(&new) {
            return Err(wrong(format!("{} is there already", e.serial)));
        }
        let entry = format!("{} {} {}", new.serial, hex(&new.key), new.made);
        let line = format!("{entry} {}\n", seal(&self.text, &entry));
        let path = self.folder.join(FILE);
        let mut file = OpenOptions::new().append(true).create(true).open(path)?;
        file.write_all(line.as_bytes())?;
        file.sync_all()?;
        File::open(&self.folder)?.sync_all()?;
        self.text.push_str(&line);
        self.entries.push(new);
        Ok(())
    }

    /// Where the certificate of a device is kept.
    pub fn certificate(&self, serial: &SerialNumber) -> PathBuf {
        self.folder.join(format!("{serial}.km"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(number: u32, key: u8) -> Certificate {
        Certificate {
            serial: SerialNumber::new("KM1", "A0", number).unwrap(),
            key: [key; 32],
            made: 5,
        }
    }

    fn line(from: u32, until: u32) -> Line {
        Line {
            key: [0; 32],
            model: "KM1".into(),
            numbers: (from, until),
            time: (0, 9),
        }
    }

    #[test]
    fn numbers_follow_each_other_within_the_line() {
        let dir = tempfile::tempdir().unwrap();
        let mut book = Book::open(dir.path()).unwrap();
        assert_eq!(book.next(&line(10, 11)), Some(10));
        book.add(device(10, 1)).unwrap();
        assert_eq!(book.next(&line(10, 11)), Some(11));
        assert_eq!(book.next(&line(20, 29)), Some(20));
        book.add(device(11, 2)).unwrap();
        assert_eq!(book.next(&line(10, 11)), None);
        drop(book);
        let book = Book::open(dir.path()).unwrap();
        assert_eq!(book.entries, [device(10, 1), device(11, 2)]);
        assert_eq!(book.of(&[2; 32]), Some(&device(11, 2)));
        assert_eq!(book.of(&[3; 32]), None);
    }

    #[test]
    fn neither_a_number_nor_a_device_twice() {
        let dir = tempfile::tempdir().unwrap();
        let mut book = Book::open(dir.path()).unwrap();
        book.add(device(10, 1)).unwrap();
        assert!(book.add(device(10, 2)).is_err());
        assert!(book.add(device(11, 1)).is_err());
        assert_eq!(book.entries.len(), 1);
    }

    #[test]
    fn a_changed_book_is_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        let mut book = Book::open(dir.path()).unwrap();
        (1..=3).for_each(|n| book.add(device(n.into(), n)).unwrap());
        drop(book);
        let path = dir.path().join(FILE);
        let good = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = good.lines().collect();
        for bad in [
            good.replacen("000002", "000009", 1),
            format!("{}\n{}\n", lines[0], lines[2]),
            format!("{}\n{}\n{}\n", lines[1], lines[0], lines[2]),
            good.trim_end().to_owned(),
            format!("{good}{}\n", lines[2]),
        ] {
            fs::write(&path, &bad).unwrap();
            assert!(Book::open(dir.path()).is_err(), "{bad}");
        }
        fs::write(&path, &good).unwrap();
        assert_eq!(Book::open(dir.path()).unwrap().entries.len(), 3);
    }
}
