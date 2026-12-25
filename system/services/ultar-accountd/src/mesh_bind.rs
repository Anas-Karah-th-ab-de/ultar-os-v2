//! The mesh key bound to this device's key (`docs/archiv/DEVICE-IDENTITY.md` §4.1).
//!
//! The mesh service has a key of its own and cannot sign with the device key, which never
//! leaves this service. So the mesh service publishes its **public** key in a file
//! (`--mesh-key`), this service signs "this mesh key belongs to this device key" and puts
//! the statement into a file the mesh service only reads (`--mesh-binding`, beside the
//! relay token, same folder and group). No bus call is involved.
//!
//! [`MeshBind::sync`] makes the file say what holds now:
//!
//! * no device key (never signed in, or the key was reset because the device was removed
//!   or replaced): the statement is **withdrawn** – devices that kept this device's key
//!   refuse it until it is paired anew;
//! * device key and mesh key known: the statement for exactly these two, holding 90 days
//!   from its signing (OFFEN-PLAN 6.3b, decision of the owner 21.12.2026). A statement in
//!   the file that is for these keys and still holds for more than 60 days is kept as it is;
//!   otherwise a new one is signed – so the file is renewed about every 30 days, and one
//!   copied off this device counts 90 days at most. The service calls [`MeshBind::sync`]
//!   at least every [`RESYNC`];
//! * mesh key not readable (the mesh service has not started yet): the file stays as it
//!   is – the mesh service presents a statement only when it holds for its own key.
//!
//! Asking never creates a device key.

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use ultar_cloud::identity::{mesh_binding_holds, MESH_BINDING_LIFETIME, MESH_BINDING_RENEW_BELOW};
use ultar_cloud::DeviceHome;

/// The longest time between two [`MeshBind::sync`] of the service (six hours): a statement
/// is renewed well before it ends, even while nothing else happens.
pub const RESYNC: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// The time now, Unix seconds.
pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// Largest mesh key file read (a valid one has 44 bytes).
const MAX_KEY_FILE: u64 = 128;

/// Where the mesh key is read and the binding is written.
#[derive(Clone, Debug)]
pub struct MeshBind {
    home: PathBuf,
    mesh_key: Option<PathBuf>,
    binding: Option<PathBuf>,
    group: Option<u32>,
}

/// What [`MeshBind::sync`] left behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// Not set up (no `--mesh-key` or no `--mesh-binding`).
    Off,
    /// The statement for the current device key and mesh key is in the file.
    Written,
    /// There is no usable device key: no statement is in the file.
    Withdrawn,
    /// The mesh key is not known: the file was left as it is.
    Waiting,
    /// The file could not be written or removed.
    Failed,
}

/// The mesh key in `file`: one line, base64url of 32 bytes. Only a small regular file is
/// read, and not through a link: the folder belongs to the mesh service.
fn mesh_key(file: &Path) -> Option<[u8; 32]> {
    let named = fs::symlink_metadata(file).ok()?;
    let mut opened = fs::File::open(file).ok()?;
    let meta = opened.metadata().ok()?;
    let same = named.dev() == meta.dev() && named.ino() == meta.ino();
    if !named.is_file() || !same || meta.len() > MAX_KEY_FILE {
        return None;
    }
    let mut text = String::new();
    Read::by_ref(&mut opened)
        .take(MAX_KEY_FILE)
        .read_to_string(&mut text)
        .ok()?;
    ultar_cloud::identity::decode_fixed(text.trim_end())
}

fn write_whole(path: &Path, bytes: &[u8], group: Option<u32>) -> bool {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
        let _ = std::os::unix::fs::chown(parent, None, group);
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o750));
    }
    let tmp = path.with_extension("new");
    let written = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o640)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| fs::set_permissions(&tmp, fs::Permissions::from_mode(0o640)))
        .and_then(|()| std::os::unix::fs::chown(&tmp, None, group))
        .and_then(|()| fs::rename(&tmp, path));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written.is_ok()
}

