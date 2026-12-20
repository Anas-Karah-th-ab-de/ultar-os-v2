//! Ultar-App-Paketformat `.uap` — packen, signieren, prüfen, installieren.
//!
//! Harte Regel: **ohne gültige Signatur keine Installation.** Jede App wird mit dem privaten
//! Schlüssel von KM Code Craft (bzw. einem freigegebenen Herausgeber) signiert; das Gerät prüft
//! gegen die eingebrannten öffentlichen Schlüssel in `/etc/ultar/trusted-keys/*.ed25519`. Schlägt
//! die Prüfung fehl oder fehlt die Signatur, wird abgelehnt — unabhängig davon, was der Server sagt.
//!
//! ## Aufbau einer `.uap` (äußeres tar, unkomprimiert)
//! ```text
//! ultar-manifest.toml      Metadaten (id, name, version, arch, kind, services, permissions …)
//! ultar-payload.tar.gz     die eigentlichen Dateien der App
//! ultar-sig.ed25519        "<keyid>\n<base64-signatur>"  über die unten definierte Nachricht
//! ```
//! Signierte Nachricht (kanonisch, keine Mehrdeutigkeit):
//! ```text
//! ultar-pkg-v1\n<sha256(manifest)>\n<sha256(payload.tar.gz)>\n
//! ```

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

mod payload;
pub mod revoke;
mod stream;
pub use payload::{unpack_app_payload, PayloadError, PayloadLimits};
pub use revoke::Revocations;
pub use stream::{
    open_stream, open_stream_revoked, open_stream_watched, StreamLimits, StreamedPackage, Watch,
};

pub const MAGIC: &str = "ultar-pkg-v1";
pub const M_MANIFEST: &str = "ultar-manifest.toml";
pub const M_PAYLOAD: &str = "ultar-payload.tar.gz";
pub const M_SIG: &str = "ultar-sig.ed25519";
pub const TRUSTED_DIR: &str = "/etc/ultar/trusted-keys";
/// Where packages of kind `locale` (language packs) are unpacked, below the root.
pub const LOCALE_DIR: &str = "data/ultar/locales";
/// Where packages of kind `font` (font packs of one script, id = ISO 15924 code such as `Hebr`)
/// are unpacked, below the root.
pub const FONT_DIR: &str = "data/ultar/fonts";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "arch_any")]
    pub arch: String,
    /// "native" (Dateien nach /), "compat-deb" (.deb im Ubuntu-Bereich), "locale" (Sprachpaket nach
    /// /data/ultar/locales/<id>), "font" (Schriftpaket nach /data/ultar/fonts/<id>) oder "data"
    /// (nur /data/ultar/apps/<id>)
    pub kind: String,
    #[serde(default)]
    pub exec: String,
    #[serde(default)]
    pub services: Vec<String>,
    /// Legacy list of permission names. A manifest after `docs/APP-RULES.md` §3 has a
    /// `[permissions]` table instead; it is read by the app launcher from the signed bytes
    /// ([`verify_manifest_bytes`]) and shows up here as an empty list.
    #[serde(default, deserialize_with = "permission_list")]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub min_os: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub publisher: String,
}

/// `permissions` as a list of names (legacy) or as the `[permissions]` table of the app rules
/// (empty list here, see [`Manifest::permissions`]).
fn permission_list<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        List(Vec<String>),
        Table(#[allow(dead_code)] toml::Table),
    }
    Ok(match Either::deserialize(de)? {
        Either::List(list) => list,
        Either::Table(_) => Vec::new(),
    })
}

fn arch_any() -> String {
    "aarch64".into()
}

pub(crate) fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex::encode(h.finalize())
}

fn sign_message(manifest: &[u8], payload: &[u8]) -> String {
    message_of(&sha256_hex(manifest), &sha256_hex(payload))
}

/// The signed message from the two digests (lower-case hex).
fn message_of(manifest_sha: &str, payload_sha: &str) -> String {
    format!("{MAGIC}\n{manifest_sha}\n{payload_sha}\n")
}

// ---------- Schlüssel ----------

/// Neues Schlüsselpaar erzeugen → (privat hex, öffentlich hex). Privaten Schlüssel offline halten!
pub fn keygen() -> (String, String) {
    let sk = SigningKey::generate(&mut rand::rngs::OsRng);
    let vk = sk.verifying_key();
    (hex::encode(sk.to_bytes()), hex::encode(vk.to_bytes()))
}

