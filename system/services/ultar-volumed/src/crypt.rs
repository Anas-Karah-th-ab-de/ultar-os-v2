//! Encrypted drives (LUKS2, OFFEN-PLAN 9.9b) and encrypted partitions of other systems (also
//! LUKS1, 9.6a) by their bytes: opening one with the person's password ([`unlock`]), and a new
//! one ([`Sealed`], what a new file system is written through). The formats and the ciphers are
//! `ultar-luks`; the kernel gets the master key, never the password.

use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result as IoResult, Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;
use std::path::Path;
use ultar_hal::HalError;
use ultar_hal_linux::block::Drives;
use ultar_hal_linux::label;
use ultar_luks::{Error as LuksError, Key, Params, Sectors, DATA_OFFSET, SECTOR};

/// Most memory the key derivation of a drive may take: the service's group ends at 1100 MiB
/// (`rootfs/etc/ultar/services/volumed.toml`); `cryptsetup` never asks for more than 1 GiB.
const MOST_MEMORY: u64 = 1056 << 20;
/// Bytes of a block the writer keeps until it is whole.
const BLOCK: usize = 4096;
/// The smallest drive that is encrypted: the header and a small file system behind it.
pub const MIN_SIZE: u64 = DATA_OFFSET + (4 << 20);

/// Why a drive did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnlockError {
    /// The password is wrong.
    Password,
    /// Encrypted in a way this system does not know.
    Unsupported,
    /// Its key derivation takes more memory than there is.
    Memory,
    /// Open, but nothing in it that this system can show.
    NoFiles,
    /// Pulled out, or it cannot be read.
    Gone,
}

fn of_luks(e: LuksError) -> UnlockError {
    match e {
        LuksError::Passphrase => UnlockError::Password,
        LuksError::Memory => UnlockError::Memory,
        LuksError::Io(_) => UnlockError::Gone,
        _ => UnlockError::Unsupported,
    }
}

/// Bytes of memory a program can still take, as the kernel says.
fn free_memory(root: &Path) -> u64 {
    let text = std::fs::read_to_string(root.join("proc/meminfo")).unwrap_or_default();
    let line = text.lines().find_map(|l| l.strip_prefix("MemAvailable:"));
    let kib = line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok());
    kib.map_or(u64::MAX, |k| k.saturating_mul(1024))
}

/// Opens the encrypted partition `name` with `password`: the header is read through the raw
/// node, the kernel gets the key and mounts the files. The label of the file system in it.
pub fn unlock(drives: &Drives, name: &str, password: &str) -> Result<String, UnlockError> {
    let volume = {
        let node = File::open(drives.encrypted_node(name)).map_err(|_| UnlockError::Gone)?;
        let mut read =
            |at: u64, buf: &mut [u8]| -> Result<(), LuksError> { Ok(node.read_exact_at(buf, at)?) };
        let needed = ultar_luks::memory_needed(&mut read).map_err(of_luks)?;
        if needed > MOST_MEMORY || needed > free_memory(drives.root()) {
            return Err(UnlockError::Memory);
        }
        ultar_luks::open_drive(&mut read, password.as_bytes()).map_err(of_luks)?
    };
    // (the node is closed here: the kernel opens no volume whose node is open)
    hand_over(drives, name, (volume.offset, volume.block), &volume.key)
}

/// Gives the kernel the key of the encrypted partition `name`. The label of the file system in it
/// is read before (empty: it has none): without the key its node shows encrypted bytes only.
fn hand_over(
    drives: &Drives,
    name: &str,
    place: (u64, u32),
    key: &[u8],
) -> Result<String, UnlockError> {
    let node = File::open(drives.encrypted_node(name));
    let label = node.map(|node| label_in(&node, place, key));
    match drives.open_encrypted(name, place, key) {
        Ok(()) => Ok(label.unwrap_or_default()),
        Err(HalError::NotFound) => Err(UnlockError::NoFiles),
        Err(HalError::Io(_)) => Err(UnlockError::Unsupported),
        Err(_) => Err(UnlockError::Gone),
    }
}

/// The label of the file system in the volume whose data begins at byte `offset` of `node`,
/// encrypted with `key` in blocks of `block` bytes.
pub(crate) fn label_in(node: &File, (offset, block): (u64, u32), key: &[u8]) -> String {
    let size = u64::from(block);
    let Some(sectors) = Sectors::of(key) else {
        return String::new();
    };
    let found = label::of(&mut |at, buf| {
        // only whole blocks can be decrypted
        let start = at / size * size;
        let skip = (at - start) as usize;
        let mut whole = vec![0; (skip + buf.len()).next_multiple_of(block as usize)];
        let from = offset.checked_add(start);
        let read = from.is_some_and(|from| node.read_exact_at(&mut whole, from).is_ok());
        if read {
            sectors.decrypt_blocks(start / SECTOR, size, &mut whole);
            buf.copy_from_slice(&whole[skip..skip + buf.len()]);
        }
        read
    });
    found.map(|(_, label)| label).unwrap_or_default()
}

/// A new encrypted volume on a drive: what is written goes to the drive encrypted.
pub struct Sealed<'a> {
    drive: &'a mut File,
    /// Where on the drive the volume's data begin (behind its header).
    data: u64,
    sectors: Sectors,
    key: Key,
    /// Bytes of the volume (the drive without the header).
    size: u64,
    at: u64,
    /// The block being changed: its number, its bytes, whether it is to be written.
    held: Option<(u64, Box<[u8; BLOCK]>, bool)>,
}

