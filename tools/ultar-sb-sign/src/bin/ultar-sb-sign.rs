//! ultar-sb-sign – Secure Boot signing through the external signer (no private key here).
//!
//!   ultar-sb-sign authenticode --in <efi> --out <efi> --cert <db.crt> --key ext:<name>
//!   ultar-sb-sign digest <efi>                       Authenticode SHA-256 of an unsigned image (hex)
//!   ultar-sb-sign cert --cn <name> [--org <org>] --key ext:<name> --usage authority|signing --days <n>
//!                      [--issuer-cert <crt> --issuer-key ext:<name>] --out <crt>    (PEM; self-signed without issuer)
//!   ultar-sb-sign public ext:<name>                  Ed25519: 64 hex digits; RSA: hex of the SubjectPublicKeyInfo
//!
//! The signer program is the one in ULTAR_SIGNER (system/core/ultar-signer). docs/archiv/integration/secure-boot.md.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::io::Read;
use std::process::ExitCode;
use ultar_sb_sign::rsakey::RsaSigner;
use ultar_sb_sign::{authenticode, pe, x509};

const MAX_IMAGE: u64 = 256 * 1024 * 1024;

fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(String::as_str)
}

fn need<'a>(args: &'a [String], name: &str) -> Result<&'a str, String> {
    opt(args, name).ok_or_else(|| format!("{name} <value> missing"))
}

fn read(path: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let mut out = Vec::new();
    f.by_ref()
        .take(max + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("{path}: {e}"))?;
    if out.len() as u64 > max {
        return Err(format!("{path}: larger than {max} bytes"));
    }
    Ok(out)
}

fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    let tmp = format!("{path}.part");
    std::fs::write(&tmp, data).map_err(|e| format!("{tmp}: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{path}: {e}"))
}

fn random_serial() -> Result<[u8; 16], String> {
    let mut s = [0u8; 16];
    getrandom::getrandom(&mut s).map_err(|e| format!("random source: {e}"))?;
    s[0] &= 0x7f;
    s[0] |= 0x01;
    Ok(s)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn cert(args: &[String]) -> Result<String, String> {
    let key = RsaSigner::open(need(args, "--key")?)?;
    let usage = match need(args, "--usage")? {
        "authority" => x509::Usage::Authority,
        "signing" => x509::Usage::Signing,
        u => return Err(format!("--usage {u}: authority or signing")),
    };
    let days: u64 = need(args, "--days")?
        .parse()
        .ok()
        .filter(|d| (1..=36_500).contains(d))
        .ok_or("--days: 1..36500")?;
    let issuer = match (opt(args, "--issuer-cert"), opt(args, "--issuer-key")) {
        (Some(c), Some(k)) => Some((x509::parse(&read(c, 64 * 1024)?)?, RsaSigner::open(k)?)),
        (None, None) => None,
        _ => return Err("--issuer-cert and --issuer-key go together".into()),
    };
    let serial = random_serial()?;
    let start = now().saturating_sub(3600);
    let req = x509::Request {
        common_name: need(args, "--cn")?,
        organization: opt(args, "--org"),
        spki: key.spki(),
        serial: &serial,
        not_before: start,
        not_after: start + days * 86_400,
        usage,
    };
    let der = match &issuer {
        Some((cert, ikey)) => x509::build(&req, Some(cert), ikey)?,
        None => x509::build(&req, None, &key)?,
    };
    let out = need(args, "--out")?;
    write_new(out, x509::pem(&der, "CERTIFICATE").as_bytes())?;
    Ok(format!("certificate {out}"))
}

fn run(args: &[String]) -> Result<String, String> {
    match args.first().map(String::as_str) {
        Some("authenticode") => {
            let input = read(need(args, "--in")?, MAX_IMAGE)?;
            let cert = x509::parse(&read(need(args, "--cert")?, 64 * 1024)?)?;
            let key = RsaSigner::open(need(args, "--key")?)?;
            let signed = authenticode::sign_image(&input, &cert, &key)?;
            let out = need(args, "--out")?;
            write_new(out, &signed)?;
            Ok(format!("signed {out} ({} bytes)", signed.len()))
        }
        Some("digest") => {
            let path = args.get(1).ok_or("digest <efi>")?;
            let img = pe::prepare(&read(path, MAX_IMAGE)?).map_err(|e| e.to_string())?;
            Ok(ultar_signer::hex_encode(
                &pe::digest(&img).map_err(|e| e.to_string())?,
            ))
        }
        Some("cert") => cert(args),
        Some("public") => {
            let spec = args.get(1).ok_or("public ext:<name>")?;
            let name = ultar_signer::external_name(spec).ok_or("public ext:<name>")?;
            let spki = ultar_signer::public_spki(name).map_err(|e| e.to_string())?;
            Ok(
                match spki.strip_prefix(&ultar_signer::ED25519_SPKI_PREFIX[..]) {
                    Some(raw) if raw.len() == 32 => ultar_signer::hex_encode(raw),
                    _ => ultar_signer::hex_encode(&spki),
                },
            )
        }
        _ => Err("usage: see the head of tools/ultar-sb-sign/src/bin/ultar-sb-sign.rs".into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("ultar-sb-sign: {e}");
            ExitCode::FAILURE
        }
    }
}
