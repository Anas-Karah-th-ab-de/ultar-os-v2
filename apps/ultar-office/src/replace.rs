//! Eine Datei ganz oder gar nicht ersetzen: der neue Inhalt kommt in eine verborgene Datei
//! daneben, wird auf den Datenträger geschrieben und dann in einem Schritt umbenannt. Bricht
//! das Schreiben ab, bleibt die alte Datei, wie sie war.
//!
//! Umbenennen verlangt nur Rechte am Ordner. Ohne die Prüfung unten schriebe der Bearbeiter
//! deshalb über eine schreibgeschützte Datei hinweg, und ein ausführbares Skript verlöre beim
//! Speichern sein Ausführrecht. Beides wird hier verhindert.

use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Write};
use std::path::Path;

/// Schreibt `bytes` als neuen Inhalt von `path`; die Rechte einer vorhandenen Datei bleiben.
pub fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| Error::from(ErrorKind::InvalidInput))?;
    let old = match std::fs::metadata(path) {
        Ok(m) if m.permissions().readonly() => {
            return Err(Error::from(ErrorKind::PermissionDenied));
        }
        Ok(m) => {
            // darf diese Person die Datei selbst schreiben, nicht nur ihren Ordner?
            OpenOptions::new().write(true).open(path)?;
            Some(m.permissions())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let part = path.with_file_name(format!(".{}.part", name.to_string_lossy()));
    let done = File::create(&part).and_then(|mut f| {
        f.write_all(bytes)?;
        if let Some(mode) = old {
            f.set_permissions(mode)?;
        }
        f.sync_all()?;
        std::fs::rename(&part, path)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
        return done;
    }
    // auch der neue Name soll einen Stromausfall überstehen; nicht jedes Dateisystem kann das
    if let Some(dir) = path.parent().and_then(|d| File::open(d).ok()) {
        let _ = dir.sync_all();
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-replace-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn a_script_stays_executable_and_nothing_is_left_behind() {
        let d = dir("mode");
        let p = d.join("los.sh");
        std::fs::write(&p, "alt").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o750)).unwrap();
        replace(&p, b"neu").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"neu");
        assert_eq!(mode(&p), 0o750);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        // a new file is simply made
        replace(&d.join("b.txt"), b"b").unwrap();
        assert_eq!(std::fs::read(d.join("b.txt")).unwrap(), b"b");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_write_protected_file_is_not_replaced() {
        let d = dir("ro");
        let p = d.join("fest.txt");
        std::fs::write(&p, "fest").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o440)).unwrap();
        let e = replace(&p, b"anders").unwrap_err();
        assert_eq!(e.kind(), ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&p).unwrap(), b"fest");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
