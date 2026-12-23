//! The start-image commands of `uverity-mk` (`kern-*`): signature, certificate, key, check, length.

use super::{gpt_part, open, read_at, signing_key, write_at, Args};
use std::fs::{File, OpenOptions};
use std::io::Write;
use ultar_verity::{hex, kerncert, kernsig, pe};

/// The start image's region: (file, offset, length). A plain file (no `--part`/`--offset`) is the
/// whole file; a partition of a disk image is the partition.
fn kern_region(a: &Args, write: bool) -> Result<(File, u64, u64, bool), String> {
    let (mut f, off) = open(a, write)?;
    let plain = a.get("--part").is_none() && a.get("--offset").is_none();
    let len = match a.get("--part") {
        Some(name) => gpt_part(&mut f, name)?.1,
        None => f.metadata().map_err(|e| e.to_string())?.len() - off,
    };
    Ok((f, off, len, plain))
}

fn kern_role(a: &Args) -> Result<kernsig::Role, String> {
    let name = a.get("--role").ok_or("--role kernel|rescue missing")?;
    kernsig::Role::from_name(name)
        .filter(|r| *r != kernsig::Role::System)
        .ok_or_else(|| format!("--role {name}: kernel or rescue"))
}

/// The certificate for `kern-sign`: `--cert <file>` (it must name the subkey `key` and allow
/// `role` at `version`), else one of `key` for itself.
pub fn kern_cert_for(
    a: &Args,
    role: kernsig::Role,
    version: u64,
    key: &ultar_signer::Ed25519Key,
) -> Result<[u8; kerncert::CERT_LEN], String> {
    let public = key.public();
    let Some(path) = a.get("--cert") else {
        return kerncert::certificate_by(&public, &public, role.bit(), 0, u64::MAX, |m| {
            key.sign(m)
        })
        .map_err(|e| e.to_string());
    };
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let cert: [u8; kerncert::CERT_LEN] = bytes
        .try_into()
        .map_err(|_| format!("{path}: not a {}-byte certificate", kerncert::CERT_LEN))?;
    let c = kerncert::Cert::parse(&cert).map_err(|e| format!("{path}: {}", e.text()))?;
    if c.subkey != public {
        return Err(format!("{path} certifies another key than --key"));
    }
    c.allows(role, version)
        .map_err(|e| format!("{path}: {} (version {version})", e.text()))?;
    Ok(cert)
}

pub fn kern_sign(a: &Args) -> Result<String, String> {
    let role = kern_role(a)?;
    let version = a.num("--version")?.ok_or("--version missing")?;
    let key = signing_key(a.get("--key").ok_or("--key missing")?)?;
    let cert = kern_cert_for(a, role, version, &key)?;
    let (mut f, off, len, plain) = kern_region(a, true)?;
    let head = read_at(&mut f, off, len.min(pe::HEADER_READ as u64) as usize)?;
    let image_len = pe::image_len(&head, pe::MACHINE).map_err(|e| format!("no PE image: {e:?}"))?;
    if image_len + kernsig::TRAILER_LEN as u64 > len && !plain {
        return Err(format!(
            "no room for the signature: image {image_len} + {} > {len}",
            kernsig::TRAILER_LEN
        ));
    }
    if image_len > len {
        return Err(format!(
            "the file ends inside the image ({len} < {image_len})"
        ));
    }
    let image = read_at(&mut f, off, image_len as usize)?;
    let t = kernsig::trailer_by(&image, role, version, &cert, |m| key.sign(m))
        .map_err(|e| e.to_string())?;
    write_at(&mut f, off + image_len, &t)?;
    if plain {
        f.set_len(off + image_len + t.len() as u64)
            .map_err(|e| e.to_string())?;
    }
    f.sync_all().map_err(|e| e.to_string())?;
    Ok(format!(
        "{} signed: image {image_len} bytes, version {version}, key {}",
        role.name(),
        hex::encode(&kernsig::key_id(&key.public()))
    ))
}

/// The public key of `--sub`: 64 hex digits, a secret key file, or `ext:<name>`.
fn sub_public(arg: &str) -> Result<[u8; 32], String> {
    let mut key = [0u8; 32];
    if hex::decode_into(arg, &mut key) {
        return Ok(key);
    }
    Ok(signing_key(arg)?.public())
}