fn withdraw(path: &Path) -> Bound {
    match fs::remove_file(path) {
        Ok(()) => Bound::Withdrawn,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Bound::Withdrawn,
        Err(_) => Bound::Failed,
    }
}

impl MeshBind {
    /// `home` is the folder of the device key (`link_cloud::device_home`), `mesh_key` the
    /// file of the mesh service's public key, `binding` where the statement goes and
    /// `group` the group it is readable by (shared only with the mesh service).
    pub fn new(
        home: PathBuf,
        mesh_key: Option<PathBuf>,
        binding: Option<PathBuf>,
        group: Option<u32>,
    ) -> Self {
        Self {
            home,
            mesh_key,
            binding,
            group,
        }
    }

    /// The device key's signature for the mesh channel with the handshake hash `hash` (64 hex
    /// digits; OFFEN-PLAN 6.3b). Empty when there is no device key or the hash is not one.
    pub fn channel_proof(&self, hash: &str) -> String {
        let mut bytes = [0u8; ultar_cloud::identity::CHANNEL_HASH_BYTES];
        let hex_ok = hash.len() == 64
            && hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !hex_ok {
            return String::new();
        }
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hash[2 * i..2 * i + 2], 16).unwrap_or(0);
        }
        let home = DeviceHome::new(self.home.clone());
        match home.mesh_channel_proof(&bytes) {
            Ok(Some(proof)) => ultar_cloud::identity::encode(&proof),
            _ => String::new(),
        }
    }

    /// Makes the binding file say what holds now (see the module documentation). Cheap
    /// enough to run after every call: three small files are read, one is written only
    /// when the statement must be renewed.
    pub fn sync(&self) -> Bound {
        self.sync_at(now())
    }

    /// [`MeshBind::sync`] at the time `now` (Unix seconds).
    pub fn sync_at(&self, now: u64) -> Bound {
        let (Some(key_file), Some(out)) = (&self.mesh_key, &self.binding) else {
            return Bound::Off;
        };
        let home = DeviceHome::new(self.home.clone());
        if !home.has_key() {
            return withdraw(out);
        }
        let Some(mesh) = mesh_key(key_file) else {
            return Bound::Waiting;
        };
        // the statement in the file is kept while it is for these keys and holds long enough
        let kept = fs::read_to_string(out).ok().and_then(|line| {
            let (device, _) = mesh_binding_holds(&line, &mesh, now, MESH_BINDING_RENEW_BELOW)?;
            (home.device_public_key() == Some(device)).then_some(())
        });
        if kept.is_some() {
            return Bound::Written;
        }
        match home.mesh_binding(&mesh, now.saturating_add(MESH_BINDING_LIFETIME)) {
            Ok(Some(line)) => {
                if write_whole(out, line.as_bytes(), self.group) {
                    Bound::Written
                } else {
                    Bound::Failed
                }
            }
            // A device key that cannot be used: in doubt nothing is vouched for.
            Ok(None) | Err(_) => withdraw(out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_cloud::identity::{decode_fixed, encode, MESH_BINDING_LABEL};
    use ultar_cloud::KeyStore;

    struct T {
        dir: tempfile::TempDir,
    }

    impl T {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
            }
        }
        fn home(&self) -> DeviceHome {
            DeviceHome::new(self.dir.path().join("link/device"))
        }
        fn key_file(&self) -> PathBuf {
            self.dir.path().join("mesh/key.pub")
        }
        fn out(&self) -> PathBuf {
            self.dir.path().join("relay/mesh.binding")
        }
        fn bind(&self) -> MeshBind {
            let home = self.dir.path().join("link/device");
            MeshBind::new(home, Some(self.key_file()), Some(self.out()), None)
        }
        fn publish(&self, mesh: &[u8; 32]) {
            fs::create_dir_all(self.key_file().parent().unwrap()).unwrap();
            fs::write(self.key_file(), format!("{}\n", encode(mesh))).unwrap();
        }
        fn device_of_file(&self) -> [u8; 32] {
            let line = fs::read_to_string(self.out()).unwrap();
            let parts: Vec<&str> = line.trim_end().split(' ').collect();
            assert_eq!((parts.len(), parts[0]), (4, MESH_BINDING_LABEL));
            decode_fixed(parts[1]).unwrap()
        }
    }

    fn mode(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn the_channel_proof_is_signed_only_with_a_key_and_for_a_hash() {
        let t = T::new();
        let hash = "33".repeat(32);
        assert_eq!(
            t.bind().channel_proof(&hash),
            "",
            "no device key, none made"
        );
        assert!(!t.dir.path().join("link/device/device.key").exists());
        let device = t.home().key_store().unwrap().public_key().unwrap();
        let proof = t.bind().channel_proof(&hash);
        let sig: [u8; 64] = decode_fixed(&proof).unwrap();
        use ultar_cloud::identity::mesh_channel_holds;
        assert!(mesh_channel_holds(&device, &[0x33; 32], &sig));
        assert!(
            !mesh_channel_holds(&device, &[0x34; 32], &sig),
            "another channel"
        );
        for bad in [
            "",
            "33",
            &"G3".repeat(32),
            &"33".repeat(33),
            &"AB".repeat(32),
        ] {
            assert_eq!(t.bind().channel_proof(bad), "", "{bad}");
        }
    }

    #[test]
    fn a_device_without_a_key_gets_no_binding_and_no_key() {
        let t = T::new();
        t.publish(&[7; 32]);
        assert_eq!(t.bind().sync(), Bound::Withdrawn);
        assert!(!t.out().exists());
        assert!(!t.dir.path().join("link/device/device.key").exists());
        let off = MeshBind::new(t.dir.path().join("link/device"), None, Some(t.out()), None);
        assert_eq!(off.sync(), Bound::Off);
    }

    #[test]
    fn the_binding_is_written_for_the_group_and_follows_both_keys() {
        let t = T::new();
        let device = t.home().key_store().unwrap().public_key().unwrap();
        // the mesh service has not published its key yet: nothing to sign
        assert_eq!(t.bind().sync(), Bound::Waiting);
        assert!(!t.out().exists());
        t.publish(&[7; 32]);
        assert_eq!(t.bind().sync(), Bound::Written);
        assert_eq!(t.device_of_file(), device);
        assert_eq!(mode(&t.out()), 0o640);
        assert_eq!(mode(t.out().parent().unwrap()), 0o750);
        // unchanged: not rewritten
        let first = fs::read(t.out()).unwrap();
        let written = fs::metadata(t.out()).unwrap().ino();
        assert_eq!(t.bind().sync(), Bound::Written);
        assert_eq!(fs::metadata(t.out()).unwrap().ino(), written);
        // another mesh key (its state was replaced): a new statement
        t.publish(&[8; 32]);
        assert_eq!(t.bind().sync(), Bound::Written);
        assert_ne!(fs::read(t.out()).unwrap(), first);
        // the mesh key file is gone for a while: the statement stays
        fs::remove_file(t.key_file()).unwrap();
        assert_eq!(t.bind().sync(), Bound::Waiting);
        assert!(t.out().exists());
    }

    /// 6.3b: the statement holds 90 days from its signing, is kept while more than 60 days
    /// are left and renewed after that; one that ended (or any old one) is replaced.
    #[test]
    fn the_binding_ends_after_ninety_days_and_is_renewed_in_time() {
        let t = T::new();
        t.publish(&[7; 32]);
        t.home().key_store().unwrap();
        let start = 1_800_000_000;
        let day = 24 * 60 * 60;
        let until_of = |t: &T| -> u64 {
            let line = fs::read_to_string(t.out()).unwrap();
            line.trim_end().split(' ').nth(2).unwrap().parse().unwrap()
        };
        assert_eq!(t.bind().sync_at(start), Bound::Written);
        assert_eq!(until_of(&t), start + 90 * day);
        let first = fs::read(t.out()).unwrap();
        // 29 days later: more than 60 days left, kept as it is
        assert_eq!(t.bind().sync_at(start + 29 * day), Bound::Written);
        assert_eq!(fs::read(t.out()).unwrap(), first);
        // counter-check: 30 days later exactly 60 days are left – renewed for 90 days from then
        assert_eq!(t.bind().sync_at(start + 30 * day), Bound::Written);
        assert_eq!(until_of(&t), start + 120 * day);
        // long after its end (the device was off): a fresh one, never the ended one
        assert_eq!(t.bind().sync_at(start + 400 * day), Bound::Written);
        assert_eq!(until_of(&t), start + 490 * day);
        // a statement of the older form without an end is replaced at once
        let v1 = format!(
            "ultar-device-mesh-v1 {} {}\n",
            encode(&[1u8; 32]),
            encode(&[2u8; 64])
        );
        fs::write(t.out(), v1).unwrap();
        assert_eq!(t.bind().sync_at(start + 400 * day), Bound::Written);
        assert_eq!(until_of(&t), start + 490 * day);
        // a statement for another device key in the file is replaced as well
        let other = DeviceHome::new(t.dir.path().join("other"));
        other.key_store().unwrap();
        let foreign = other
            .mesh_binding(&[7; 32], start + 450 * day)
            .unwrap()
            .unwrap();
        fs::write(t.out(), foreign).unwrap();
        assert_eq!(t.bind().sync_at(start + 400 * day), Bound::Written);
        assert_eq!(t.device_of_file(), t.home().device_public_key().unwrap());
    }

    #[test]
    fn a_reset_device_key_withdraws_the_binding_and_a_new_key_gets_a_new_one() {
        let t = T::new();
        t.publish(&[7; 32]);
        let old = t.home().key_store().unwrap().public_key().unwrap();
        assert_eq!(t.bind().sync(), Bound::Written);
        // the device was removed from its account or replaced: its key is forgotten
        t.home().reset().unwrap();
        assert_eq!(t.bind().sync(), Bound::Withdrawn);
        assert!(!t.out().exists());
        // withdrawn even while the mesh key is not readable
        t.home().key_store().unwrap();
        assert_eq!(t.bind().sync(), Bound::Written);
        t.home().reset().unwrap();
        fs::remove_file(t.key_file()).unwrap();
        assert_eq!(t.bind().sync(), Bound::Withdrawn);
        assert!(!t.out().exists());
        // signed in again: a new device key, a new statement
        t.publish(&[7; 32]);
        let new = t.home().key_store().unwrap().public_key().unwrap();
        assert_eq!(t.bind().sync(), Bound::Written);
        assert_eq!(t.device_of_file(), new);
        assert_ne!(new, old);
    }

    #[test]
    fn a_damaged_device_key_or_an_odd_mesh_key_file_vouches_for_nothing() {
        let t = T::new();
        t.publish(&[7; 32]);
        t.home().key_store().unwrap();
        assert_eq!(t.bind().sync(), Bound::Written);
        for bad in ["", "AAAA", &"A".repeat(500), "not base64 !\n"] {
            fs::write(t.key_file(), bad).unwrap();
            assert_eq!(t.bind().sync(), Bound::Waiting, "{bad}");
        }
        // a link in the mesh service's folder is not followed
        let target = t.dir.path().join("elsewhere");
        fs::write(&target, format!("{}\n", encode(&[9u8; 32]))).unwrap();
        fs::remove_file(t.key_file()).unwrap();
        std::os::unix::fs::symlink(&target, t.key_file()).unwrap();
        assert_eq!(t.bind().sync(), Bound::Waiting);
        // a device key that cannot be trusted any more: withdrawn
        t.publish_over_link();
        fs::write(t.dir.path().join("link/device/device.key"), "damaged").unwrap();
        assert_eq!(t.bind().sync(), Bound::Withdrawn);
        assert!(!t.out().exists());
    }

    impl T {
        fn publish_over_link(&self) {
            fs::remove_file(self.key_file()).unwrap();
            self.publish(&[7; 32]);
        }
    }
}
