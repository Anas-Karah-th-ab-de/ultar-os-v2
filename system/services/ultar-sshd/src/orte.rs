//! Die Dateien des Entwicklerzugangs: Schalter (`an`, `aus`), Port und Schlüssellisten – eine
//! Quelle für den Dienst, der die Sitzungen bedient, und den Schalter am Bus (`schalter`).

use russh::keys::ssh_key::HashAlg;
use russh::keys::PublicKey;
use std::io::Write;
use std::path::PathBuf;
use ultar_bus::messages::ssh::SshState;

/// Port, wenn `port` fehlt.
pub const STANDARD_PORT: u16 = 2222;

/// Wo der Zugang seine Dateien hat.
#[derive(Debug, Clone)]
pub struct Orte {
    /// Die änderbaren Dateien (`/data/ultar/entwickler`).
    pub dir: PathBuf,
    /// Eingeschaltet im Abbild (`/etc/ultar/entwickler`).
    pub abbild: PathBuf,
    /// Schlüssel des Abbilds (`/etc/ultar/entwickler.keys`), hier nicht änderbar.
    pub abbild_schluessel: PathBuf,
    /// Startparameter des Kerns (`/proc/cmdline`, `ultar.entwickler=1`).
    pub cmdline: PathBuf,
}

impl Orte {
    /// Die Orte des Systems (`ULTAR_ENTWICKLER_DIR` ersetzt den Ordner).
    pub fn system() -> Orte {
        Orte {
            dir: std::env::var("ULTAR_ENTWICKLER_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| "/data/ultar/entwickler".into()),
            abbild: "/etc/ultar/entwickler".into(),
            abbild_schluessel: "/etc/ultar/entwickler.keys".into(),
            cmdline: crate::CMDLINE.into(),
        }
    }

    /// Nur unter `dir` (Tests).
    #[cfg(test)]
    pub fn unter(dir: &std::path::Path) -> Orte {
        Orte {
            dir: dir.to_owned(),
            abbild: dir.join("abbild-an"),
            abbild_schluessel: dir.join("abbild.keys"),
            cmdline: dir.join("cmdline"),
        }
    }

    /// Eingeschaltet: „aus“ gewinnt auch gegen das Entwicklungs-Abbild.
    pub fn eingeschaltet(&self) -> bool {
        !self.dir.join("aus").exists()
            && (self.dir.join("an").exists()
                || self.abbild.exists()
                || std::fs::read_to_string(&self.cmdline)
                    .unwrap_or_default()
                    .split_whitespace()
                    .any(|a| a == "ultar.entwickler=1"))
    }

    /// Der Port (`port`, sonst [`STANDARD_PORT`]).
    pub fn port(&self) -> u16 {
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
        for (f, fest) in [
            (self.liste(), false),
            (self.abbild_schluessel.clone(), true),
        ] {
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

    /// Schaltet ein (`an`) oder aus (`aus`).
    pub fn schalten(&self, an: bool) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let (weg, da) = if an { ("aus", "an") } else { ("an", "aus") };
        match std::fs::remove_file(self.dir.join(weg)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        std::fs::write(self.dir.join(da), b"")
    }

    /// Schreibt die änderbare Liste neu (erst eine Nebendatei, dann umbenannt; 0600).
    fn schreiben(&self, zeilen: &[String]) -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::create_dir_all(&self.dir)?;
        let neu = self.dir.join("authorized_keys.neu");
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&neu)?;
        for z in zeilen {
            writeln!(f, "{z}")?;
        }
        f.sync_all()?;
        std::fs::rename(&neu, self.liste())
    }

    fn zeilen(&self) -> Vec<String> {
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