impl<'a> Sealed<'a> {
    /// Writes the header of a new volume with `password` to `drive` (`size` bytes) and gives
    /// the volume. The keyslot area behind it is empty.
    pub fn new(
        drive: &'a mut File,
        size: u64,
        password: &str,
        params: &Params,
    ) -> IoResult<Sealed<'a>> {
        Sealed::at(drive, (0, size), password, params)
    }

    /// The same in the partition of `size` bytes that begins at byte `start` of a disk.
    pub fn at(
        drive: &'a mut File,
        (start, size): (u64, u64),
        password: &str,
        params: &Params,
    ) -> IoResult<Sealed<'a>> {
        if size < MIN_SIZE {
            return Err(ErrorKind::InvalidInput.into());
        }
        let made = ultar_luks::format(password.as_bytes(), params).map_err(Error::other)?;
        let mut head = made.metadata;
        head.resize(DATA_OFFSET as usize, 0);
        drive.write_all_at(&head, start)?;
        Ok(Sealed {
            drive,
            data: start + DATA_OFFSET,
            sectors: Sectors::from_key(&made.key),
            key: made.key,
            size: (size - DATA_OFFSET) / BLOCK as u64 * BLOCK as u64,
            at: 0,
            held: None,
        })
    }

    /// Bytes of the volume.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Everything is on the drive; the key for the kernel.
    pub fn finish(mut self) -> IoResult<Key> {
        self.flush()?;
        self.drive.sync_all()?;
        Ok(self.key.clone())
    }

    /// Puts the held block on the drive.
    fn settle(&mut self) -> IoResult<()> {
        if let Some((number, bytes, true)) = &mut self.held {
            let at = *number * BLOCK as u64;
            let mut sealed = **bytes;
            self.sectors.encrypt(at / SECTOR, &mut sealed);
            self.drive.write_all_at(&sealed, self.data + at)?;
        }
        if let Some(held) = &mut self.held {
            held.2 = false;
        }
        Ok(())
    }

    /// Holds block `number`; `fresh`: all of it is about to be written, nothing is read.
    fn hold(&mut self, number: u64, fresh: bool) -> IoResult<&mut [u8; BLOCK]> {
        if self.held.as_ref().is_none_or(|h| h.0 != number) {
            self.settle()?;
            let mut bytes = Box::new([0u8; BLOCK]);
            if !fresh {
                let at = number * BLOCK as u64;
                self.drive.read_exact_at(&mut bytes[..], self.data + at)?;
                self.sectors.decrypt(at / SECTOR, &mut bytes[..]);
            }
            self.held = Some((number, bytes, false));
        }
        match &mut self.held {
            Some((_, bytes, _)) => Ok(bytes),
            None => Err(ErrorKind::Other.into()),
        }
    }

    /// How many of `wanted` bytes lie in the block at the current place, and where in it.
    fn piece(&self, wanted: usize) -> (u64, usize, usize) {
        let skip = (self.at % BLOCK as u64) as usize;
        let left = self.size.saturating_sub(self.at).min(BLOCK as u64) as usize;
        let n = wanted.min(BLOCK - skip).min(left);
        (self.at / BLOCK as u64, skip, n)
    }
}

impl Read for Sealed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        let (number, skip, n) = self.piece(buf.len());
        if n > 0 {
            let block = self.hold(number, false)?;
            buf[..n].copy_from_slice(&block[skip..skip + n]);
            self.at += n as u64;
        }
        Ok(n)
    }
}

impl Write for Sealed<'_> {
    fn write(&mut self, data: &[u8]) -> IoResult<usize> {
        let (number, skip, n) = self.piece(data.len());
        // many whole blocks at once go straight through
        let whole = data.len() / BLOCK * BLOCK;
        if skip == 0 && whole > BLOCK && self.at + whole as u64 <= self.size {
            self.settle()?;
            self.held = None;
            let mut sealed = data[..whole].to_vec();
            self.sectors.encrypt(self.at / SECTOR, &mut sealed);
            self.drive.write_all_at(&sealed, self.data + self.at)?;
            self.at += whole as u64;
            return Ok(whole);
        }
        if n == 0 && !data.is_empty() {
            return Err(ErrorKind::StorageFull.into());
        }
        if n > 0 {
            let block = self.hold(number, n == BLOCK)?;
            block[skip..skip + n].copy_from_slice(&data[..n]);
            if let Some(held) = &mut self.held {
                held.2 = true;
            }
            self.at += n as u64;
        }
        Ok(n)
    }

    fn flush(&mut self) -> IoResult<()> {
        self.settle()
    }
}

impl Seek for Sealed<'_> {
    fn seek(&mut self, to: SeekFrom) -> IoResult<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(d) => self.size.checked_add_signed(d),
            SeekFrom::Current(d) => self.at.checked_add_signed(d),
        };
        self.at = at.ok_or(ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// Destroys the keys of the volume on `drive`, when it holds one: whatever was encrypted with
/// them can never be read again.
pub fn destroy(drive: &mut File, size: u64) -> IoResult<()> {
    destroy_at(drive, 0, size)
}

/// The same for the partition of `size` bytes that begins at byte `start` of a disk.
pub fn destroy_at(drive: &mut File, start: u64, size: u64) -> IoResult<()> {
    let mut head = [0u8; 8];
    drive.read_exact_at(&mut head, start)?;
    if ultar_luks::version(&head).is_some() {
        ultar_luks::destroy_keys_at(drive, start, size).map_err(Error::other)?;
    }
    Ok(())
}

/// Opens the volume that was just made on the drive behind the place `name` with its key; the
/// label of the file system in it.
pub fn open_new(drives: &Drives, name: &str, key: &Key) -> Result<String, UnlockError> {
    // (it finds the new header and notes that it waits for its key)
    let _ = drives.mount_by_kernel(name);
    hand_over(drives, name, (DATA_OFFSET, SECTOR as u32), &key[..])
}
