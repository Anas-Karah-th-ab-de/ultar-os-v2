//! What a disk says about itself and the commands to erase itself, over the node of the whole disk
//! ([`crate::disks`]): the Ultar kernel builds the few commands itself and answers with the raw
//! bytes of the standard (`kernel/ultar-kern/src/rawpart/platte.rs`); what they mean is the drive
//! service's part. Another kernel refuses the request.
#![allow(unsafe_code)]

use rustix::ioctl::{ioctl, Ioctl, IoctlOutput, Opcode};
use std::ffi::c_void;
use std::fs::File;
use ultar_hal::{HalError, HalResult};

/// One of the kernel's maintenance commands.
const PFLEGE: Opcode = 0x5550_4340;
/// Read the partition table again.
const BLKRRPART: Opcode = 0x125F;

/// What a disk is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// NVMe Identify Controller (4096 bytes) or ATA IDENTIFY DEVICE (512 bytes).
    Identity,
    /// NVMe Identify Namespace (4096 bytes).
    Space,
    /// The NVMe health log (512 bytes), or the ATA SMART data with the verdict's two bytes (514).
    Health,
    /// The NVMe Sanitize status log (512 bytes).
    Sanitize,
}

/// How a disk erases itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelfErase {
    /// NVMe Format, user data.
    FormatData,
    /// NVMe Format, the disk's key.
    FormatKey,
    /// NVMe Sanitize, all blocks.
    SanitizeBlocks,
    /// NVMe Sanitize, the disk's key.
    SanitizeKey,
    /// ATA Security Erase.
    AtaErase,
    /// ATA Security Erase, enhanced.
    AtaEnhanced,
}

/// `[command, kind, address of the buffer, its bytes]`, as the kernel reads it.
struct Order<'a> {
    words: [u64; 4],
    buffer: &'a mut [u8],
}

// SAFETY: the kernel reads the four words and writes at most `words[3]` bytes to `words[2]`; both
// are set from `buffer` in `as_ptr` and live as long as the call.
unsafe impl Ioctl for Order<'_> {
    type Output = usize;
    const IS_MUTATING: bool = true;

    fn opcode(&self) -> Opcode {
        PFLEGE
    }

    fn as_ptr(&mut self) -> *mut c_void {
        self.words[2] = self.buffer.as_mut_ptr() as u64;
        self.words[3] = self.buffer.len() as u64;
        self.words.as_mut_ptr().cast()
    }

    // SAFETY: only the number the kernel returned is read.
    unsafe fn output_from_ptr(out: IoctlOutput, _: *mut c_void) -> rustix::io::Result<usize> {
        Ok(usize::try_from(out).unwrap_or(0))
    }
}

/// The command without an argument that reads the table again.
struct ReadTable;

// SAFETY: this command has no argument.
unsafe impl Ioctl for ReadTable {
    type Output = ();
    const IS_MUTATING: bool = false;

    fn opcode(&self) -> Opcode {
        BLKRRPART
    }

    fn as_ptr(&mut self) -> *mut c_void {
        std::ptr::null_mut()
    }

    // SAFETY: nothing is read.
    unsafe fn output_from_ptr(_: IoctlOutput, _: *mut c_void) -> rustix::io::Result<()> {
        Ok(())
    }
}

fn order(disk: &File, command: u64, kind: u64, buffer: &mut [u8]) -> HalResult<usize> {
    let words = [command, kind, 0, 0];
    // SAFETY: see `Order`.
    unsafe { ioctl(disk, Order { words, buffer }) }.map_err(|e| match e {
        rustix::io::Errno::BUSY => HalError::Busy,
        rustix::io::Errno::BADF | rustix::io::Errno::ACCESS => HalError::PermissionDenied,
        rustix::io::Errno::NOTTY | rustix::io::Errno::OPNOTSUPP | rustix::io::Errno::INVAL => {
            HalError::NotSupported
        }
        other => HalError::Io(other.raw_os_error()),
    })
}

/// Asks the disk behind `disk` (its whole node) for `what`; the bytes it gave.
pub fn ask(disk: &File, what: Ask) -> HalResult<Vec<u8>> {
    let command = match what {
        Ask::Identity => 1,
        Ask::Space => 2,
        Ask::Health => 3,
        Ask::Sanitize => 4,
    };
    let mut buffer = vec![0; 4096];
    let len = order(disk, command, 0, &mut buffer)?;
    buffer.truncate(len);
    Ok(buffer)
}

/// The disk begins to erase itself; `disk` is open for writing. Everything on it is lost.
pub fn erase(disk: &File, how: SelfErase) -> HalResult<()> {
    let kind = match how {
        SelfErase::FormatData => 1,
        SelfErase::FormatKey => 2,
        SelfErase::SanitizeBlocks => 3,
        SelfErase::SanitizeKey => 4,
        SelfErase::AtaErase => 5,
        SelfErase::AtaEnhanced => 6,
    };
    order(disk, 5, kind, &mut []).map(|_| ())
}

/// Whether the disk still erases itself (a Sanitize goes on behind it: [`Ask::Sanitize`]).
pub fn erasing(disk: &File) -> HalResult<bool> {
    order(disk, 6, 0, &mut []).map(|n| n == 1)
}

/// The kernel reads the disk's partition table again and mounts what it finds. No writer of the
/// disk may be open.
pub fn read_table_again(disk: &File) -> HalResult<()> {
    // SAFETY: see `ReadTable`.
    unsafe { ioctl(disk, ReadTable) }.map_err(|e| match e {
        rustix::io::Errno::BUSY => HalError::Busy,
        other => HalError::Io(other.raw_os_error()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_file_answers_none_of_it() {
        let path = std::env::temp_dir().join(format!("hal-care-{}", std::process::id()));
        std::fs::write(&path, b"content").unwrap();
        let open = File::options().read(true).write(true).open(&path);
        let file = open.unwrap();
        for what in [Ask::Identity, Ask::Space, Ask::Health, Ask::Sanitize] {
            assert_eq!(ask(&file, what), Err(HalError::NotSupported), "{what:?}");
        }
        assert_eq!(
            erase(&file, SelfErase::FormatData),
            Err(HalError::NotSupported)
        );
        assert_eq!(erasing(&file), Err(HalError::NotSupported));
        assert!(read_table_again(&file).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"content");
        std::fs::remove_file(&path).unwrap();
    }
}
