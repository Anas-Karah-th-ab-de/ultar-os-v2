//! Verifizierter Start über dm-verity (veritysetup). Konfiguration in /ultar/verity.conf:
//!   data_dev=/dev/block/mmcblk0p25
//!   hash_dev=/dev/block/mmcblk0pXX   (oder Datei)
//!   roothash=<hex>
//!   rollback_index=<Zahl>            Fassungsnummer; stage0 lehnt eine kleinere als die zuletzt
//!                                    gestartete ab (dieselbe Zahl wie im Update-Manifest)
//!   state_dev=/dev/block/mmcblk0pYY  beschreibbarer Bereich für den Zähler der Fassung
//!   state_fs=ext4                    Dateisystem von state_dev (ohne Angabe: ext4)
//! Die ganze Datei ist ed25519-signiert (verity.sig, siehe `signed`); der öffentliche Schlüssel
//! ist in stage0 eingebaut. stage0 prüft die Signatur, bevor es den Hash benutzt.

use crate::VERITYSETUP;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerityCfg {
    pub data_dev: String,
    pub hash_dev: String,
    pub roothash: String,
    pub rollback_index: Option<u64>,
    pub state_dev: Option<String>,
    pub state_fs: Option<String>,
}

/// Inhalt einer verity.conf lesen. None = unvollständig oder `rollback_index` keine Zahl.
pub fn parse_cfg(s: &str) -> Option<VerityCfg> {
    let mut data_dev = None;
    let mut hash_dev = None;
    let mut roothash = None;
    let mut rollback_index = None;
    let mut state_dev = None;
    let mut state_fs = None;
    for l in s.lines() {
        let l = l.trim();
        if let Some(v) = l.strip_prefix("data_dev=") {
            data_dev = Some(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("hash_dev=") {
            hash_dev = Some(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("roothash=") {
            roothash = Some(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("rollback_index=") {
            rollback_index = Some(v.trim().parse().ok()?);
        } else if let Some(v) = l.strip_prefix("state_dev=") {
            state_dev = Some(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("state_fs=") {
            state_fs = Some(v.trim().to_string());
        }
    }
    Some(VerityCfg {
        data_dev: data_dev?,
        hash_dev: hash_dev?,
        roothash: roothash?,
        rollback_index,
        state_dev,
        state_fs,
    })
}

/// /ultar/verity.conf lesen, ohne Prüfung der Signatur (nur für Anzeige und Werkzeuge; der Start
/// nimmt `signed::verify`). None = kein Verity bereitgestellt.
pub fn read_cfg(path: &str) -> Option<VerityCfg> {
    parse_cfg(&std::fs::read_to_string(path).ok()?)
}

/// dm-verity-Gerät öffnen: /dev/mapper/<name>. Schlägt fehl, wenn der Hash nicht passt.
pub fn open(cfg: &VerityCfg, name: &str) -> Result<String, String> {
    let st = Command::new(VERITYSETUP)
        .args(["open", &cfg.data_dev, name, &cfg.hash_dev, &cfg.roothash])
        .status()
        .map_err(|e| format!("{VERITYSETUP}: {e}"))?;
    if st.success() {
        Ok(format!("/dev/mapper/{name}"))
    } else {
        Err("verity open: Root-Hash passt nicht (System verändert)".into())
    }
}

/// Status des aktiven Verity-Geräts (für die Anzeige in den Einstellungen).
pub fn status(name: &str) -> Option<String> {
    let out = Command::new(VERITYSETUP)
        .args(["status", name])
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_required_and_optional_lines() {
        let cfg = parse_cfg("data_dev= /a \nhash_dev=/b\n# note\nroothash=ab\n").unwrap();
        assert_eq!((cfg.data_dev.as_str(), cfg.hash_dev.as_str()), ("/a", "/b"));
        assert_eq!(cfg.roothash, "ab");
        assert_eq!(
            (cfg.rollback_index, cfg.state_dev, cfg.state_fs),
            (None, None, None)
        );

        let cfg = parse_cfg(
            "data_dev=/a\nhash_dev=/b\nroothash=ab\nrollback_index=9004\nstate_dev=/s\nstate_fs=vfat\n",
        )
        .unwrap();
        assert_eq!(cfg.rollback_index, Some(9004));
        assert_eq!(cfg.state_dev.as_deref(), Some("/s"));
        assert_eq!(cfg.state_fs.as_deref(), Some("vfat"));
    }

    #[test]
    fn incomplete_or_bad_number_is_none() {
        assert_eq!(parse_cfg(""), None);
        assert_eq!(parse_cfg("data_dev=/a\nhash_dev=/b\n"), None);
        assert_eq!(
            parse_cfg("data_dev=/a\nhash_dev=/b\nroothash=ab\nrollback_index=1.5\n"),
            None
        );
    }
}
