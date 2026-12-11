//! The ALSA control ioctls (`include/uapi/sound/asound.h`) on byte buffers of the
//! structures' exact sizes: the 64-bit layout (x86_64, aarch64) or the 32-bit one (armv7, the
//! RK3128 TV box), where `long` and pointers are 4 bytes. Only one structure
//! holds a pointer the kernel follows: `pids` of `ELEM_LIST`. [`elem_count`] passes it null
//! with `space = 0`; [`elem_list`] points it at a borrowed slice and derives `space` from the
//! slice's length, so the kernel never writes past it.
#![allow(unsafe_code)]

use rustix::ioctl::{ioctl, opcode, Getter, Updater};
use std::os::fd::AsFd;

/// Bytes of a C `long` (and of a pointer): 8 on 64-bit targets, 4 on 32-bit ones.
pub const LONG: usize = std::mem::size_of::<std::ffi::c_long>();
const _: () = assert!(LONG == std::mem::size_of::<usize>(), "long and pointers alike");

/// `struct snd_ctl_elem_id`: what [`elem_list`] writes per element.
pub const ID_SIZE: usize = 64;

/// `struct snd_ctl_card_info`.
pub const CARD_INFO_SIZE: usize = 376;
/// `struct snd_ctl_elem_list` (4 counters, the `pids` pointer, 50 reserved bytes, padded).
pub const LIST_SIZE: usize = if LONG == 8 { 80 } else { 72 };
/// `struct snd_ctl_elem_info`.
pub const INFO_SIZE: usize = 272;
/// `struct snd_ctl_elem_value` (id, `indirect`, the value union of 128 longs, a timespec,
/// reserved bytes up to 128 with it).
pub const VALUE_SIZE: usize = if LONG == 8 { 1224 } else { 712 };
/// Offset of the values in `snd_ctl_elem_value` (after the id and `indirect`, 8-aligned).
pub const VALUES_AT: usize = 72;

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
    // offset = 0 (from the first element), space at 4, pids at 16 (a pointer of LONG bytes)
    buf[4..8].copy_from_slice(&space.to_ne_bytes());
    let pids = (ids.as_mut_ptr() as usize).to_ne_bytes();
    buf[16..16 + LONG].copy_from_slice(&pids);
    // SAFETY: size from the opcode. `pids` points to `ids`, which is mutably borrowed for the
    // whole call, and `space * ID_SIZE <= ids.len()`: the kernel writes at most `space` ids of
    // `ID_SIZE` bytes there and nothing else outside `buf`.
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
        if LONG == 8 {
            assert_eq!(ELEM_LIST as u64, 0xC050_5510);
            assert_eq!(ELEM_READ as u64, 0xC4C8_5512);
            assert_eq!(ELEM_WRITE as u64, 0xC4C8_5513);
        } else {
            // the 32-bit values of asound.h (armv7: alsa-lib's SNDRV_CTL_IOCTL_* there)
            assert_eq!(ELEM_LIST as u64, 0xC048_5510);
            assert_eq!(ELEM_READ as u64, 0xC2C8_5512);
            assert_eq!(ELEM_WRITE as u64, 0xC2C8_5513);
        }
        assert_eq!(ELEM_INFO as u64, 0xC110_5511);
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