/// Kurz-Kennung eines öffentlichen Schlüssels (für Zuordnung Signatur ↔ Schlüssel).
pub fn key_id(pubkey: &VerifyingKey) -> String {
    sha256_hex(&pubkey.to_bytes())[..16].to_string()
}

/// The full identity of a public key: all 64 hex digits of its SHA-256. What decides
/// "the same signer" (the short [`key_id`] only finds the key; review R2-2).
pub fn key_fingerprint(pubkey: &VerifyingKey) -> String {
    sha256_hex(&pubkey.to_bytes())
}

pub(crate) fn load_signing(hex_priv: &str) -> Result<SigningKey, String> {
    let b = hex::decode(hex_priv.trim()).map_err(|e| format!("Schlüssel hex: {e}"))?;
    let arr: [u8; 32] = b
        .as_slice()
        .try_into()
        .map_err(|_| "privater Schlüssel muss 32 Byte sein".to_string())?;
    Ok(SigningKey::from_bytes(&arr))
}

fn load_verifying(hex_pub: &str) -> Option<VerifyingKey> {
    let b = hex::decode(hex_pub.trim()).ok()?;
    let arr: [u8; 32] = b.as_slice().try_into().ok()?;
    VerifyingKey::from_bytes(&arr).ok()
}

// ---------- Payload (tar.gz) ----------

fn make_payload_targz(src_dir: &Path) -> Result<Vec<u8>, String> {
    let enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut tb = tar::Builder::new(enc);
    // reproducible packages (P7.1): fixed owner, time and modes, entries in name order – the same
    // directory gives the same bytes whoever builds it, whenever and on whatever file system
    tb.mode(tar::HeaderMode::Deterministic);
    append_sorted(&mut tb, src_dir, Path::new(".")).map_err(|e| format!("Payload packen: {e}"))?;
    let enc = tb.into_inner().map_err(|e| e.to_string())?;
    enc.finish().map_err(|e| e.to_string())
}

/// Appends `dir` as `name` and everything below it, each directory's entries sorted by name
/// (`append_dir_all` follows the order of `read_dir`, which differs between file systems).
fn append_sorted<W: Write>(
    tb: &mut tar::Builder<W>,
    dir: &Path,
    name: &Path,
) -> std::io::Result<()> {
    tb.append_dir(name, dir)?;
    let mut entries = std::fs::read_dir(dir)?
        .map(|e| e.map(|e| e.file_name()))
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort();
    for entry in entries {
        let (path, inner) = (dir.join(&entry), name.join(&entry));
        if path.is_dir() {
            append_sorted(tb, &path, &inner)?;
        } else {
            tb.append_path_with_name(&path, &inner)?;
        }
    }
    Ok(())
}

/// Packs the directory `src_dir` as a payload (gzip-compressed tar), as [`pack_and_sign`]
/// does it.
pub fn pack_payload(src_dir: &Path) -> Result<Vec<u8>, String> {
    make_payload_targz(src_dir)
}

fn extract_payload_targz(data: &[u8], dest: &Path) -> Result<(), String> {
    let dec = flate2::read::GzDecoder::new(data);
    let mut ar = tar::Archive::new(dec);
    ar.unpack(dest)
        .map_err(|e| format!("Payload entpacken: {e}"))
}

// ---------- Packen + signieren ----------

