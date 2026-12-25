//! What the account service does on a device: the device is registered with the account and its
//! device key vouches for the mesh key (`docs/archiv/DEVICE-IDENTITY.md` §4.1), so the relay takes it.

use super::{or, within, Outcome};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_cloud::{Client, DeviceHome};

/// The account's token, as `--relay-token-file`.
pub const TOKEN: &str = "marke";
/// The statement, as `--binding-file`.
pub const BINDING: &str = "beglaubigung";
/// The public mesh key, as `--public-key-file`.
pub const KEY: &str = "schluessel.pub";
/// How long the statement holds.
const DAYS: u64 = 30;

/// The device's own account files.
pub fn home(dir: &Path) -> DeviceHome {
    DeviceHome::new(dir.join("konto"))
}

/// A new account; the password is made up here and used once.
pub fn register(url: &str, user: &str) -> Outcome<String> {
    let password: u128 = rand::random();
    let client = Client::new(url, None);
    or(client.register(user, &format!("{password:x}")), "register")
}

fn put(file: PathBuf, text: &str) -> Outcome<()> {
    let new = file.with_extension("neu");
    or(std::fs::write(&new, text), "write")?;
    or(std::fs::rename(&new, &file), "rename")
}

/// Registers the device and writes the statement for the mesh key in [`KEY`].
pub fn enter(dir: &Path, url: &str, name: &str) -> Outcome<()> {
    let token = or(std::fs::read_to_string(dir.join(TOKEN)), TOKEN)?;
    let client = Client::new(url, Some(token.trim().to_owned()));
    let home = home(dir);
    or(home.register_number(&client, name, None), "register_number")?;
    state(dir, &home)
}

/// The statement for the mesh key in [`KEY`] with a device key of its own: no server knows this
/// device. What a stand-in beside a real device needs (`tools/kern-test/geraet-gegenstelle.sh`):
/// the other side keeps the device key it was paired with, and refuses the device without it.
pub fn vouch(dir: &Path) -> Outcome<()> {
    let home = home(dir);
    or(home.key_store(), "device key")?;
    state(dir, &home)
}

fn state(dir: &Path, home: &DeviceHome) -> Outcome<()> {
    let key = within(Duration::from_secs(20), || {
        let line = std::fs::read_to_string(dir.join(KEY)).ok()?;
        let key = URL_SAFE_NO_PAD.decode(line.trim()).ok()?;
        <[u8; 32]>::try_from(key).ok()
    });
    let key = key.ok_or("no public mesh key")?;
    let until = ultar_mesh::binding::now() + DAYS * 24 * 60 * 60;
    let line = or(home.mesh_binding(&key, until), "mesh_binding")?;
    put(dir.join(BINDING), &line.ok_or("no device key")?)
}

/// The device key's signature over the channel with the handshake `hash` (64 hex digits).
pub fn sign(home: &DeviceHome, hash: &str) -> Option<String> {
    let byte = |i: usize| u8::from_str_radix(hash.get(2 * i..2 * i + 2)?, 16).ok();
    let bytes: Option<Vec<u8>> = (0..32).map(byte).collect();
    let bytes = <[u8; 32]>::try_from(bytes?).ok()?;
    let proof = home.mesh_channel_proof(&bytes).ok()??;
    Some(URL_SAFE_NO_PAD.encode(proof))
}
