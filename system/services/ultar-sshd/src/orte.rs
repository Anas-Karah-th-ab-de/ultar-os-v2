//! Die Dateien des Entwicklerzugangs: Schalter (`an`, `aus`), Port und Schlüssellisten – eine
//! Quelle für den Dienst, der die Sitzungen bedient, und den Schalter am Bus (`schalter`).
//!
//! The folder has one owner, the switch's user [`BESITZER`] (850), mode `0700` (SECURITY-AUDIT S-03):
//! what lies in it counts only then. A folder another user could enter, a link at its place or a key
//! list of another owner (or with bits for others) counts as absent – the access stays closed and the
//! service says why ([`Orte::mangel`]). `aus` counts wherever it lies: off is always safe. The kernel
//! checks the same folder (`kernel/ultar-kern/src/fs.rs`, `developer_dir_sealed`). What root writes
//! here (console, first start) is handed to that owner; a folder of another user is never taken
//! over, only one root itself left behind.

use russh::keys::ssh_key::HashAlg;
use russh::keys::PublicKey;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use ultar_bus::messages::ssh::SshState;
use ultar_hal_linux::process::effective_uid;

/// Port, wenn `port` fehlt.
pub const STANDARD_PORT: u16 = 2222;
/// The one owner of the folder and its files: the switch's user (`sshd`, `rootfs/etc/ultar/ids.toml`).
pub const BESITZER: u32 = 850;

/// Wo der Zugang seine Dateien hat.
#[derive(Debug, Clone)]
pub struct Orte {
    /// Die änderbaren Dateien (`/data/ultar/entwickler`).
    pub dir: PathBuf,
    /// Eingeschaltet im Abbild (`/etc/ultar/entwickler`).
    pub abbild: PathBuf,
    /// Schlüssel des Abbilds (`/etc/ultar/entwickler.keys`), hier nicht änderbar.
    pub abbild_schluessel: PathBuf,
    /// The one owner of `dir` and its files.
    pub besitzer: u32,
}

impl Orte {
    /// Die Orte des Systems (`ULTAR_ENTWICKLER_DIR` ersetzt den Ordner: tests and development, then
    /// owned by the own user). No boot parameter switches on: the kernel never honoured one, and
    /// whoever edits a boot entry must not open a network door with it.
    pub fn system() -> Orte {
        let (dir, besitzer) = match std::env::var("ULTAR_ENTWICKLER_DIR") {
            Ok(d) => (PathBuf::from(d), effective_uid()),
            Err(_) => (PathBuf::from("/data/ultar/entwickler"), BESITZER),
        };
        Orte {
            dir,
            abbild: "/etc/ultar/entwickler".into(),
            abbild_schluessel: "/etc/ultar/entwickler.keys".into(),
            besitzer,
        }
    }

    /// Nur unter `dir` (Tests), owned by the own user.
    #[cfg(test)]
    pub fn unter(dir: &std::path::Path) -> Orte {
        Orte {
            dir: dir.to_owned(),
            abbild: dir.join("abbild-an"),
            abbild_schluessel: dir.join("abbild.keys"),
            besitzer: effective_uid(),
        }
    }

    /// What is wrong with the folder (`None`: it counts): missing, not a real folder, another
    /// owner, bits for group or others.
    pub fn mangel(&self) -> Option<String> {
        let wo = self.dir.display();
        match std::fs::symlink_metadata(&self.dir) {
            Ok(m) => mangel_von(&m, true, self.besitzer).map(|w| format!("{wo}: {w}")),
            Err(_) => Some(format!("{wo}: fehlt")),
        }
    }

    /// What is wrong with the key list in a counting folder (`None`: it counts or is not there).
    pub fn liste_mangel(&self) -> Option<String> {
        let m = std::fs::symlink_metadata(self.liste()).ok()?;
        mangel_von(&m, false, self.besitzer).map(|w| format!("{}: {w}", self.liste().display()))
    }

    /// The folder counts (see the module).
    pub fn ordner_zaehlt(&self) -> bool {
        self.mangel().is_none()
    }