fn roles_text(mask: u8) -> String {
    use kernsig::Role::{Kernel, Rescue, System};
    let names: Vec<&str> = [Kernel, Rescue, System]
        .into_iter()
        .filter(|r| mask & r.bit() != 0)
        .map(kernsig::Role::name)
        .collect();
    names.join(",")
}

pub fn kern_cert(a: &Args) -> Result<String, String> {
    let root = signing_key(a.get("--root").ok_or("--root missing")?)?;
    let sub = sub_public(a.get("--sub").ok_or("--sub missing")?)?;
    let list = a.get("--roles").ok_or("--roles missing")?;
    let roles = kerncert::roles_from_names(list)
        .ok_or("--roles: kernel, rescue, kernel,rescue or system")?;
    let from = a.num("--from")?.ok_or("--from missing")?;
    let until = a.num("--until")?.ok_or("--until missing")?;
    if from > until {
        return Err("--from is above --until".into());
    }
    let out = a.get("--out").ok_or("--out missing")?;
    let cert = kerncert::certificate_by(&root.public(), &sub, roles, from, until, |m| root.sign(m))
        .map_err(|e| e.to_string())?;
    std::fs::write(out, cert).map_err(|e| format!("{out}: {e}"))?;
    Ok(format!(
        "certificate: roles {}, versions {from}..={until}, subkey {}, root {}",
        roles_text(roles),
        hex::encode(&kernsig::key_id(&sub)),
        hex::encode(&kernsig::key_id(&root.public()))
    ))
}

pub fn kern_keygen(a: &Args) -> Result<String, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let out = a.get("--out").ok_or("--out missing")?;
    let mut secret = [0u8; 32];
    getrandom::getrandom(&mut secret).map_err(|e| format!("random source: {e}"))?;
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(out)
        .map_err(|e| format!("{out}: {e}"))?;
    writeln!(f, "{}", hex::encode(&secret)).map_err(|e| format!("{out}: {e}"))?;
    let public = kernsig::public_key(&secret);
    Ok(format!(
        "public {} id {}",
        hex::encode(&public),
        hex::encode(&kernsig::key_id(&public))
    ))
}

pub fn kern_check(a: &Args) -> Result<String, String> {
    let role = kern_role(a)?;
    let (mut f, off, len, _) = kern_region(a, false)?;
    let head = read_at(&mut f, off, len.min(pe::HEADER_READ as u64) as usize)?;
    let image_len = pe::image_len(&head, pe::MACHINE)
        .map_err(|_| kernsig::KernSigError::Image.text().to_string())?;
    let end = (image_len + kernsig::TRAILER_LEN as u64).min(len);
    let region = read_at(&mut f, off, end as usize)?;
    let keys = kernsig::Keys::builtin(a.flag("--lab"));
    let s = kernsig::check(&region, role, keys.as_slice()).map_err(|e| e.text().to_string())?;
    Ok(format!(
        "{} ok: image {} bytes, version {}, key {}, certificate roles {} versions {}..={} root {}",
        role.name(),
        s.len,
        s.version,
        hex::encode(&s.key_id),
        roles_text(s.roles),
        s.valid_from,
        s.valid_until,
        hex::encode(&s.root_id)
    ))
}

pub fn kern_len(a: &Args) -> Result<String, String> {
    let (mut f, off, len, _) = kern_region(a, false)?;
    let head = read_at(&mut f, off, len.min(pe::HEADER_READ as u64) as usize)?;
    let image_len = pe::image_len(&head, pe::MACHINE).map_err(|e| format!("no PE image: {e:?}"))?;
    if image_len > len {
        return Err(format!(
            "the file ends inside the image ({len} < {image_len})"
        ));
    }
    let signed = pe::cert_table(&head, pe::MACHINE)
        .map_err(|e| format!("no PE image: {e:?}"))?
        .is_some();
    let behind = (len - image_len).min(kernsig::TRAILER_LEN as u64) as usize;
    let tail = read_at(&mut f, off + image_len, behind)?;
    Ok(format!(
        "{image_len} authenticode={} after={}",
        if signed { "yes" } else { "no" },
        after_text(&tail)
    ))
}

/// What lies behind a PE image: nothing, the zeroed place of a start-image trailer, or data.
fn after_text(tail: &[u8]) -> &'static str {
    if tail.is_empty() {
        "end"
    } else if tail.iter().all(|&b| b == 0) {
        "zero"
    } else {
        "data"
    }
}