/// Aus Manifest + Quellordner ein signiertes `.uap` schreiben.
pub fn pack_and_sign(
    manifest_path: &Path,
    src_dir: &Path,
    out_uap: &Path,
    hex_priv: &str,
) -> Result<(), String> {
    let sk = load_signing(hex_priv)?;
    let manifest_bytes =
        std::fs::read(manifest_path).map_err(|e| format!("Manifest lesen: {e}"))?;
    // Manifest validieren
    let _m: Manifest = toml::from_str(&String::from_utf8_lossy(&manifest_bytes))
        .map_err(|e| format!("Manifest ungültig: {e}"))?;
    let payload = make_payload_targz(src_dir)?;

    let msg = sign_message(&manifest_bytes, &payload);
    let sig: Signature = sk.sign(msg.as_bytes());
    let kid = key_id(&sk.verifying_key());
    let sig_blob = format!("{kid}\n{}", B64.encode(sig.to_bytes()));

    // äußeres tar (store/unkomprimiert)
    let out = std::fs::File::create(out_uap).map_err(|e| e.to_string())?;
    let mut tb = tar::Builder::new(out);
    append_bytes(&mut tb, M_MANIFEST, &manifest_bytes)?;
    append_bytes(&mut tb, M_PAYLOAD, &payload)?;
    append_bytes(&mut tb, M_SIG, sig_blob.as_bytes())?;
    tb.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn append_bytes<W: Write>(tb: &mut tar::Builder<W>, name: &str, data: &[u8]) -> Result<(), String> {
    let mut h = tar::Header::new_gnu();
    h.set_size(data.len() as u64);
    h.set_mode(0o644);
    h.set_cksum();
    tb.append_data(&mut h, name, data)
        .map_err(|e| format!("tar {name}: {e}"))
}

// ---------- Lesen + prüfen ----------

struct Parts {
    manifest: Vec<u8>,
    payload: Vec<u8>,
    sig_blob: String,
}

fn read_parts(uap: &Path) -> Result<Parts, String> {
    let f = std::fs::File::open(uap).map_err(|e| format!("{}: {e}", uap.display()))?;
    let mut ar = tar::Archive::new(f);
    let (mut manifest, mut payload, mut sig_blob) = (None, None, None);
    for e in ar.entries().map_err(|e| e.to_string())? {
        let mut e = e.map_err(|e| e.to_string())?;
        let path = e
            .path()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .to_string();
        let mut buf = Vec::new();
        e.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        match path.as_str() {
            M_MANIFEST => manifest = Some(buf),
            M_PAYLOAD => payload = Some(buf),
            M_SIG => sig_blob = Some(String::from_utf8_lossy(&buf).to_string()),
            _ => {}
        }
    }
    Ok(Parts {
        manifest: manifest.ok_or("Manifest fehlt im Paket")?,
        payload: payload.ok_or("Payload fehlt im Paket")?,
        sig_blob: sig_blob.ok_or("Signatur fehlt im Paket")?,
    })
}

/// The full identities ([`key_fingerprint`]) of the keys `dir` trusts and does not revoke.
pub fn trusted_fingerprints(dir: &Path) -> Vec<String> {
    let (keys, revoked) = trusted_keys_named(dir);
    keys.iter()
        .filter(|(_, k)| !revoked.revokes(k))
        .map(|(_, k)| key_fingerprint(k))
        .collect()
}

/// Vertrauenswürdige öffentliche Schlüssel laden (Dateien mit hex-Pubkey in /etc/ultar/trusted-keys/).
/// Trusted keys with the name of their file (the part before the first `.`, e.g. the
/// publisher `acme` for `acme.ed25519`), and the keys that lines `revoke <hex key>` in the
/// files of the directory revoke (the image's `revoked.list`, [`revoke`]).
pub(crate) fn trusted_keys_named(dir: &Path) -> (Vec<(String, VerifyingKey)>, Revocations) {
    let mut keys = Vec::new();
    let mut text = String::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e
                .file_name()
                .to_string_lossy()
                .split('.')
                .next()
                .unwrap_or("")
                .to_string();
            if let Ok(s) = std::fs::read_to_string(e.path()) {
                for line in s.lines() {
                    let line = line.trim();
                    if line.starts_with("revoke ") {
                        text.push_str(line);
                        text.push('\n');
                    } else if !line.is_empty() {
                        if let Some(k) = load_verifying(line) {
                            keys.push((name.clone(), k));
                        }
                    }
                }
            }
        }
    }
    (keys, revoke::in_dir(&text))
}

/// A package's manifest whose signature was verified, and the key that verified it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedManifest {
    /// The signed bytes of `ultar-manifest.toml`.
    pub bytes: Vec<u8>,
    /// Id of the verifying key ([`key_id`]: 16 hex digits of its SHA-256).
    pub key_id: String,
    /// Full identity of the verifying key ([`key_fingerprint`]: 64 hex digits).
    pub key_fingerprint: String,
    /// Name of the key's file in the trusted directory (before the first `.`).
    pub key_name: String,
}

/// Paket prüfen. Gibt das Manifest nur zurück, wenn die Signatur gegen einen vertrauten Schlüssel passt.
/// Fehlt die Signatur, ist sie ungültig oder passt kein Schlüssel → Fehler (Installation verboten).
pub fn verify(uap: &Path, trusted_dir: &Path) -> Result<Manifest, String> {
    manifest_of(&verify_manifest_bytes(uap, trusted_dir)?)
}

/// The manifest in the signed bytes `manifest`.
fn manifest_of(manifest: &[u8]) -> Result<Manifest, String> {
    toml::from_str(&String::from_utf8_lossy(manifest))
        .map_err(|e| format!("Manifest ungültig: {e}"))
}

