//! uverity-sign — Release-Werkzeug: erzeugt und prüft /ultar/verity.sig für stage0
//! (Format in `ultar_secure::signed`). Schlüsseldateien wie bei `uupdate-sign`: eine Hex-Zeile.
//! Aufrufe:
//!   uverity-sign sign   --conf verity.conf --key <geheim|ext:name> --out verity.sig [--lab]
//!     (ext:<name>: ein Schlüssel des Signierprogramms in ULTAR_SIGNER – ein Schlüsseldienst, docs/archiv/integration/delivery.md)
//!   uverity-sign verify --conf verity.conf --sig verity.sig [--key <oeffentlich>] [--lab]
//!   uverity-sign pubkey --key <geheim>
//! `verify` ohne --key prüft gegen die in dieses Werkzeug (und in stage0) eingebauten Schlüssel;
//! --lab nimmt den Entwicklungsschlüssel dazu. `sign --lab` erlaubt eine conf ohne state_dev.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use ultar_secure::counter::read_bounded;
use ultar_secure::signed::{self, PublicKey};
use ultar_secure::verity::parse_cfg;

const USAGE: &str =
    "usage: uverity-sign sign --conf <verity.conf> --key <secret> --out <verity.sig> [--lab]
       uverity-sign verify --conf <verity.conf> --sig <verity.sig> [--key <public>] [--lab]
       uverity-sign pubkey --key <secret>";
const MAX_KEY_FILE: u64 = 4096;

fn value<'a>(args: &'a [String], name: &str) -> Result<&'a str, String> {
    optional(args, name).ok_or_else(|| format!("missing {name} <value>"))
}

fn optional<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(String::as_str)
}

fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn read(path: &str, max: u64) -> Result<Vec<u8>, String> {
    match read_bounded(Path::new(path), max) {
        Ok(Some(bytes)) => Ok(bytes),
        Ok(None) => Err(format!("{path}: no such file")),
        Err(e) => Err(format!("{path}: {e}")),
    }
}

fn read_keys(path: &str) -> Result<Vec<[u8; 32]>, String> {
    let bytes = read(path, MAX_KEY_FILE)?;
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(signed::parse_keys)
        .filter(|keys| !keys.is_empty())
        .ok_or_else(|| format!("{path}: not a key file (64 hex digits per line)"))
}

fn read_secret(path: &str) -> Result<[u8; 32], String> {
    match read_keys(path)?.as_slice() {
        [secret] => Ok(*secret),
        _ => Err(format!("{path}: a secret key file holds exactly one key")),
    }
}

fn sign(args: &[String]) -> Result<String, String> {
    let conf_path = value(args, "--conf")?;
    let conf = read(conf_path, signed::MAX_CONF as u64)?;
    let cfg = std::str::from_utf8(&conf)
        .ok()
        .and_then(parse_cfg)
        .ok_or_else(|| {
            format!("{conf_path}: data_dev, hash_dev, roothash or a number is missing")
        })?;
    if cfg.rollback_index.is_none() {
        return Err(format!("{conf_path}: rollback_index=<number> is missing"));
    }
    if cfg.state_dev.is_none() && !flag(args, "--lab") {
        return Err(format!(
            "{conf_path}: state_dev=<device> is missing (a shipped stage0 refuses that; --lab signs it anyway)"
        ));
    }
    let key = ultar_signer::Ed25519Key::open(value(args, "--key")?, read_secret)?;
    let public = key.public();
    let sig = signed::seal_with(&conf, &public, |m| key.sign(m))
        .map_err(|e| e.to_string())?
        .ok_or("the configuration is empty or too large")?;
    signed::verify(&conf, Some(&sig), &[public]).map_err(|e| e.to_string())?;
    let out = value(args, "--out")?;
    let mut file = std::fs::File::create(out).map_err(|e| format!("{out}: {e}"))?;
    file.write_all(&sig)
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("{out}: {e}"))?;
    Ok(format!(
        "wrote {out} (key id {})",
        hex::encode(signed::key_id(&public))
    ))
}

fn verify(args: &[String]) -> Result<String, String> {
    let conf = read(value(args, "--conf")?, signed::MAX_CONF as u64)?;
    let sig = read(value(args, "--sig")?, signed::MAX_SIG as u64)?;
    let keys: Vec<PublicKey> = match optional(args, "--key") {
        Some(path) => read_keys(path)?,
        None => signed::trusted_keys(flag(args, "--lab")),
    };
    let checked = signed::verify(&conf, Some(&sig), &keys).map_err(|e| e.to_string())?;
    Ok(format!("ok rollback_index={}", checked.rollback_index))
}

fn pubkey(args: &[String]) -> Result<String, String> {
    let key = ultar_signer::Ed25519Key::open(value(args, "--key")?, read_secret)?;
    Ok(hex::encode(key.public()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or_default();
    let result = match args.first().map(String::as_str) {
        Some("sign") => sign(rest),
        Some("verify") => verify(rest),
        Some("pubkey") => pubkey(rest),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("uverity-sign: {e}");
            ExitCode::FAILURE
        }
    }
}
