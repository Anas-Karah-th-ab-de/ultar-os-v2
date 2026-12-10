//! The ALSA control ioctls (`include/uapi/sound/asound.h`) on byte buffers of the
//! structures' exact sizes (64-bit layout, x86_64 and aarch64 alike). Only one structure
//! holds a pointer the kernel follows: `pids` of `ELEM_LIST`. [`elem_count`] passes it null
//! with `space = 0`; [`elem_list`] points it at a borrowed slice and derives `space` from the
//! slice's length, so the kernel never writes past it.
#![allow(unsafe_code)]

use rustix::ioctl::{ioctl, opcode, Getter, Updater};
use std::os::fd::AsFd;

// The sizes and offsets here are those of the 64-bit layout (`pids` is 8 bytes wide).
const _: () = assert!(usize::BITS == 64, "64-bit targets only");

/// `struct snd_ctl_elem_id`: what [`elem_list`] writes per element.
pub const ID_SIZE: usize = 64;

/// `struct snd_ctl_card_info`.
pub const CARD_INFO_SIZE: usize = 376;
/// `struct snd_ctl_elem_list`.
pub const LIST_SIZE: usize = 80;
/// `struct snd_ctl_elem_info`.
pub const INFO_SIZE: usize = 272;
/// `struct snd_ctl_elem_value`.
pub const VALUE_SIZE: usize = 1224;

const CARD_INFO: rustix::ioctl::Opcode = opcode::read::<[u8; CARD_INFO_SIZE]>(b'U', 0x01);
const ELEM_LIST: rustix::ioctl::Opcode = opcode::read_write::<[u8; LIST_SIZE]>(b'U', 0x10);
const ELEM_INFO: rustix::ioctl::Opcode = opcode::read_write::<[u8; INFO_SIZE]>(b'U', 0x11);
const ELEM_READ: rustix::ioctl::Opcode = opcode::read_write::<[u8; VALUE_SIZE]>(b'U', 0x12);
const ELEM_WRITE: rustix::ioctl::Opcode = opcode::read_write::<[u8; VALUE_SIZE]>(b'U', 0x13);

/// `SNDRV_CTL_IOCTL_CARD_INFO`.
pub fn card_info(fd: impl AsFd) -> rustix::io::Result<[u8; CARD_INFO_SIZE]> {
    // SAFETY: the opcode encodes the size of the output; the structure has no pointers.
    unsafe { ioctl(fd, Getter::<CARD_INFO, [u8; CARD_INFO_SIZE]>::new()) }
}

/// `SNDRV_CTL_IOCTL_ELEM_LIST` with `space = 0`: the number of elements.
pub fn elem_count(fd: impl AsFd) -> rustix::io::Result<u32> {
    // offset = 0, space = 0, pids = NULL: the kernel fills `count` only.
    let mut buf = [0u8; LIST_SIZE];
    // SAFETY: size from the opcode; `pids` is null and `space` 0, so the kernel
    // writes no element ids anywhere but into this buffer's counters.
    unsafe { ioctl(&fd, Updater::<ELEM_LIST, [u8; LIST_SIZE]>::new(&mut buf)) }?;
    Ok(u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]))
}

/// `SNDRV_CTL_IOCTL_ELEM_LIST` into `ids`: the kernel writes the ids of the first
/// `ids.len() / ID_SIZE` elements (at most `u32::MAX`) as `struct snd_ctl_elem_id` records
/// and returns how many it wrote (`used`).
pub fn elem_list(fd: impl AsFd, ids: &mut [u8]) -> rustix::io::Result<u32> {
    let space = u32::try_from(ids.len() / ID_SIZE).unwrap_or(u32::MAX);
    let mut buf = [0u8; LIST_SIZE];
    // offset = 0 (from the first element), space at 4, pids at 16 (8-byte pointer)
    buf[4..8].copy_from_slice(&space.to_ne_bytes());
    buf[16..24].copy_from_slice(&(ids.as_mut_ptr() as u64).to_ne_bytes());
    // SAFETY: size from the opcode. `pids` points to `ids`, which is mutably borrowed for the
    // whole call, and `space * ID_SIZE <= ids.len()`: the kernel writes at most `space` ids of
    // `ID_SIZE` bytes there and nothing else outside `buf`. 64-bit targets only (see module).
    unsafe { ioctl(&fd, Updater::<ELEM_LIST, [u8; LIST_SIZE]>::new(&mut buf)) }?;
    let used = u32::from_ne_bytes([buf[8], buf[9], buf[10], buf[11]]);
    Ok(used.min(space))
}

/// `SNDRV_CTL_IOCTL_ELEM_INFO` on a prepared `snd_ctl_elem_info`.
pub fn elem_info(fd: impl AsFd, buf: &mut [u8; INFO_SIZE]) -> rustix::io::Result<()> {
    // SAFETY: size from the opcode; the structure has no pointers.
    unsafe { ioctl(&fd, Updater::<ELEM_INFO, [u8; INFO_SIZE]>::new(buf)) }
}

/// `SNDRV_CTL_IOCTL_ELEM_READ` on a prepared `snd_ctl_elem_value`.
pub fn elem_read(fd: impl AsFd, buf: &mut [u8; VALUE_SIZE]) -> rustix::io::Result<()> {
    // SAFETY: size from the opcode; the structure has no pointers.
    unsafe { ioctl(&fd, Updater::<ELEM_READ, [u8; VALUE_SIZE]>::new(buf)) }
}

/// `SNDRV_CTL_IOCTL_ELEM_WRITE` of a filled `snd_ctl_elem_value`.
pub fn elem_write(fd: impl AsFd, buf: &mut [u8; VALUE_SIZE]) -> rustix::io::Result<()> {
    // SAFETY: size from the opcode; the structure has no pointers.
    unsafe { ioctl(&fd, Updater::<ELEM_WRITE, [u8; VALUE_SIZE]>::new(buf)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opcodes_are_the_ones_of_asound_h() {
        assert_eq!(ELEM_LIST as u64, 0xC050_5510);
        assert_eq!(ELEM_INFO as u64, 0xC110_5511);
        assert_eq!(ELEM_READ as u64, 0xC4C8_5512);
        assert_eq!(ELEM_WRITE as u64, 0xC4C8_5513);
        assert_eq!(CARD_INFO as u64, 0x8178_5501);
    }

    #[test]
    fn a_regular_file_is_no_control_device() {
        let path = std::env::temp_dir().join(format!("hal-ctl-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let mut ids = vec![0u8; ID_SIZE * 4];
        assert_eq!(elem_list(&file, &mut ids), Err(rustix::io::Errno::NOTTY));
        // an empty slice asks for no ids at all
        assert!(elem_list(&file, &mut []).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
