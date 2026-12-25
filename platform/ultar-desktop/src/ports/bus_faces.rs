//! What the service of the programs from other systems says about them (`foreign.list`), with
//! the pixels of their symbols: read only as the bounded raw file beside each picture
//! (`messages/foreign_symbol.rs`), never as the picture itself.

use super::bus::{BusPorts, CALL_TIMEOUT};
use crate::model::faces::{Face, Pixels};
use std::io::Read;
use std::path::Path;
use ultar_bus::messages::foreign::List;
use ultar_bus::messages::foreign_symbol::{decode, EXTENSION, MAX_BYTES};

/// The raw symbol beside the picture `icon`.
fn pixels(icon: &str) -> Option<Pixels> {
    let path = Path::new(icon).with_extension(EXTENSION);
    let whole = std::fs::symlink_metadata(&path).ok()?;
    if !whole.is_file() || whole.len() > MAX_BYTES as u64 {
        return None;
    }
    let mut file = std::fs::File::open(&path).ok()?.take(MAX_BYTES as u64);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    decode(&bytes).map(|(w, h, rgba)| (w, h, rgba.to_vec()))
}

impl BusPorts {
    /// The programs from other systems (none without their service).
    pub fn foreign_faces(&self) -> Vec<Face> {
        let Ok(reply) = self.client().call(&List {}, CALL_TIMEOUT) else {
            return Vec::new();
        };
        let faces = reply.apps.into_iter().map(|app| Face {
            pixels: pixels(&app.icon),
            id: app.id,
            name: app.name,
            names: app.names,
        });
        faces.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::foreign_symbol::encode;

    #[test]
    fn only_the_raw_symbol_is_read() {
        let dir = std::env::temp_dir().join(format!("udesk-faces-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let icon = dir.join("foreign.exe-x.png");
        std::fs::write(&icon, b"\x89PNG").unwrap();
        let icon = icon.to_str().unwrap();
        assert_eq!(pixels(icon), None, "a picture alone is not read");
        let raw = dir.join("foreign.exe-x.pix");
        std::fs::write(&raw, encode(1, 1, &[1, 2, 3, 4]).unwrap()).unwrap();
        assert_eq!(pixels(icon), Some((1, 1, vec![1, 2, 3, 4])));
        std::fs::write(&raw, vec![0; MAX_BYTES + 1]).unwrap();
        assert_eq!(pixels(icon), None);
        std::fs::remove_file(&raw).unwrap();
        std::os::unix::fs::symlink(icon, &raw).unwrap();
        assert_eq!(pixels(icon), None, "no link is followed");
        assert_eq!(pixels(""), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