/// Checks the package like [`verify`] and returns the **signed bytes** of its manifest
/// (`ultar-manifest.toml`), for readers of manifest sections this crate does not model
/// (the app launcher reads `[permissions]`, `[limits]`, `[service]` from them).
pub fn verify_manifest_bytes(uap: &Path, trusted_dir: &Path) -> Result<Vec<u8>, String> {
    verify_signed(uap, trusted_dir).map(|signed| signed.bytes)
}

/// Like [`verify_manifest_bytes`], and tells which trusted key verified the package (the
/// app launcher binds an app id to its signer).
pub fn verify_signed(uap: &Path, trusted_dir: &Path) -> Result<SignedManifest, String> {
    verify_signed_revoked(uap, trusted_dir, &Revocations::none())
}

/// Like [`verify_signed`], and a key that `revoked` names is refused too ([`revoke::REVOKED`]).
///
/// The file is read piece by piece ([`open_stream_revoked`], OFFEN-PLAN 2.4 (b)): checking a
/// package never holds its payload in memory, whatever its size.
pub fn verify_signed_revoked(
    uap: &Path,
    trusted_dir: &Path,
    revoked: &Revocations,
) -> Result<SignedManifest, String> {
    let limits = StreamLimits::up_to(u64::MAX);
    open_stream_revoked(uap, &[trusted_dir], limits, &mut |_, _| {}, revoked)
        .map(|(_, package)| package.manifest)
}

/// A package whose signature was verified: its manifest and the payload the signature
/// covers, both from **one** read of the file (what is unpacked is what was verified).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedPackage {
    /// The signed manifest and who signed it.
    pub manifest: SignedManifest,
    /// The signed bytes of `ultar-payload.tar.gz` (see [`unpack_app_payload`]).
    pub payload: Vec<u8>,
}

/// Like [`verify_signed`], and hands out the verified payload too (the app launcher unpacks
/// it into the app's own directory).
pub fn open_signed(uap: &Path, trusted_dir: &Path) -> Result<SignedPackage, String> {
    open_signed_revoked(uap, trusted_dir, &Revocations::none())
}

/// Like [`open_signed`], and a key that `revoked` names is refused too ([`revoke::REVOKED`]).
pub fn open_signed_revoked(
    uap: &Path,
    trusted_dir: &Path,
    revoked: &Revocations,
) -> Result<SignedPackage, String> {
    let p = read_parts(uap)?;
    let msg = sign_message(&p.manifest, &p.payload);
    Ok(SignedPackage {
        manifest: signed_manifest(p.manifest, &msg, &p.sig_blob, trusted_dir, revoked)?,
        payload: p.payload,
    })
}

/// The manifest `bytes` as signed, if a key of `trusted_dir` signed the message `msg` with
/// the signature in `sig_blob` – and that key is neither revoked by `revoked` nor by a
/// `revoke` line in the directory ([`revoke::REVOKED`]).
fn signed_manifest(
    bytes: Vec<u8>,
    msg: &str,
    sig_blob: &str,
    trusted_dir: &Path,
    revoked: &Revocations,
) -> Result<SignedManifest, String> {
    // Signatur-Blob: "<keyid>\n<base64 sig>"
    let sig_b64 = sig_blob.lines().nth(1).unwrap_or("").trim();
    let sig_bytes = B64
        .decode(sig_b64)
        .map_err(|_| "Signatur nicht lesbar".to_string())?;
    let sig_arr: [u8; 64] = sig_bytes
        .as_slice()
        .try_into()
        .map_err(|_| "Signaturlänge ungültig".to_string())?;
    let sig = Signature::from_bytes(&sig_arr);

    let (keys, in_dir) = trusted_keys_named(trusted_dir);
    if keys.is_empty() {
        return Err("keine vertrauenswürdigen Schlüssel auf dem Gerät (/etc/ultar/trusted-keys) — Installation abgelehnt".into());
    }
    let Some((name, key)) = keys
        .iter()
        .find(|(_, k)| k.verify(msg.as_bytes(), &sig).is_ok())
    else {
        return Err(
            "Signatur ungültig oder unbekannter Herausgeber — Installation abgelehnt".into(),
        );
    };
    if revoked.revokes(key) || in_dir.revokes(key) {
        return Err(revoke::REVOKED.into());
    }
    Ok(SignedManifest {
        bytes,
        key_id: key_id(key),
        key_fingerprint: key_fingerprint(key),
        key_name: name.clone(),
    })
}

/// Nur-Info (prüft NICHT die Signatur gegen Gerätevertrauen — nur Anzeige).
pub fn info(uap: &Path) -> Result<Manifest, String> {
    let p = read_parts(uap)?;
    toml::from_str(&String::from_utf8_lossy(&p.manifest))
        .map_err(|e| format!("Manifest ungültig: {e}"))
}

