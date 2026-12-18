//! The sound bridge of a device handle (kernel: `svcdev/pci/ton.rs`): the driver process of an HDA
//! sound controller (or of a USB host controller, for the USB sound card behind it) announces the card, learns whether a program holds `/dev/ultar/pcm`, fetches
//! the sound that program wrote and hands over what the card recorded (48 kHz, 16 bit, stereo
//! interleaved, little endian – whole frames of 4 bytes).

use crate::Device;
use std::io;

const UPCI_SND_ATTACH: u64 = 0x5550_430c;
const UPCI_SND_FETCH: u64 = 0x5550_430d;
const UPCI_SND_DELIVER: u64 = 0x5550_430e;
const UPCI_SND_STATE: u64 = 0x5550_430f;
const UPCI_SND_DETACH: u64 = 0x5550_4316;
/// `snd_attach_usb` argument bit: the card has no output (only a microphone).
const NO_OUTPUT: u64 = 2;

/// Bit of [`Device::wait`]'s mask: a program opened, closed or wrote sound.
pub const SND_PENDING: u64 = 1 << 62;
/// Largest single fetch or delivery.
pub const MAX_SOUND_IO: usize = 65_536;

impl Device {
    /// Announces the device as the sound card; `records`: it has a way in (microphone, line in).
    pub fn snd_attach(&self, records: bool) -> io::Result<()> {
        self.ioctl(UPCI_SND_ATTACH, records as u64).map(|_| ())
    }

    /// Announces the USB sound card behind this host controller (node `/dev/ultar/pcm-usb0`, or
    /// `mic-usb0` without `plays`); `records`: it has a microphone.
    pub fn snd_attach_usb(&self, plays: bool, records: bool) -> io::Result<()> {
        let arg = records as u64 | if plays { 0 } else { NO_OUTPUT };
        self.ioctl(UPCI_SND_ATTACH, arg).map(|_| ())
    }

    /// The card is gone (a USB sound card unplugged): its node goes.
    pub fn snd_detach(&self) -> io::Result<()> {
        self.ioctl(UPCI_SND_DETACH, 0).map(|_| ())
    }

    /// Whether a program holds the streams now.
    pub fn snd_open(&self) -> io::Result<bool> {
        self.ioctl(UPCI_SND_STATE, 0).map(|v| v & 1 != 0)
    }

    /// Sound to play, copied into `buf` (whole frames); `None` while none waits.
    pub fn snd_fetch(&self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        let cap = (buf.len().min(MAX_SOUND_IO) & !3) as u64;
        if cap == 0 {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        match self.ioctl(UPCI_SND_FETCH, buf.as_mut_ptr() as u64 | cap << 48) {
            Ok(n) => Ok(Some(n as usize)),
            Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Hands the kernel recorded sound (whole frames, at most [`MAX_SOUND_IO`] bytes).
    pub fn snd_deliver(&self, data: &[u8]) -> io::Result<()> {
        if data.is_empty() || data.len() > MAX_SOUND_IO || !data.len().is_multiple_of(4) {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        self.ioctl(
            UPCI_SND_DELIVER,
            data.as_ptr() as u64 | (data.len() as u64) << 48,
        )
        .map(|_| ())
    }
}
