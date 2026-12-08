//! Reading a start image and checking its signature before anything of it runs.
//!
//! A kernel partition holds the PE image, right behind it the 256-byte start-image signature
//! (`ultar_verity::kernsig`, `UKS2` with the certificate of its subkey), then anything (the rest of the partition). The loader reads the
//! headers, takes the PE length, reads image + trailer into memory and checks the signature on
//! exactly those bytes; the firmware later gets the checked bytes from the same memory.

use crate::disk::{Disk, DiskError};
use crate::pe;
use ultar_slots::gpt::Entry;
use ultar_slots::layout::KERNEL_IMAGE_MAX_BYTES;
use ultar_verity::kernsig::{self, KernSigError, Role, Signed, TRAILER_LEN};

/// Why a slot's kernel is not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageError {
    /// Reading the partition failed.
    Read,
    /// The partition is larger than the loader can address.
    Size,
    /// The image is larger than [`KERNEL_IMAGE_MAX_BYTES`].
    TooLarge,
    /// The buffer for the image is too small.
    Buffer,
    /// The signature check failed (also: no PE image, no room for the trailer).
    Signature(KernSigError),
    /// The signed version is below the loader's rollback floor ([`crate::floor`]).
    Rollback,
    /// The rollback floor variable is there but unreadable ([`crate::floor::Floor::Unreadable`]).
    FloorUnreadable,
}

impl ImageError {
    /// A short reason (ASCII, for the firmware console).
    pub fn text(self) -> &'static str {
        match self {
            ImageError::Read => "read-error",
            ImageError::Size => "partition-size",
            ImageError::TooLarge => "too-large",
            ImageError::Buffer => "no-memory",
            ImageError::Signature(e) => e.text(),
            ImageError::Rollback => "older-than-floor",
            ImageError::FloorUnreadable => "floor-unreadable",
        }
    }

    /// The image is refused for its version, not for its signature.
    pub fn is_rollback(self) -> bool {
        matches!(self, ImageError::Rollback | ImageError::FloorUnreadable)
    }
}

/// Where the image of a region lies: PE length and the bytes to read (image + trailer rounded
/// up to whole blocks of `block` bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    /// Length of the PE image (what the firmware gets).
    pub len: usize,
    /// Bytes to read from the start of the region.
    pub read: usize,
}

/// The extent of an image from its first bytes `head`, in a region of `region` bytes.
pub fn extent(head: &[u8], region: u64, block: usize) -> Result<Extent, ImageError> {
    let len =
        pe::image_len(head, pe::MACHINE).map_err(|_| ImageError::Signature(KernSigError::Image))?;
    if len > KERNEL_IMAGE_MAX_BYTES {
        return Err(ImageError::TooLarge);
    }
    let end = len + TRAILER_LEN as u64;
    if end > region {
        return Err(ImageError::Signature(KernSigError::Truncated));
    }
    let read = end.div_ceil(block as u64) * block as u64;
    Ok(Extent {
        len: len as usize,
        read: read.min(region) as usize,
    })
}

/// Reads the head of the kernel partition `entry` into `head` and returns the extent.
pub fn kernel_extent<D: Disk>(
    disk: &mut D,
    entry: &Entry,
    head: &mut [u8],
) -> Result<Extent, ImageError> {
    let bs = disk.block_size();
    let part = entry
        .blocks()
        .checked_mul(bs as u64)
        .ok_or(ImageError::Size)?;
    let head_len = (pe::HEADER_READ.min(head.len()) as u64).min(part) as usize / bs * bs;
    disk.read(entry.first_lba, &mut head[..head_len])
        .map_err(|_: DiskError| ImageError::Read)?;
    extent(&head[..head_len], part, bs)
}

/// Reads image + trailer of `entry` (as [`kernel_extent`] found) into `buf` and checks the
/// signature of a slot kernel against `keys`.
pub fn read_kernel<D: Disk>(
    disk: &mut D,
    entry: &Entry,
    ext: Extent,
    buf: &mut [u8],
    keys: &[[u8; 32]],
) -> Result<Signed, ImageError> {
    let area = buf.get_mut(..ext.read).ok_or(ImageError::Buffer)?;
    disk.read(entry.first_lba, area)
        .map_err(|_| ImageError::Read)?;
    check(&buf[..ext.read], ext, Role::Kernel, keys)
}

/// Checks the bytes of a whole image file or region (`bytes` starts with the PE image).
pub fn check(
    bytes: &[u8],
    ext: Extent,
    role: Role,
    keys: &[[u8; 32]],
) -> Result<Signed, ImageError> {
    let end = ext.len + TRAILER_LEN;
    let image = bytes.get(..ext.len).ok_or(ImageError::Buffer)?;
    let trailer = bytes.get(ext.len..end).ok_or(ImageError::Buffer)?;
    kernsig::verify(image, trailer, role, keys).map_err(ImageError::Signature)
}
