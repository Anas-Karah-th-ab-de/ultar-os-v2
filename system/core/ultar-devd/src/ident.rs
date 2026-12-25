//! `devices.identity`: the device code, the KM serial number and the result of the hardware
//! anchor check (docs/archiv/DEVICE-IDENTITY.md §12). The boot step `ultar-ident publish` writes them
//! to [`ultar_ident::RUN_DIR`], the serial number only when the manufacturer's certificate holds.
//! Apps run in cells that see only `/usr`, so Settings and the phone ask this service. Who may ask
//! is decided by the bus policy alone (`devices.identity` for `app.settings` and `app.phone`); the
//! broker refuses every other caller.
//!
//! Only checked values leave the service: a missing, damaged, oversized or special file (a
//! FIFO would block the service) is "not available", never an error.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use ultar_bus::messages::devices::DeviceIdentityReply;
use ultar_ident::{DeviceCode, SerialNumber};

/// Most bytes read of one identity file (each holds one short line).
const MAX_FILE: u64 = 256;

/// The identity as published below `root` (`/` on the device, a prepared tree in tests).
pub fn read(root: &Path) -> DeviceIdentityReply {
    let under_root = |path: &str| root.join(path.trim_start_matches('/'));
    let run = under_root(ultar_ident::RUN_DIR);
    DeviceIdentityReply {
        code: read_line(&run.join(ultar_ident::CODE_FILE))
            .and_then(|t| DeviceCode::parse(&t))
            .map(|c| c.to_string()),
        serial: read_line(&run.join(ultar_ident::SERIAL_FILE))
            .and_then(|t| SerialNumber::parse(&t))
            .map(|s| s.to_string()),
        hardware_changed: read_line(&run.join(ultar_ident::ANCHOR_STATE_FILE))
            .is_some_and(|t| is_foreign(&t)),
    }
}

/// `true` when the anchor result (`foreign <kinds>`) says the system runs on other hardware.
fn is_foreign(anchor_state: &str) -> bool {
    anchor_state.split_whitespace().next() == Some("foreign")
}

/// The first line of a regular file of at most [`MAX_FILE`] bytes, trimmed; `None` otherwise.
fn read_line(path: &Path) -> Option<String> {
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_FILE {
        return None;
    }
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("ultar-devd-ident-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("run/ultar/ident")).unwrap();
            std::fs::create_dir_all(dir.join("etc/ultar")).unwrap();
            Self(dir)
        }

        fn write(&self, path: &str, text: &str) {
            std::fs::write(self.0.join(path.trim_start_matches('/')), text).unwrap();
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const CODE: &str = "/run/ultar/ident/code";
    const ANCHORS: &str = "/run/ultar/ident/anchors";
    const SERIAL: &str = "/run/ultar/ident/serial";

    fn sample_code() -> String {
        DeviceCode::of(&ultar_ident::Secret::from_bytes([7; 32])).to_string()
    }

    fn sample_serial() -> String {
        SerialNumber::new("KM1", "A0", 123).unwrap().to_string()
    }

    #[test]
    fn the_paths_are_those_of_ultar_ident() {
        let run = Path::new(ultar_ident::RUN_DIR);
        assert_eq!(run.join(ultar_ident::CODE_FILE), Path::new(CODE));
        assert_eq!(run.join(ultar_ident::ANCHOR_STATE_FILE), Path::new(ANCHORS));
        assert_eq!(run.join(ultar_ident::SERIAL_FILE), Path::new(SERIAL));
    }

    #[test]
    fn reads_the_checked_values() {
        let tree = Tree::new("all");
        tree.write(CODE, &format!("{}\n", sample_code().to_lowercase()));
        tree.write(SERIAL, &format!("{}\n", sample_serial()));
        tree.write(ANCHORS, "foreign mac,disk\n");
        assert_eq!(
            read(&tree.0),
            DeviceIdentityReply {
                code: Some(sample_code()),
                serial: Some(sample_serial()),
                hardware_changed: true,
            }
        );
    }

    #[test]
    fn missing_damaged_or_oversized_files_are_not_available() {
        let tree = Tree::new("none");
        assert_eq!(read(&tree.0), DeviceIdentityReply::default());
        tree.write(CODE, "UGK-0000-0000-0000-X");
        tree.write(SERIAL, "KM1-A0-000123-?");
        tree.write(ANCHORS, "part-changed disk");
        assert_eq!(read(&tree.0), DeviceIdentityReply::default());
        // a valid code followed by more than the limit is refused as a whole
        tree.write(CODE, &format!("{}\n{}", sample_code(), "x".repeat(300)));
        tree.write(ANCHORS, &format!("foreign {}", "mac,".repeat(80)));
        assert_eq!(read(&tree.0), DeviceIdentityReply::default());
    }

    #[test]
    fn only_regular_files_are_read() {
        let tree = Tree::new("special");
        std::fs::create_dir_all(tree.0.join(SERIAL.trim_start_matches('/'))).unwrap();
        assert_eq!(read(&tree.0).serial, None);
    }

    #[test]
    fn only_foreign_means_other_hardware() {
        for (state, changed) in [
            ("foreign mac,disk", true),
            ("foreign", true),
            ("same", false),
            ("new", false),
            ("part-changed disk", false),
            ("foreigner", false),
        ] {
            assert_eq!(is_foreign(state), changed, "{state}");
        }
    }
}
