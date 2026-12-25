//! Signierte Verity-Konfiguration: `verity.sig` gehört zu genau den Bytes von `verity.conf`.
//!
//! Format wie beim signierten Update-Manifest (docs/archiv/SYSTEM-UPDATE.md §2.2), mit eigener Kennung:
//!   `"UVR1"` · u16 Länge (LE) · Bytes von verity.conf · Schlüssel-Id (8) · Signatur (64)
//! Signatur: Ed25519 über `"ultar-verity-v1\n"` + Bytes von verity.conf. Schlüssel-Id: die ersten
//! 8 Bytes von SHA-256(öffentlicher Schlüssel). Die eigene Domäne trennt diese Signatur von
//! Update-Manifest, Schlüsselwechsel und App-Paketen, auch wenn derselbe Schlüssel signiert.
//!
//! Die vertrauten öffentlichen Schlüssel sind zur Bauzeit in das Programm eingebaut — nie aus
//! einer Datei neben dem Hash gelesen, die ein Angreifer mit austauschen könnte.
//! Keine eigene Kryptografie: `ed25519-dalek` (strenge Prüfung) und `sha2`.

use crate::verity::{parse_cfg, VerityCfg};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use std::fmt;

/// Kennung einer signierten Verity-Konfiguration.
pub const MAGIC: [u8; 4] = *b"UVR1";
/// Domäne der Signatur.
pub const DOMAIN: &[u8] = b"ultar-verity-v1\n";
/// Größte verity.conf in Bytes.
pub const MAX_CONF: usize = 4096;
/// Bytes um die Konfiguration herum: Kennung, Länge, Schlüssel-Id, Signatur.
pub const OVERHEAD: usize = 4 + 2 + 8 + 64;
/// Größte verity.sig in Bytes.
pub const MAX_SIG: usize = MAX_CONF + OVERHEAD;

/// Ein roher öffentlicher Ed25519-Schlüssel.
pub type PublicKey = [u8; 32];

/// Laborbau (`--features lab`): Start ohne verity.conf erlaubt, Entwicklungsschlüssel vertraut.
/// Ein ausgelieferter Bau wird ohne dieses Merkmal gebaut.
pub const LAB_BUILD: bool = cfg!(feature = "lab");

/// Release-Schlüssel für das System: dieselbe Datei, die das Abbild für Systemupdates trägt
/// (eine Quelle; der geheime Teil liegt nur auf dem Release-Server bzw. offline, S6).
const RELEASE_KEYS: &str =
    include_str!("../../../../rootfs/etc/ultar/update-keys/km-code-craft.ed25519");
/// ENTWICKLUNGSSCHLÜSSEL — der geheime Teil steht offen im Repo (keys/verity-dev.secret).
/// Nur im Laborbau vertraut.
const LAB_KEYS: &str = include_str!("../keys/verity-dev.ed25519");

/// Warum eine Verity-Konfiguration abgelehnt wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyError {
    /// verity.sig fehlt.
    SigMissing,
    /// verity.sig hat nicht die Form des Umschlags (zu kurz, falsche Kennung, falsche Länge).
    SigMalformed,
    /// In dieses Programm ist kein gültiger Schlüssel eingebaut.
    NoTrustedKeys,
    /// Signiert mit einem Schlüssel, dem dieses Programm nicht vertraut.
    UnknownKey,
    /// Die Signatur passt nicht.
    BadSignature,
    /// verity.conf ist nicht die signierte Fassung.
    ConfChanged,
    /// Die signierte verity.conf ist leer, zu groß oder unvollständig.
    ConfInvalid,
    /// Die signierte verity.conf trägt keine Fassungsnummer (`rollback_index=`).
    RollbackMissing,
    /// Die signierte Fassung ist älter als die zuletzt gestartete.
    RollbackRefused { signed: u64, floor: u64 },
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SigMissing => f.write_str("Signatur verity.sig fehlt"),
            Self::SigMalformed => f.write_str("Signatur verity.sig ist defekt"),
            Self::NoTrustedKeys => f.write_str("kein Signierer eingebaut"),
            Self::UnknownKey => f.write_str("verity.sig stammt von einem unbekannten Signierer"),
            Self::BadSignature => f.write_str("Signatur verity.sig passt nicht"),
            Self::ConfChanged => f.write_str("verity.conf ist nicht die signierte Fassung"),
            Self::ConfInvalid => f.write_str("signierte verity.conf ist unbrauchbar"),
            Self::RollbackMissing => f.write_str("signierte verity.conf ohne rollback_index"),
            Self::RollbackRefused { signed, floor } => write!(
                f,
                "Fassung {signed} ist kleiner als die zuletzt gestartete {floor}"
            ),
        }
    }
}

impl std::error::Error for VerifyError {}

/// Kurze Kennung eines öffentlichen Schlüssels: die ersten 8 Bytes seines SHA-256.
pub fn key_id(key: &PublicKey) -> [u8; 8] {
    let digest = Sha256::digest(key);
    let mut id = [0u8; 8];
    id.copy_from_slice(&digest[..8]);
    id
}

/// Schlüsseldatei lesen: ein Schlüssel je Zeile, 64 Hex-Zeichen; leere Zeilen und `#` zählen nicht.
/// None, wenn eine Zeile kein Schlüssel ist. Dasselbe Format schreibt `uupdate-sign keygen`.
pub fn parse_keys(text: &str) -> Option<Vec<[u8; 32]>> {
    let mut keys = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut key = [0u8; 32];
        hex::decode_to_slice(line, &mut key).ok()?;
        keys.push(key);
    }
    Some(keys)
}

