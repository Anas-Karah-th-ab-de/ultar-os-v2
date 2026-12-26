//! A "stick" with signed packs and the keys that are trusted, for the tests of the service.
#![allow(dead_code)]

use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use ultar_modelpack::manifest::{MIN_PART, SUFFIX};
use ultar_modelpack::{Device, Gpu};

/// The folder with the trusted keys: `key`.
pub fn key_dir(root: &Path, key: &SigningKey) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = root.join("keys");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let f = dir.join("store.ed25519");
    std::fs::write(&f, hex::encode(key.verifying_key().to_bytes()) + "\n").unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
    dir
}

/// `len` bytes that differ with `seed`.
pub fn data(len: u64, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed) ^ ((i >> 20) as u8))
        .collect()
}

/// A signed pack `id` with one chat model of `len` bytes on the stick below `root`.
pub fn stick_pack(root: &Path, key: &SigningKey, id: &str, len: u64) -> (PathBuf, Vec<u8>) {
    let stick = root.join("media/usb0-2048/ultar-models");
    std::fs::create_dir_all(&stick).unwrap();
    let chat = data(len, id.len() as u8);
    let mut parts = Vec::new();
    for chunk in chat.chunks(MIN_PART as usize) {
        let sha = hex::encode(Sha256::digest(chunk));
        std::fs::write(stick.join(&sha), chunk).unwrap();
        parts.push(format!("\"{sha}\""));
    }
    let body = format!(
        "format = \"ultar-modelpack-v1\"\nid = \"{id}\"\ntier = \"klein\"\nversion = \"2026.12.15\"\npart_size = {MIN_PART}\n\n[needs]\nram_mb = 3000\n\n[name]\nar = \"m\"\nen = \"Model {id}\"\nde = \"Modell {id}\"\n\n[[file]]\nrole = \"chat\"\nname = \"{id}.gguf\"\nsize = {len}\nsha256 = \"{}\"\nlicence = \"Apache-2.0\"\nparts = [{}]\n",
        hex::encode(Sha256::digest(&chat)),
        parts.join(", ")
    );
    std::fs::write(stick.join(format!("{id}{SUFFIX}")), &body).unwrap();
    let sig = ultar_modelpack::sign::sign(body.as_bytes(), key);
    std::fs::write(stick.join(format!("{id}{SUFFIX}.sig")), sig).unwrap();
    (stick, chat)
}

/// A device every pack suits.
pub fn device() -> Device {
    Device {
        ram_mb: 96_000,
        gpu: Gpu::None,
        free: 1 << 40,
    }
}
