//! The ALSA PCM ioctls (`include/uapi/sound/asound.h`) on byte buffers of the structures'
//! exact sizes (64-bit layout, x86_64 and aarch64 alike). The samples themselves go through
//! `read(2)` and `write(2)` (interleaved access), so no structure used here holds a pointer
//! the kernel would follow. (`READI_FRAMES` is deliberately missing: its frame count is only
//! bounded by the stream's frame size, which a caller could get wrong; `read(2)` on an
//! interleaved stream does the same transfer bounded by the buffer's byte length.)
#![allow(unsafe_code)]

use rustix::ioctl::{ioctl, opcode, Getter, NoArg, Opcode, Updater};
use std::os::fd::AsFd;

/// `struct snd_pcm_hw_params`.
pub const HW_PARAMS_SIZE: usize = 608;

/// `struct snd_pcm_sw_params`.
pub const SW_PARAMS_SIZE: usize = 136;

/// `SNDRV_PCM_IOCTL_HW_PARAMS`.
pub const HW_PARAMS: Opcode = opcode::read_write::<[u8; HW_PARAMS_SIZE]>(b'A', 0x11);
/// `SNDRV_PCM_IOCTL_SW_PARAMS`.
pub const SW_PARAMS: Opcode = opcode::read_write::<[u8; SW_PARAMS_SIZE]>(b'A', 0x13);
/// `SNDRV_PCM_IOCTL_DELAY`: frames queued in a playback stream.
pub const DELAY: Opcode = opcode::read::<i64>(b'A', 0x21);
/// `SNDRV_PCM_IOCTL_PREPARE`.
pub const PREPARE: Opcode = opcode::none(b'A', 0x40);
/// `SNDRV_PCM_IOCTL_DROP`.
pub const DROP: Opcode = opcode::none(b'A', 0x43);
/// `SNDRV_PCM_IOCTL_START`.
pub const START: Opcode = opcode::none(b'A', 0x42);
/// `SNDRV_PCM_IOCTL_DRAIN`.
pub const DRAIN: Opcode = opcode::none(b'A', 0x44);

/// Asks for the parameters in `buf` and gets what the driver chose back.
pub fn hw_params(fd: impl AsFd, buf: &mut [u8; HW_PARAMS_SIZE]) -> rustix::io::Result<()> {
    // SAFETY: size from the opcode; the structure has no pointers.
    unsafe { ioctl(&fd, Updater::<HW_PARAMS, [u8; HW_PARAMS_SIZE]>::new(buf)) }
}

/// Sets the software parameters in `buf` (thresholds, silence) and gets them back.
pub fn sw_params(fd: impl AsFd, buf: &mut [u8; SW_PARAMS_SIZE]) -> rustix::io::Result<()> {
    // SAFETY: size from the opcode (136 bytes); the structure has no pointers.
    unsafe { ioctl(&fd, Updater::<SW_PARAMS, [u8; SW_PARAMS_SIZE]>::new(buf)) }
}

/// Frames the stream holds (negative: an error state the driver reports as a count).
pub fn delay(fd: impl AsFd) -> rustix::io::Result<i64> {
    // SAFETY: the opcode encodes the size of the output, a plain integer.
    unsafe { ioctl(&fd, Getter::<DELAY, i64>::new()) }
}

/// Makes the stream ready (also the way out of an under- or overrun).
pub fn prepare(fd: impl AsFd) -> rustix::io::Result<()> {
    // SAFETY: no argument.
    unsafe { ioctl(&fd, NoArg::<PREPARE>::new()) }
}

/// Stops the stream at once and throws away what it holds.
pub fn drop_stream(fd: impl AsFd) -> rustix::io::Result<()> {
    // SAFETY: no argument.
    unsafe { ioctl(&fd, NoArg::<DROP>::new()) }
}

/// Starts a prepared stream (capture streams do not start on their own before the first read).
pub fn start(fd: impl AsFd) -> rustix::io::Result<()> {
    // SAFETY: no argument.
    unsafe { ioctl(&fd, NoArg::<START>::new()) }
}

/// Plays what the stream holds to the end, then stops it (blocks on a blocking descriptor).
pub fn drain(fd: impl AsFd) -> rustix::io::Result<()> {
    // SAFETY: no argument.
    unsafe { ioctl(&fd, NoArg::<DRAIN>::new()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_and_drain_opcodes_are_the_ones_of_asound_h() {
        assert_eq!(START as u64, 0x4142);
        assert_eq!(DRAIN as u64, 0x4144);
        assert_eq!(SW_PARAMS as u64, 0xC088_4113);
    }

    #[test]
    fn a_regular_file_is_no_pcm_stream() {
        let path = std::env::temp_dir().join(format!("hal-pcmio-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let file = std::fs::File::open(&path).unwrap();
        assert_eq!(start(&file), Err(rustix::io::Errno::NOTTY));
        assert_eq!(drain(&file), Err(rustix::io::Errno::NOTTY));
        assert_eq!(
            sw_params(&file, &mut [0; SW_PARAMS_SIZE]),
            Err(rustix::io::Errno::NOTTY)
        );
        let _ = std::fs::remove_file(&path);
    }
}