/// Die eingebauten Schlüssel. `lab` nimmt den Entwicklungsschlüssel dazu (stage0 übergibt
/// [`LAB_BUILD`]). Eine unlesbare eingebaute Datei ergibt keinen Schlüssel — dann besteht nichts.
pub fn trusted_keys(lab: bool) -> Vec<PublicKey> {
    let mut keys = parse_keys(RELEASE_KEYS).unwrap_or_default();
    if lab {
        keys.extend(parse_keys(LAB_KEYS).unwrap_or_default());
    }
    keys
}

/// Eine geprüfte Verity-Konfiguration: nur mit ihr öffnet stage0 das System-Abbild.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedCfg {
    pub cfg: VerityCfg,
    /// Fassungsnummer aus den signierten Daten (wächst mit jeder Fassung, nie zurück).
    pub rollback_index: u64,
}

fn message(conf: &[u8]) -> Vec<u8> {
    [DOMAIN, conf].concat()
}

/// Prüft `sig` (Inhalt von verity.sig, None = Datei fehlt) gegen `conf` (genau die Bytes von
/// verity.conf) und die Schlüssel `keys`. Erst nach Erfolg darf der Root-Hash benutzt werden;
/// der Aufrufer liest verity.conf danach nicht noch einmal.
pub fn verify(
    conf: &[u8],
    sig: Option<&[u8]>,
    keys: &[PublicKey],
) -> Result<SignedCfg, VerifyError> {
    let sig = sig.ok_or(VerifyError::SigMissing)?;
    if sig.len() < OVERHEAD || sig[..4] != MAGIC {
        return Err(VerifyError::SigMalformed);
    }
    let body_len = usize::from(u16::from_le_bytes([sig[4], sig[5]]));
    if body_len == 0 || body_len > MAX_CONF || sig.len() != body_len + OVERHEAD {
        return Err(VerifyError::SigMalformed);
    }
    let (body, tail) = sig[6..].split_at(body_len);
    let (id, signature) = tail.split_at(8);
    let signature = Signature::from_slice(signature).map_err(|_| VerifyError::SigMalformed)?;

    if keys.is_empty() {
        return Err(VerifyError::NoTrustedKeys);
    }
    let key = keys
        .iter()
        .find(|k| key_id(k) == id)
        .ok_or(VerifyError::UnknownKey)?;
    let key = VerifyingKey::from_bytes(key).map_err(|_| VerifyError::UnknownKey)?;
    key.verify_strict(&message(body), &signature)
        .map_err(|_| VerifyError::BadSignature)?;

    if body != conf {
        return Err(VerifyError::ConfChanged);
    }
    let text = std::str::from_utf8(body).map_err(|_| VerifyError::ConfInvalid)?;
    let cfg = parse_cfg(text).ok_or(VerifyError::ConfInvalid)?;
    let rollback_index = cfg.rollback_index.ok_or(VerifyError::RollbackMissing)?;
    Ok(SignedCfg {
        cfg,
        rollback_index,
    })
}

/// Schutz gegen eine ältere Fassung: `signed` darf nicht unter `floor` (zuletzt gestartet) liegen.
pub fn check_rollback(signed: u64, floor: u64) -> Result<(), VerifyError> {
    if signed < floor {
        return Err(VerifyError::RollbackRefused { signed, floor });
    }
    Ok(())
}

/// Erzeugt den Inhalt von verity.sig für `conf` (Release-Werkzeug `uverity-sign`).
/// None, wenn `conf` leer oder größer als [`MAX_CONF`] ist.
pub fn seal(conf: &[u8], secret: &[u8; 32]) -> Option<Vec<u8>> {
    let key = SigningKey::from_bytes(secret);
    let signed: Result<_, std::convert::Infallible> =
        seal_with(conf, &key.verifying_key().to_bytes(), |m| {
            Ok(key.sign(m).to_bytes())
        });
    signed.ok().flatten()
}

/// Wie [`seal`], die Signatur macht `sign` für den Schlüssel `public` (ein Schlüsseldienst hält das
/// Geheimnis: `uverity-sign sign --key ext:<name>`). `Ok(None)` bei leerer oder zu langer `conf`.
pub fn seal_with<E>(
    conf: &[u8],
    public: &PublicKey,
    sign: impl FnOnce(&[u8]) -> Result<[u8; 64], E>,
) -> Result<Option<Vec<u8>>, E> {
    let Some(len) = u16::try_from(conf.len())
        .ok()
        .filter(|len| *len > 0 && usize::from(*len) <= MAX_CONF)
    else {
        return Ok(None);
    };
    let signature = sign(&message(conf))?;
    let mut out = Vec::with_capacity(conf.len() + OVERHEAD);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(conf);
    out.extend_from_slice(&key_id(public));
    out.extend_from_slice(&signature);
    Ok(Some(out))
}

/// Der öffentliche Schlüssel zu einem geheimen.
pub fn public_of(secret: &[u8; 32]) -> PublicKey {
    SigningKey::from_bytes(secret).verifying_key().to_bytes()
}

#[cfg(test)]
#[path = "signed_tests.rs"]
mod tests;
