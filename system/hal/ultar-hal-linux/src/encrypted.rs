//! The encrypted partitions (LUKS) the Ultar kernel found and does not mount by itself
//! (`kernel/ultar-kern/src/crypt_laufwerk.rs`): the list in `/sys/kernel/ultar/laufwerke`, the
//! raw node with the header (`/dev/ultar/wechsel/<name>`), and handing over the key that opens
//! one. Another kernel has no such file: nothing is listed and nothing opens.

use crate::block::Drives;
use std::io::Write;
use std::path::PathBuf;
use ultar_hal::{HalError, HalResult};

/// Where the kernel lists them and takes the key.
const CONTROL: &str = "sys/kernel/ultar/laufwerke";
/// Most entries read.
const MAX: usize = 64;

/// One encrypted partition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncryptedPartition {
    /// The name of its place below `/media` (`<disk>-<first sector>`).
    pub name: String,
    /// Its size in bytes, the header included.
    pub bytes: u64,
    /// The version of LUKS (1 or 2).
    pub version: u8,
    /// Its files are mounted.
    pub open: bool,
    /// On a drive that can be pulled: written once it is open, and it may be formatted.
    pub writable: bool,
}

/// One line of the kernel's list: `<name> <bytes> luks<version> <zu|offen> <rw|ro>`.
fn entry(line: &str) -> Option<EncryptedPartition> {
    let words: Vec<&str> = line.split(' ').collect();
    let [name, bytes, version, state, mode] = words[..] else {
        return None;
    };
    Some(EncryptedPartition {
        name: Some(name).filter(|n| plain(n))?.to_owned(),
        bytes: bytes.parse().ok()?,
        version: version.strip_prefix("luks")?.parse().ok()?,
        open: state == "offen",
        writable: mode == "rw",
    })
}

/// A name that is one part of a path.
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && name != "." && name != ".."
}

impl Drives {
    /// The encrypted partitions that are put in, open or not.
    pub fn encrypted(&self) -> Vec<EncryptedPartition> {
        let text = std::fs::read_to_string(self.root().join(CONTROL)).unwrap_or_default();
        text.lines().take(MAX).filter_map(entry).collect()
    }

    /// The raw node of a closed encrypted partition (its header is read there).
    pub fn encrypted_node(&self, name: &str) -> PathBuf {
        self.root().join("dev/ultar/wechsel").join(name)
    }

    /// Hands the kernel the master key of the encrypted partition `name`: its data begins at
    /// byte `offset` and is encrypted in blocks of `block` bytes. The kernel mounts what is in
    /// it. `NotFound`: nothing in it that the kernel can show; `Disconnected`: pulled out.
    pub fn open_encrypted(
        &self,
        name: &str,
        (offset, block): (u64, u32),
        key: &[u8],
    ) -> HalResult<()> {
        if !plain(name) || name.contains(char::is_whitespace) {
            return Err(HalError::InvalidArgument);
        }
        let mut line = format!("auf {name} {offset} {block} ").into_bytes();
        line.reserve_exact(key.len() * 2);
        for byte in key {
            let hex = |n: u8| b"0123456789abcdef"[usize::from(n & 15)];
            line.extend([hex(byte >> 4), hex(*byte)]);
        }
        let done = self.order(&line);
        line.fill(0);
        std::hint::black_box(&line);
        done
    }

    /// Closes the encrypted partition `name` again: its files are unmounted and the kernel
    /// forgets its key. `Busy`: one of its files is still open, and it stays as it is.
    pub fn close_encrypted(&self, name: &str) -> HalResult<()> {
        if !plain(name) || name.contains(char::is_whitespace) {
            return Err(HalError::InvalidArgument);
        }
        self.order(format!("zu {name}").as_bytes())
    }

    /// One write is one order to the kernel.
    fn order(&self, line: &[u8]) -> HalResult<()> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(self.root().join(CONTROL));
        let failed = match file.and_then(|mut f| f.write(line)) {
            Ok(_) => return Ok(()),
            Err(e) => e.raw_os_error().unwrap_or(0),
        };
        Err(match rustix::io::Errno::from_raw_os_error(failed) {
            rustix::io::Errno::NODEV => HalError::NotFound,
            rustix::io::Errno::NOENT | rustix::io::Errno::IO => HalError::Disconnected,
            rustix::io::Errno::BUSY => HalError::Busy,
            rustix::io::Errno::ACCESS | rustix::io::Errno::PERM => HalError::PermissionDenied,
            other => HalError::Io(other.raw_os_error()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernels_list_is_read_and_a_key_is_one_order() {
        let root = std::env::temp_dir().join(format!("hal-encrypted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sys/kernel/ultar")).unwrap();
        let drives = Drives::new(&root);
        assert!(drives.encrypted().is_empty(), "another kernel");
        let gone = drives.open_encrypted("usb0-2048", (0, 512), &[1; 32]);
        assert_eq!(gone, Err(HalError::Disconnected));
        let list = "usb0-2048 64424509440 luks2 zu rw\nnvme0n1-4096 1000 luks1 offen ro\n\
                    ../x 1 luks2 zu rw\nkaputt\nusb1-0 x luks2 zu rw\n";
        std::fs::write(root.join(CONTROL), list).unwrap();
        let found = drives.encrypted();
        let stick = EncryptedPartition {
            name: "usb0-2048".into(),
            bytes: 60 << 30,
            version: 2,
            open: false,
            writable: true,
        };
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], stick);
        assert!(found[1].open && !found[1].writable && found[1].version == 1);
        let node = drives.encrypted_node("usb0-2048");
        assert_eq!(node, root.join("dev/ultar/wechsel/usb0-2048"));
        std::fs::write(root.join(CONTROL), "").unwrap();
        let place = (16 << 20, 4096);
        let opened = drives.open_encrypted("usb0-2048", place, &[0xA5, 0x0F]);
        assert_eq!(opened, Ok(()));
        let said = std::fs::read_to_string(root.join(CONTROL)).unwrap();
        assert_eq!(said, "auf usb0-2048 16777216 4096 a50f");
        for bad in ["", "..", "a/b", "a b"] {
            let refused = drives.open_encrypted(bad, place, &[1]);
            assert_eq!(refused, Err(HalError::InvalidArgument), "{bad}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