// ---------- Installieren ----------

/// Installiert ein Paket — NUR nach erfolgreicher Signaturprüfung.
pub fn install(uap: &Path, trusted_dir: &Path) -> Result<Manifest, String> {
    install_at(uap, trusted_dir, Path::new("/"))
}

/// True for package ids that are safe as a directory name: 1–128 characters of
/// `a-z A-Z 0-9 . _ -`, starting with a letter or digit, without `..`.
pub fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.first().is_some_and(|b| b.is_ascii_alphanumeric())
        && bytes.len() <= 128
        && !id.contains("..")
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Like [`install`], but with `root` in place of `/` (tests, offline images). The signature is
/// verified first; on failure nothing is written. `compat-deb` packages and the service reload
/// need the live system and are only supported with `root` = `/`.
///
/// Revoked keys ([`revoke`]): the image's `revoked.list` in `trusted_dir` and the signed list
/// in force below `root` ([`revoke::STORED_FILE`], verified against `trusted_dir/system`). A
/// package of a revoked key is refused, and so is every package while that list is damaged.
pub fn install_at(uap: &Path, trusted_dir: &Path, root: &Path) -> Result<Manifest, String> {
    let revoked = revoke::on_device(trusted_dir, root)?;
    // one read: what is unpacked is what was verified (before, the file was read a second
    // time after the check – a file changed in between was unpacked unverified)
    let p = open_signed_revoked(uap, trusted_dir, &revoked)?; // harte Sperre
    let m = manifest_of(&p.manifest.bytes)?;
    if !valid_id(&m.id) {
        return Err("Paketkennung ungültig — Installation abgelehnt".into());
    }
    let live = root == Path::new("/");
    let stage = root.join("data/ultar/apps").join(&m.id);

    match m.kind.as_str() {
        "native" => {
            // Dateien direkt ins Wurzeldateisystem (Payload-Pfade sind unter usr/, etc/ … gewurzelt)
            extract_payload_targz(&p.payload, root)?;
        }
        "locale" => install_locale(&p.payload, &root.join(LOCALE_DIR).join(&m.id))?,
        "font" => {
            if !valid_script(&m.id) {
                return Err("font pack id is not a script code (ISO 15924)".into());
            }
            install_locale(&p.payload, &root.join(FONT_DIR).join(&m.id))?
        }
        "compat-deb" => {
            if !live {
                return Err("compat-deb nur auf dem laufenden System installierbar".into());
            }
            // Payload in Staging, enthaltenes .deb im Ubuntu-Bereich installieren
            std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
            extract_payload_targz(&p.payload, &stage)?;
            let deb = find_first_deb(&stage).ok_or("kein .deb im Paket")?;
            let st = std::process::Command::new("/usr/bin/ultar-compat")
                .args(["dpkg", "-i", &deb])
                .status()
                .map_err(|e| format!("ultar-compat: {e}"))?;
            if !st.success() {
                return Err("dpkg-Installation fehlgeschlagen".into());
            }
        }
        _ => {
            std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
            extract_payload_targz(&p.payload, &stage)?;
        }
    }

    // Dienste übernehmen
    if live && !m.services.is_empty() {
        let _ = std::process::Command::new("/usr/bin/ultar-ctl")
            .arg("reload")
            .status();
    }
    // Installationsvermerk
    let installed = root.join("data/ultar/installed");
    let _ = std::fs::create_dir_all(&installed);
    let _ = std::fs::write(
        installed.join(format!("{}.toml", m.id)),
        toml::to_string(&m).unwrap_or_default(),
    );
    Ok(m)
}

/// `true` for an ISO 15924 script code: four ASCII letters, the first upper case (`Hebr`).
fn valid_script(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 4 && b[0].is_ascii_uppercase() && b[1..].iter().all(u8::is_ascii_lowercase)
}

/// A language pack or a font pack (docs/integration/sprachpakete.md): only data, in its own
/// folder `<tag>/` (lang.toml, <part>.ftl) or `<Script>/` (font files, licence), replacing an
/// older version; `ultar-i18n` and the text engine of `ultar-ui` read it at run time.
fn install_locale(payload: &[u8], dir: &Path) -> Result<(), String> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    extract_payload_targz(payload, dir)
}

fn find_first_deb(dir: &Path) -> Option<String> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.extension().map(|x| x == "deb").unwrap_or(false) {
            return Some(p.to_string_lossy().to_string());
        }
    }
    None
}
