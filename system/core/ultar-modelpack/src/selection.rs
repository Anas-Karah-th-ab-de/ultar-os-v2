//! The choice of the installer for the assistant (ADR adr-modellpakete §7, OFFEN-PLAN 5.14c):
//! the `[models]` table of `/data/ultar/install/selection.toml` – which pack, where it comes
//! from (`stick`, `net`, `later`) and whether voice control "Hey KM" is on. The first start
//! writes the file as root; the model-pack service and voice control read it once.
//!
//! The file is trusted only when it belongs to the expected owner (root) and nobody else may
//! write it: a file another program could have changed is ignored. Whatever it names, a pack is
//! still only installed when a trusted key signed its manifest.

use serde::Deserialize;
use std::path::Path;

/// Where the installer's choice lies.
pub const SELECTION: &str = "/data/ultar/install/selection.toml";
/// Longest file read (the record is a few lines).
const MAX_BYTES: u64 = 16 * 1024;

/// Where the model comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// The installation stick (`ultar-models/`), no network.
    Stick,
    /// The Ultar server.
    Net,
    /// Later, in Settings › Assistant.
    Later,
}

/// The `[models]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Choice {
    /// The pack id (empty: none chosen).
    #[serde(default)]
    pub pack: String,
    /// Where it comes from.
    pub source: Source,
    /// Voice control "Hey KM".
    #[serde(default)]
    pub voice: bool,
}

#[derive(Deserialize)]
struct File {
    models: Option<Choice>,
}

/// The choice in `text` (`None`: no `[models]` table, or the file is not the record).
pub fn parse(text: &str) -> Option<Choice> {
    let file: File = toml::from_str(text).ok()?;
    let choice = file.models?;
    let plain = choice.pack.len() <= 128
        && choice
            .pack
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
    plain.then_some(choice)
}

/// The choice in the file at `path` when it belongs to `owner` and only the owner may write it
/// (`None` otherwise, and when it is missing, too long or has no `[models]`).
pub fn read(path: &Path, owner: u32) -> Option<Choice> {
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.uid() != owner || meta.mode() & 0o022 != 0 {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_BYTES).read_to_string(&mut text).ok()?;
    parse(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORD: &str = "format = 1\npending = true\ncomponents = [\"assistant\"]\n\n[models]\npack = \"qwen-standard\"\nsource = \"stick\"\nvoice = true\n";

    #[test]
    fn the_models_table_is_read() {
        let c = parse(RECORD).unwrap();
        assert_eq!(c.pack, "qwen-standard");
        assert_eq!(c.source, Source::Stick);
        assert!(c.voice);
        assert_eq!(parse("format = 1\n"), None, "no table");
        assert_eq!(
            parse("[models]\nsource = \"ftp\"\n"),
            None,
            "unknown source"
        );
        assert_eq!(parse("[models]\npack = \"../x\"\nsource = \"net\"\n"), None);
    }

    #[test]
    fn only_a_file_of_the_owner_that_nobody_else_may_write_is_trusted() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("selection.toml");
        std::fs::write(&path, RECORD).unwrap();
        let me = std::fs::metadata(&path).unwrap().uid();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read(&path, me).is_some());
        assert_eq!(read(&path, me.wrapping_add(1)), None, "another owner");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(read(&path, me), None, "others may write it");
        assert_eq!(read(&dir.path().join("none"), me), None);
    }
}
