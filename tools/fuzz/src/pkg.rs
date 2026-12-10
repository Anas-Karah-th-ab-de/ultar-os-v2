//! Target `pkg`: app packages (`ultar-pkg`) as the store service and the installer read them.
//!
//! * no flag: the input is a `.uap` file – the outer archive and the signature read piece by
//!   piece (`open_stream`, nothing trusted yet), the older whole-file path (`verify`, `info`), and
//!   when a trusted key signed it (the seed), its payload unpacked;
//! * flag [`PAYLOAD`]: the input after the flags is a payload (gzip tar) unpacked into an empty
//!   folder; nothing may land beside that folder and no link may be made;
//! * flag [`REVOKE`]: the input after the flags is the image's revocation list, a zero byte, the
//!   stored signed list (signature blob, body), loaded as the device loads them.
//!
//! The files live in a folder of this process below the temporary directory.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use ultar_pkg::revoke::{self, RevocationList};
use ultar_pkg::{PayloadLimits, StreamLimits};

/// Flag: a payload.
pub const PAYLOAD: u8 = 2;
/// Flag: a revocation list.
pub const REVOKE: u8 = 4;

const LIMITS: PayloadLimits = PayloadLimits {
    max_bytes: 1 << 20,
    max_entries: 256,
};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// This process's folder, with `keys/fuzz.ed25519` holding the fuzzer's public key.
fn work() -> &'static Path {
    static WORK: OnceLock<PathBuf> = OnceLock::new();
    WORK.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("ultar-fuzz-pkg-{}", std::process::id()));
        let public = ultar_verity::kernsig::public_key(&crate::TEST_SECRET);
        let made = std::fs::create_dir_all(dir.join("keys"))
            .and_then(|()| std::fs::write(dir.join("keys/fuzz.ed25519"), hex(&public) + "\n"));
        if let Err(e) = made {
            eprintln!("ultar-fuzz pkg: {}: {e}", dir.display());
        }
        dir
    })
}

/// Unpacks with `unpack` into `box/out`, then checks that nothing else is in `box` and that no
/// link was made below `out`; removes `box`.
fn contained(unpack: impl FnOnce(&Path)) {
    let sandbox = work().join("box");
    let out = sandbox.join("out");
    let _ = std::fs::remove_dir_all(&sandbox);
    if std::fs::create_dir_all(&out).is_err() {
        return;
    }
    unpack(&out);
    let beside: Vec<_> = std::fs::read_dir(&sandbox)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(beside, ["out"], "the payload wrote beside its folder");
    let mut folders = vec![out];
    while let Some(dir) = folders.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let kind = entry.file_type();
            assert!(
                kind.as_ref().is_ok_and(|k| !k.is_symlink()),
                "the payload made a link: {:?}",
                entry.path()
            );
            if kind.is_ok_and(|k| k.is_dir()) {
                folders.push(entry.path());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&sandbox);
}

fn package(bytes: &[u8]) {
    let uap = work().join("in.uap");
    if std::fs::write(&uap, bytes).is_err() {
        return;
    }
    let keys = work().join("keys");
    if let Ok((_, mut package)) =
        ultar_pkg::open_stream(&uap, &[keys.as_path()], StreamLimits::up_to(16 << 20))
    {
        let _ = (package.payload_len(), package.unpacked_hint());
        contained(|out| {
            let _ = package.unpack_payload(out, LIMITS);
        });
    }
    let _ = ultar_pkg::verify(&uap, &keys);
    let _ = ultar_pkg::info(&uap);
}

/// The image's list (before the first zero byte) and the stored signed list (after it), as the
/// device loads them.
fn revocation(data: &[u8]) {
    let (image_list, stored) =
        data.split_at(data.iter().position(|b| *b == 0).unwrap_or(data.len()));
    let stored = stored.get(1..).unwrap_or_default();
    let _ = RevocationList::parse(stored);
    let (base, kept) = (work().join("revoked.list"), work().join("revoked.signed"));
    if std::fs::write(&base, image_list).is_ok() && std::fs::write(&kept, stored).is_ok() {
        let _ = revoke::load(&base, &kept, &work().join("keys"));
    }
}

/// See the module documentation.
pub fn run(data: &[u8]) {
    let flags = data.first().copied().unwrap_or(0);
    let rest = data.get(1..).unwrap_or_default();
    if flags & REVOKE != 0 {
        revocation(rest);
    } else if flags & PAYLOAD != 0 {
        contained(|out| {
            let _ = ultar_pkg::unpack_app_payload(rest, out, LIMITS);
        });
    } else {
        package(data);
    }
}

/// A package, its payload and a revocation list, all signed with the fuzzer's key.
fn make() -> Result<Vec<Vec<u8>>, String> {
    let dir = work().join("seed");
    let src = dir.join("src");
    let e = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(src.join("bin")).map_err(e)?;
    std::fs::write(src.join("bin/app"), b"#!/bin/sh\necho fuzz\n").map_err(e)?;
    std::fs::write(src.join("README"), b"a file\n").map_err(e)?;
    let manifest = dir.join("ultar-manifest.toml");
    let text = "id = \"org.ultar.fuzz\"\nname = \"Fuzz\"\nversion = \"1.0.0\"\nkind = \"data\"\nexec = \"bin/app\"\n";
    std::fs::write(&manifest, text).map_err(e)?;
    let uap = dir.join("seed.uap");
    let secret = hex(&crate::TEST_SECRET);
    ultar_pkg::pack_and_sign(&manifest, &src, &uap, &secret)?;
    let package = std::fs::read(&uap).map_err(e)?;
    let mut payload = vec![PAYLOAD];
    payload.extend(ultar_pkg::pack_payload(&src)?);
    let revoked_key = hex(&ultar_verity::kernsig::public_key(&[9; 32]));
    let body = revoke::list_body(2, &[&revoked_key]).ok_or("revocation list")?;
    let mut revoked = vec![REVOKE];
    revoked.extend(format!("# image list\nrevoke {revoked_key}\n").into_bytes());
    revoked.push(0);
    revoked.extend(revoke::sign_list_hex(&body, &secret)?.into_bytes());
    revoked.push(b'\n');
    revoked.extend_from_slice(&body);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(vec![package, payload, revoked])
}

/// The seeds (see [`make`]).
pub fn seeds() -> Vec<Vec<u8>> {
    make().unwrap_or_else(|e| {
        eprintln!("ultar-fuzz pkg: seeds: {e}");
        Vec::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_package_is_trusted_and_unpacks() {
        let seeds = seeds();
        assert_eq!(seeds.len(), 3);
        let uap = work().join("test.uap");
        std::fs::write(&uap, &seeds[0]).unwrap();
        let keys = work().join("keys");
        let (_, mut package) =
            ultar_pkg::open_stream(&uap, &[keys.as_path()], StreamLimits::up_to(1 << 20)).unwrap();
        contained(|out| package.unpack_payload(out, LIMITS).unwrap());
        let zero = seeds[2].iter().position(|b| *b == 0).unwrap();
        std::fs::write(work().join("t.list"), &seeds[2][1..zero]).unwrap();
        std::fs::write(work().join("t.signed"), &seeds[2][zero + 1..]).unwrap();
        let revoked =
            revoke::load(&work().join("t.list"), &work().join("t.signed"), &keys).unwrap();
        assert_eq!((revoked.serial(), revoked.len()), (2, 1));
        for s in &seeds {
            run(s);
        }
    }
}
