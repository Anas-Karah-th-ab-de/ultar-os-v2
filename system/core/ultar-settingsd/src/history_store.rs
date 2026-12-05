//! The change history on disk: one file in the settings directory, written atomically (a
//! power loss leaves the old or the new history, never a mix), checked when read (magic,
//! length, CRC); a damaged file is set aside and the history starts empty.

use crate::history::History;
use crate::store::{crc32, write_atomic, MAX_FILE_BYTES};
use std::io;
use std::path::Path;
use ultar_bus::messages::settings_history::HistoryEntry;

/// Name of the file in the settings directory.
pub const FILE: &str = "history.bin";
/// First bytes of the file (format 1).
const MAGIC: [u8; 8] = *b"UHIST\x00\x00\x01";

/// The bytes of `history`: magic, CRC-32 of the rest, the entries.
pub fn encode(history: &History) -> io::Result<Vec<u8>> {
    let body = ultar_bus::encode(&history.entries()).map_err(io::Error::other)?;
    let mut bytes = Vec::with_capacity(MAGIC.len() + 4 + body.len());
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&crc32(&body).to_le_bytes());
    bytes.extend_from_slice(&body);
    Ok(bytes)
}

/// The history in `bytes`, `None` when they are not one.
pub fn decode(bytes: &[u8]) -> Option<History> {
    let rest = bytes.strip_prefix(&MAGIC)?;
    let (crc, body) = rest.split_first_chunk::<4>()?;
    if u32::from_le_bytes(*crc) != crc32(body) {
        return None;
    }
    let entries: Vec<HistoryEntry> = ultar_bus::decode(body).ok()?;
    Some(History::from_entries(entries))
}

/// Writes `history` into `dir` (atomically).
pub fn save(dir: &Path, history: &History) -> io::Result<()> {
    write_atomic(dir, FILE, &encode(history)?)
}

/// Reads the history from `dir`: empty when there is none; a damaged file is renamed aside
/// (`history.bin.damaged`) so it is not lost and not read again.
pub fn load(dir: &Path) -> History {
    let path = dir.join(FILE);
    let bytes = match std::fs::metadata(&path) {
        Ok(meta) if meta.len() <= MAX_FILE_BYTES => std::fs::read(&path).ok(),
        Ok(_) => None,
        Err(_) => return History::default(),
    };
    match bytes.as_deref().and_then(decode) {
        Some(history) => history,
        None => {
            let _ = std::fs::rename(&path, dir.join(format!("{FILE}.damaged")));
            History::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Value;

    fn dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("settingsd-hist-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_history_survives_a_restart_and_a_damaged_file_is_set_aside() {
        let dir = dir("save");
        assert!(load(&dir).is_empty(), "no file: empty");
        let mut history = History::default();
        history.record(
            7,
            "appearance.theme",
            Value::text("dark"),
            Value::text("light"),
            "app.settings",
        );
        save(&dir, &history).unwrap();
        let again = load(&dir);
        assert_eq!(again.entries(), history.entries());
        let mut bytes = std::fs::read(dir.join(FILE)).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        std::fs::write(dir.join(FILE), &bytes).unwrap();
        assert!(load(&dir).is_empty(), "damaged: starts empty");
        assert!(
            dir.join(format!("{FILE}.damaged")).exists(),
            "and is kept aside"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
