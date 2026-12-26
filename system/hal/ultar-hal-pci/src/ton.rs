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
const UPCI_SND_POSITION: u64 = 0x5550_432d;
const UPCI_SND_NAME: u64 = 0x5550_432e;
/// Bits 16–19 of a request: the process's own number of the card (kernel `svcdev/pci/ton.rs`).
const CARD_SHIFT: u64 = 16;

/// `req` for the process's card number `card` (at most 15).
fn card_req(req: u64, card: u8) -> io::Result<u64> {
    if card > 15 {
        return Err(io::Error::from_raw_os_error(libc::EINVAL));
    }
    Ok(req | (card as u64) << CARD_SHIFT)
}

/// `snd_attach_usb` argument bit: the card has no output (only a microphone).
const NO_OUTPUT: u64 = 2;

/// The directions of a card that programs hold: the driver process runs those and no other – a
/// microphone nobody listens to is off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// A program plays.
    pub plays: bool,
    /// A program records.
    pub records: bool,
}

impl Held {
    /// There is one at all.
    pub fn any(self) -> bool {
        self.plays || self.records
    }
}

/// What the kernel says of a card: bits 0 and 1 the directions, twelve from bit 4 on the choice.
fn state(bits: u64) -> (Held, u16) {
    let held = Held {
        plays: bits & 1 != 0,
        records: bits & 2 != 0,
    };
    (held, (bits >> 4 & 0xfff) as u16)
}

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
    /// `mic-usb0` without `plays`); `records`: it has a microphone. The process's first card.
    pub fn snd_attach_usb(&self, plays: bool, records: bool) -> io::Result<()> {
        self.snd_attach_usb_n(0, plays, records).map(|_| ())
    }

    /// The same for the process's card number `card` (0 … 15; the kernel serves at most four USB
    /// cards and chooses the node number itself): `Ok(N)` – the node is `pcm-usb<N>`
    /// (`mic-usb<N>` without `plays`).
    pub fn snd_attach_usb_n(&self, card: u8, plays: bool, records: bool) -> io::Result<u8> {
        let arg = records as u64 | if plays { 0 } else { NO_OUTPUT };
        self.ioctl(card_req(UPCI_SND_ATTACH, card)?, arg)
            .map(|n| n.min(15) as u8)
    }

    /// The card is gone (a USB sound card unplugged): its node goes.
    pub fn snd_detach(&self) -> io::Result<()> {
        self.snd_detach_n(0)
    }

    /// The same for the process's card number `card`.
    pub fn snd_detach_n(&self, card: u8) -> io::Result<()> {
        self.ioctl(card_req(UPCI_SND_DETACH, card)?, 0).map(|_| ())
    }

    /// The directions programs hold now, and which end of the card somebody chose: bits of
    /// `ultar_hda::ways::Chosen`.
    pub fn snd_state(&self) -> io::Result<(Held, u16)> {
        self.ioctl(UPCI_SND_STATE, 0).map(state)
    }

    /// The directions programs hold of the process's card number `card`.
    pub fn snd_held_n(&self, card: u8) -> io::Result<Held> {
        let bits = self.ioctl(card_req(UPCI_SND_STATE, card)?, 0)?;
        Ok(state(bits).0)
    }

    /// Sound to play, copied into `buf` (whole frames); `None` while none waits.
    pub fn snd_fetch(&self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        self.snd_fetch_n(0, buf)
    }

    /// The same for the process's card number `card`.
    pub fn snd_fetch_n(&self, card: u8, buf: &mut [u8]) -> io::Result<Option<usize>> {
        let cap = (buf.len().min(MAX_SOUND_IO) & !3) as u64;
        if cap == 0 {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        match self.ioctl(
            card_req(UPCI_SND_FETCH, card)?,
            buf.as_mut_ptr() as u64 | cap << 48,
        ) {
            Ok(n) => Ok(Some(n as usize)),
            Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Hands the kernel recorded sound (whole frames, at most [`MAX_SOUND_IO`] bytes).
    pub fn snd_deliver(&self, data: &[u8]) -> io::Result<()> {
        self.snd_deliver_n(0, data)
    }

    /// The same for the process's card number `card`.
    pub fn snd_deliver_n(&self, card: u8, data: &[u8]) -> io::Result<()> {
        if data.is_empty() || data.len() > MAX_SOUND_IO || !data.len().is_multiple_of(4) {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        self.ioctl(
            card_req(UPCI_SND_DELIVER, card)?,
            data.as_ptr() as u64 | (data.len() as u64) << 48,
        )
        .map(|_| ())
    }
}

impl Device {
    /// Says where the card is, in frames since the streams started: the place the next frame
    /// written gets, played, recorded, handed over (or lost). The kernel answers `PCM_POSITION` of
    /// the node with it (echo cancellation of a call).
    pub fn snd_position(&self, place: [u64; 4]) -> io::Result<()> {
        self.snd_position_n(0, place)
    }

    /// The same for the process's card number `card`.
    pub fn snd_position_n(&self, card: u8, place: [u64; 4]) -> io::Result<()> {
        self.ioctl(card_req(UPCI_SND_POSITION, card)?, place.as_ptr() as u64)
            .map(|_| ())
    }

    /// Says who the process's card number `card` is: lines of `ultar_uac::who`, or `ausgang=` and
    /// `eingang=` with the words of `ultar_hda::pins`. The kernel keeps them for `/proc/ultar/ton`.
    pub fn snd_name_n(&self, card: u8, about: &str) -> io::Result<()> {
        let at = about.as_ptr() as u64 | (about.len().min(0xffff) as u64) << 48;
        self.ioctl(card_req(UPCI_SND_NAME, card)?, at).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_number_goes_into_bits_16_to_19_and_card_0_is_the_old_request() {
        assert_eq!(card_req(UPCI_SND_FETCH, 0).unwrap(), UPCI_SND_FETCH);
        assert_eq!(card_req(UPCI_SND_FETCH, 2).unwrap(), 0x5552_430d);
        assert_eq!(card_req(UPCI_SND_ATTACH, 15).unwrap(), 0x555f_430c);
        assert!(card_req(UPCI_SND_STATE, 16).is_err());
    }

    #[test]
    fn a_state_is_the_directions_and_the_choice() {
        let records = Held {
            plays: false,
            records: true,
        };
        assert_eq!(state(0b10), (records, 0));
        assert_eq!(state(0xabc << 4 | 0b10), (records, 0xabc));
        assert_eq!(state(0xf_0000), (Held::default(), 0), "later bits");
    }
}