    /// The key list counts: in a counting folder, a plain file of the owner without bits for others.
    fn liste_zaehlt(&self) -> bool {
        self.ordner_zaehlt()
            && std::fs::symlink_metadata(self.liste())
                .is_ok_and(|m| mangel_von(&m, false, self.besitzer).is_none())
    }

    /// Eingeschaltet: „aus“ gewinnt auch gegen das Entwicklungs-Abbild; `an` counts only in a
    /// counting folder.
    pub fn eingeschaltet(&self) -> bool {
        !self.dir.join("aus").exists()
            && (self.abbild.exists() || (self.dir.join("an").exists() && self.ordner_zaehlt()))
    }

    /// Der Port (`port` in a counting folder, sonst [`STANDARD_PORT`]).
    pub fn port(&self) -> u16 {
        if !self.ordner_zaehlt() {
            return STANDARD_PORT;
        }
        std::fs::read_to_string(self.dir.join("port"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(STANDARD_PORT)
    }

    /// Die änderbare Schlüsselliste.
    pub fn liste(&self) -> PathBuf {
        self.dir.join("authorized_keys")
    }

    /// Die Dateien mit Schlüsseln: änderbar, dann aus dem Abbild.
    pub fn schluessel_dateien(&self) -> Vec<PathBuf> {
        vec![self.liste(), self.abbild_schluessel.clone()]
    }

    /// Alle erlaubten Schlüssel; `true` bei denen aus dem Abbild.
    pub fn schluessel(&self) -> Vec<(PublicKey, bool)> {
        let mut v = Vec::new();
        let mut dateien = vec![(self.abbild_schluessel.clone(), true)];
        if self.liste_zaehlt() {
            dateien.insert(0, (self.liste(), false));
        }
        for (f, fest) in dateien {
            for z in std::fs::read_to_string(f).unwrap_or_default().lines() {
                let z = z.trim();
                if z.is_empty() || z.starts_with('#') {
                    continue;
                }
                if let Ok(k) = PublicKey::from_openssh(z) {
                    v.push((k, fest));
                }
            }
        }
        v
    }

    /// Der Stand für `ssh.state`.
    pub fn zustand(&self) -> SshState {
        SshState {
            on: self.eingeschaltet(),
            keys: u32::try_from(self.schluessel().len()).unwrap_or(u32::MAX),
        }
    }

    /// Schaltet ein (`an`, only in a counting folder) oder aus (`aus`, always).
    pub fn schalten(&self, an: bool) -> std::io::Result<()> {
        self.anlegen()?;
        if an {
            self.zaehlt_oder_fehler()?;
        }
        let (weg, da) = if an { ("aus", "an") } else { ("an", "aus") };
        match std::fs::remove_file(self.dir.join(weg)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        privat_schreiben(&self.dir.join(da), b"")?;
        if self.ordner_zaehlt() {
            self.festschreiben(&self.dir.join(da))?;
        }
        Ok(())
    }

    /// Creates the folder when it is missing (`0700`; root hands it to the owner). An existing
    /// folder of another user stays as it is: it is reported, never taken over. Only a folder root
    /// itself left behind (the first start before S-03 made it `root 0700`) goes to the owner.
    fn anlegen(&self) -> std::io::Result<()> {
        if let Some(eltern) = self.dir.parent() {
            std::fs::create_dir_all(eltern)?;
        }
        match std::fs::DirBuilder::new().mode(0o700).create(&self.dir) {
            Ok(()) => self.festschreiben(&self.dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => self.von_root_uebernehmen(),
            Err(e) => Err(e),
        }
    }

    /// Root's own folder and its plain files go to the owner (`0700`, files `0600`); links and
    /// entries of other users are left alone. Only root does it, only with its own entries: nobody
    /// else can have put them there.
    fn von_root_uebernehmen(&self) -> std::io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let m = std::fs::symlink_metadata(&self.dir)?;
        if effective_uid() != 0 || self.besitzer == 0 || !m.file_type().is_dir() || m.uid() != 0 {
            return Ok(());
        }
        for e in std::fs::read_dir(&self.dir)?.flatten() {
            let em = e.metadata()?;
            if em.file_type().is_file() && em.uid() == 0 {
                std::fs::set_permissions(e.path(), std::fs::Permissions::from_mode(0o600))?;
                self.festschreiben(&e.path())?;
            }
        }
        std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700))?;
        self.festschreiben(&self.dir)
    }

    /// An entry root just wrote here goes to the owner (the link itself, never followed).
    fn festschreiben(&self, p: &Path) -> std::io::Result<()> {
        if effective_uid() == 0 && self.besitzer != 0 {
            std::os::unix::fs::lchown(p, Some(self.besitzer), Some(self.besitzer))?;
        }
        Ok(())
    }

    fn zaehlt_oder_fehler(&self) -> std::io::Result<()> {
        match self.mangel() {
            None => Ok(()),
            Some(m) => Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, m)),
        }
    }

    /// Schreibt die änderbare Liste neu (erst eine Nebendatei, dann umbenannt; 0600), only into a
    /// counting folder.
    fn schreiben(&self, zeilen: &[String]) -> std::io::Result<()> {
        self.anlegen()?;
        self.zaehlt_oder_fehler()?;
        let neu = self.dir.join("authorized_keys.neu");
        let _ = std::fs::remove_file(&neu);
        let text: String = zeilen.iter().map(|z| format!("{z}\n")).collect();
        privat_schreiben(&neu, text.as_bytes())?;
        self.festschreiben(&neu)?;
        std::fs::rename(&neu, self.liste())
    }

    /// Puts `daten` as `name` into the counting folder (`0600`, handed to the owner).
    pub fn ablegen(&self, name: &str, daten: &[u8]) -> std::io::Result<()> {
        self.anlegen()?;
        self.zaehlt_oder_fehler()?;
        let p = self.dir.join(name);
        privat_schreiben(&p, daten)?;
        self.festschreiben(&p)
    }

    /// The lines of the changeable list (none when it does not count: a list of another owner is
    /// replaced, never extended).
    fn zeilen(&self) -> Vec<String> {
        if !self.liste_zaehlt() {
            return Vec::new();
        }
        std::fs::read_to_string(self.liste())
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Hängt `k` an die änderbare Liste.
    pub fn hinzu(&self, k: &PublicKey) -> std::io::Result<()> {
        let mut zeilen = self.zeilen();
        zeilen.push(k.to_openssh().map_err(std::io::Error::other)?);
        self.schreiben(&zeilen)
    }

    /// Nimmt den Schlüssel mit `fingerabdruck` aus der änderbaren Liste.
    pub fn weg(&self, fingerabdruck: &str) -> std::io::Result<()> {
        let zeilen: Vec<String> = self
            .zeilen()
            .into_iter()
            .filter(|z| {
                PublicKey::from_openssh(z.trim()).map_or(true, |k| {
                    k.fingerprint(HashAlg::Sha256).to_string() != fingerabdruck
                })
            })
            .collect();
        self.schreiben(&zeilen)
    }
}

/// Writes `daten` to `p` for its owner only (`0600`, created when missing, synced). A link at `p`
/// is never followed: whoever owns the folder must not turn root's write elsewhere.
pub fn privat_schreiben(p: &Path, daten: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(p)?;
    f.write_all(daten)?;
    f.sync_all()
}

/// What is wrong with one entry: not a real folder (`ordner`) or plain file – a link counts as
/// neither –, another owner than `besitzer`, bits for group or others.
fn mangel_von(m: &std::fs::Metadata, ordner: bool, besitzer: u32) -> Option<String> {
    let art = if ordner {
        m.file_type().is_dir()
    } else {
        m.file_type().is_file()
    };
    if !art {
        return Some(String::from(if ordner {
            "kein echter Ordner"
        } else {
            "keine echte Datei"
        }));
    }
    if m.uid() != besitzer {
        return Some(format!("Besitzer {} statt {besitzer}", m.uid()));
    }
    if m.mode() & 0o077 != 0 {
        return Some(format!(
            "Rechte {:o}: Gruppe oder andere haben Zugriff",
            m.mode() & 0o777
        ));
    }
    None
}

#[cfg(test)]
#[path = "orte_tests.rs"]
mod tests;
