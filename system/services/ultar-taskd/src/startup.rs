//! How each service is started, from its file (`/etc/ultar/services/<name>.toml`, read-only
//! in the verified system): with the system, or when something needs it (`manual = true`,
//! woken by a call or a topic). The task manager shows it; changing it would mean changing
//! the signed system and is not offered.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use ultar_bus::messages::tasks::{Start, MAX_SERVICES};

/// Longest service file read.
const MAX_FILE: u64 = 64 * 1024;

/// How the service of `text` (a service file) is started.
pub fn start_of(text: &str) -> Start {
    match text.parse::<toml::Table>() {
        Ok(table) => match table.get("manual").and_then(toml::Value::as_bool) {
            Some(true) => Start::OnDemand,
            _ => Start::Boot,
        },
        Err(_) => Start::Unknown,
    }
}

/// How every service in `dir` is started, by name (at most [`MAX_SERVICES`]).
pub fn read_dir(dir: &Path) -> BTreeMap<String, Start> {
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".toml"))
        else {
            continue;
        };
        if out.len() >= MAX_SERVICES {
            break;
        }
        let mut text = String::new();
        let read = std::fs::File::open(&path)
            .and_then(|f| f.take(MAX_FILE).read_to_string(&mut text))
            .is_ok();
        let start = if read {
            start_of(&text)
        } else {
            Start::Unknown
        };
        out.insert(name.to_owned(), start);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_or_on_demand() {
        assert_eq!(start_of("exec = \"/x\"\nmanual = true\n"), Start::OnDemand);
        assert_eq!(start_of("exec = \"/x\"\n"), Start::Boot);
        assert_eq!(start_of("exec = \"/x\"\nmanual = false\n"), Start::Boot);
        assert_eq!(start_of("this is = = not toml"), Start::Unknown);
    }

    /// The shipped service files: the calendar starts on demand, the bus with the system.
    #[test]
    fn the_shipped_files() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/services");
        let all = read_dir(&dir);
        assert_eq!(all.get("calendard"), Some(&Start::OnDemand));
        assert_eq!(all.get("bus"), Some(&Start::Boot));
        assert_eq!(all.get("taskd"), Some(&Start::OnDemand));
        assert!(read_dir(&dir.join("none")).is_empty());
    }
}
