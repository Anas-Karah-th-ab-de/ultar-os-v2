//! `/dev/ultar/pcm`: the sound card's running streams for the call service (drivers/gen_hda, or
//! the HDA driver process behind the sound bridge `svcdev/pci/ton.rs`, which goes first when there):
//! 48 kHz, 16 bit, stereo interleaved, little endian.
//!
//! * open: right `SOUND` only; the access mode names the directions: read only records, write only plays, read and
//!   write does both. Each direction has one descriptor at a time (`EBUSY`) and runs only while it is held – nobody
//!   records, and the microphone is off; no sound card: `ENODEV`;
//! * `write`: queues as much as fits (up to 200 ms ahead, whole frames), returns the bytes taken;
//!   nothing fits: waits, or `EAGAIN` with `O_NONBLOCK`;
//! * `read`: the recorded sound that is there (whole frames); nothing: waits, or `EAGAIN`;
//!   a codec without microphone or line in records nothing (`read` waits for ever / `EAGAIN`);
//! * `poll`: `POLLIN` when recorded sound waits, `POLLOUT` when the output has room;
//! * `ioctl` [`PCM_POSITION`]: where the sound is (four `u64` in frames since the node was opened:
//!   the place the next frame written gets, played, recorded, read). `written - played` is the sound
//!   still to come, `recorded - read` what waits for a `read`; `played - recorded` says which frame
//!   the speaker played while the microphone heard a given one (echo cancellation). `EAGAIN`: a
//!   driver process has not said it yet. A direction the descriptor does not have counts from its last opening;
//! * the last close stops the streams of its directions.
//!
//! `/dev/ultar/pcm-usb<N>`: the same for USB sound card N (drivers/gen_xhci/uac.rs: headsets,
//! microphones, a camera's microphone). A card without an output takes what is written and
//! plays nothing; one without a microphone records nothing. The card left: `ENODEV`. Card 0 may
//! also be the one of a USB host controller's driver process (sound bridge, `pci/ton.rs` place
//! `USB`) where the kernel's own USB driver has no card 0.
//!
//! `/dev/ultar/pcm-bild`: the same for the monitor's speakers (HDMI, DisplayPort; drivers/gen_hda/bild.rs), there while a
//! monitor that plays sound shows a picture; it does not open to record (`ENODEV`). The monitor is gone: `ENODEV`.
//!
//! `/dev/ultar/pcm-mono`: the switch that sums both channels into each before they reach the
//! card (accessibility, "mono audio"); for every writer of the streams at once.
//!
//! * open: right `SOUND` only; any number of descriptors; no sound card: `ENODEV`;
//! * `write`: `1` switches it on, `0` off (the first byte counts); anything else `EINVAL`;
//! * `read`: `EINVAL`.
//!
//! `/dev/ultar/pcm-weg`: which end of the built-in card plays and which one hears, where it has a socket beside its
//! speakers or its microphone (`ultar_hda::ways`; what there is and what is in use: `/proc/ultar/ton`). Opened like the
//! mono switch.
//!
//! * `write`: two letters, the first for what plays, the second for what hears: `0` what is plugged in decides (as
//!   from the start), `1` what is built in, `2` the socket, `-` as it is. A choice holds until something is plugged in
//!   or pulled out; anything else `EINVAL`, a card without such ends (AC'97) `ENODEV`;
//! * `read`: `EINVAL`.

use super::pci::ton;
use super::{EAGAIN, EBADF, EBUSY, EFAULT, EINVAL, ENODEV, ENOTTY};
use crate::drivers::gen_hda::{self, bild, PcmError, Position};
use crate::drivers::gen_xhci::uac::{self, UacError};
use crate::proc::{self, FdKind};
use crate::syscall::with;
use alloc::sync::Arc;
use ultar_hda::ways::Wish;
use ultar_ringe::richtung::Dirs;

/// Name below `/dev/`.
pub const NODE: &str = "ultar/pcm";
/// Name below `/dev/` of the mono switch.
pub const MONO_NODE: &str = "ultar/pcm-mono";
/// Name below `/dev/` of the switch between the ends of the built-in card.
pub const ENDS_NODE: &str = "ultar/pcm-weg";
/// Name below `/dev/` of the monitor's speakers.
pub const DISPLAY_NODE: &str = "ultar/pcm-bild";
/// `ioctl` of the streams: where they are, `[u64; 4]` (see [`Position`]).
pub const PCM_POSITION: u64 = 0x5550_5001;
/// Largest single transfer (≈ 0.34 s).
const MAX_IO: usize = 64 * 1024;

/// The open node: the streams, or one of the two switches.
pub struct PcmFd(Card, Dirs);

impl Drop for PcmFd {
    fn drop(&mut self) {
        match self.0 {
            Card::Switch | Card::Ends => {}
            Card::Usb(id) => uac::close(id, self.1),
            Card::Bridge(i) => ton::close(i, self.1),
            Card::Display => bild::close(),
            Card::Kernel => gen_hda::pcm_close(self.1),
        }
    }
}

fn opened(card: Card, dirs: Dirs) -> FdKind {
    FdKind::Pcm(Arc::new(PcmFd(card, dirs)))
}

/// Whether the node exists (a sound card with output is there).
pub fn present() -> bool {
    ton::present(ton::HDA) || gen_hda::pcm_present()
}

/// Opens the node for `dirs` (the caller holds the right).
pub fn open(dirs: Dirs) -> Result<FdKind, i64> {
    if ton::present(ton::HDA) {
        return open_bridge(ton::HDA, dirs);
    }
    match gen_hda::pcm_open(dirs) {
        Ok(()) => Ok(opened(Card::Kernel, dirs)),
        Err(PcmError::Gone) => Err(-ENODEV),
        Err(PcmError::Busy) => Err(-EBUSY),
    }
}

/// The streams of sound bridge place `i`.
fn open_bridge(i: usize, dirs: Dirs) -> Result<FdKind, i64> {
    match ton::open(i, dirs) {
        Ok(()) => Ok(opened(Card::Bridge(i), dirs)),
        Err(ton::Refused::Gone) => Err(-ENODEV),
        Err(ton::Refused::Busy) => Err(-EBUSY),
    }
}

/// Whether USB card `index` is one behind the sound bridge (the kernel's USB driver has none of
/// that number).
pub fn usb_bridged(index: usize) -> bool {
    index < ton::MAX_USB && ton::present(ton::USB + index) && !uac::nodes().iter().any(|n| n.0 == index)
}

/// Opens the node of USB sound card `index` (the caller holds the right).
pub fn open_usb(index: usize, dirs: Dirs) -> Result<FdKind, i64> {
    if usb_bridged(index) {
        return open_bridge(ton::USB + index, dirs);
    }
    match uac::open(index, dirs) {
        Ok(id) => Ok(opened(Card::Usb(id), dirs)),
        Err(UacError::Gone) => Err(-ENODEV),
        Err(UacError::Busy) => Err(-EBUSY),
        Err(UacError::Io) => Err(-super::EIO),
    }
}

/// Opens the node of the monitor's speakers (the caller holds the right).
pub fn open_display(dirs: Dirs) -> Result<FdKind, i64> {
    if !dirs.plays() {
        return Err(-ENODEV);
    }
    match bild::open() {
        Ok(()) => Ok(opened(Card::Display, dirs)),
        Err(PcmError::Gone) => Err(-ENODEV),
        Err(PcmError::Busy) => Err(-EBUSY),
    }
}

/// Opens the mono switch (the caller holds the right); not exclusive, the streams stay as they are.
pub fn open_mono() -> Result<FdKind, i64> {
    open_switch(Card::Switch)
}

/// Opens the switch between the ends of the built-in card, in the same way.
pub fn open_ends() -> Result<FdKind, i64> {
    open_switch(Card::Ends)
}

fn open_switch(switch: Card) -> Result<FdKind, i64> {
    if !present() {
        return Err(-ENODEV);
    }
    Ok(opened(switch, Dirs::NONE))
}

/// Sums the two channels of every whole frame (16 bit little endian, left then right) into both.
pub fn downmix(data: &mut [u8]) {
    for frame in data.chunks_exact_mut(4) {
        let left = i16::from_le_bytes([frame[0], frame[1]]) as i32;
        let right = i16::from_le_bytes([frame[2], frame[3]]) as i32;
        let both = (((left + right) / 2) as i16).to_le_bytes();
        frame.copy_from_slice(&[both[0], both[1], both[0], both[1]]);
    }
}

/// What a read or write on the node needs from the system call.
pub enum Io {
    /// Done: the result.
    Val(i64),
    /// Wait a little and repeat the call.
    Block,
}

/// Which streams a descriptor of these nodes reaches.
#[derive(Clone, Copy)]
enum Card {
    /// The mono switch.
    Switch,
    /// The switch between the ends of the built-in card.
    Ends,
    /// USB sound card (serial number).
    Usb(u64),
    /// A driver process behind the sound bridge (its place).
    Bridge(usize),
    /// The monitor's speakers.
    Display,
    /// The kernel driver (gen-hda, else gen-ac97).
    Kernel,
}

/// `(nonblocking, the streams, their directions)` of the descriptor, if it is one of these nodes.
fn handle(fd: u64) -> Option<(bool, Card, Dirs)> {
    with(|p| match p.fd(fd) {
        Some(d) => match &d.kind {
            FdKind::Pcm(f) => Some((d.flags & 0x800 != 0, f.0, f.1)),
            _ => None,
        },
        None => None,
    })
    .flatten()
}

/// `read` on the node; `None` if `fd` is not it.
pub fn sys_read(fd: u64, buf: u64, n: u64) -> Option<Io> {
    let (nonblock, card, dirs) = handle(fd)?;
    if let Card::Switch | Card::Ends = card {
        return Some(Io::Val(-EINVAL));
    }
    if !dirs.records() {
        return Some(Io::Val(-EBADF));
    }
    let want = (n as usize).min(MAX_IO) & !3;
    if want == 0 {
        return Some(Io::Val(-EINVAL));
    }
    let mut data = alloc::vec![0u8; want];
    let got = match card {
        Card::Usb(id) => match usb_read(id, &mut data) {
            Some(n) => n,
            None => return Some(Io::Val(-ENODEV)),
        },
        Card::Bridge(i) => ton::read(i, &mut data),
        Card::Display => 0,
        _ => gen_hda::pcm_read(&mut data),
    };
    if got == 0 {
        return Some(if nonblock { Io::Val(-EAGAIN) } else { Io::Block });
    }
    if !with(|p| proc::write_user(p.space(), buf, &data[..got])).unwrap_or(false) {
        return Some(Io::Val(-EFAULT));
    }
    Some(Io::Val(got as i64))
}

/// `write` on the node; `None` if `fd` is not it.
pub fn sys_write(fd: u64, buf: u64, n: u64) -> Option<Io> {
    let (nonblock, card, dirs) = handle(fd)?;
    match card {
        Card::Switch => return Some(Io::Val(switch_write(buf, n))),
        Card::Ends => return Some(Io::Val(ends_write(buf, n))),
        _ => {}
    }
    if !dirs.plays() {
        return Some(Io::Val(-EBADF));
    }
    let want = (n as usize).min(MAX_IO) & !3;
    if want == 0 {
        return Some(Io::Val(-EINVAL));
    }
    let Some(mut data) = with(|p| proc::read_user(p.space(), buf, want)).flatten() else {
        return Some(Io::Val(-EFAULT));
    };
    if gen_hda::mono() {
        downmix(&mut data);
    }
    let taken = match card {
        Card::Usb(id) => match usb_write(id, &data) {
            Some(n) => n,
            None => return Some(Io::Val(-ENODEV)),
        },
        Card::Bridge(i) => ton::write(i, &data),
        Card::Display => match bild::write(&data) {
            Some(n) => n,
            None => return Some(Io::Val(-ENODEV)),
        },
        _ => gen_hda::pcm_write(&data),
    };
    if taken == 0 {
        return Some(if nonblock { Io::Val(-EAGAIN) } else { Io::Block });
    }
    Some(Io::Val(taken as i64))
}

/// Recorded sound of USB card `id` (`None`: the card left); the host controller is pumped first.
fn usb_read(id: u64, data: &mut [u8]) -> Option<usize> {
    uac::poll();
    uac::read(id, data).ok()
}

/// Queues sound for USB card `id` (`None`: the card left).
fn usb_write(id: u64, data: &[u8]) -> Option<usize> {
    uac::poll();
    uac::write(id, data).ok()
}

/// `write` on the mono switch: `1` on, `0` off.
fn switch_write(buf: u64, n: u64) -> i64 {
    if n == 0 {
        return -EINVAL;
    }
    let Some(first) = with(|p| proc::read_user(p.space(), buf, 1)).flatten() else {
        return -EFAULT;
    };
    match first.first() {
        Some(b'1') => gen_hda::set_mono(true),
        Some(b'0') => gen_hda::set_mono(false),
        _ => return -EINVAL,
    }
    n as i64
}

/// `write` on the switch between the ends of the built-in card: a letter for what plays, one for what hears.
fn ends_write(buf: u64, n: u64) -> i64 {
    if n < 2 {
        return -EINVAL;
    }
    let Some(said) = with(|p| proc::read_user(p.space(), buf, 2)).flatten() else {
        return -EFAULT;
    };
    let [Some(out), Some(inn)] = [0, 1].map(|i| said.get(i).and_then(|l| Wish::of_letter(*l))) else {
        return -EINVAL;
    };
    let done = if ton::present(ton::HDA) { ton::choose(ton::HDA, out, inn) } else { gen_hda::choose(out, inn) };
    if done { n as i64 } else { -ENODEV }
}

/// `poll` bits of an open node: readable, writable; a direction it does not have is never ready.
pub fn ready(f: &PcmFd) -> (bool, bool) {
    let (readable, writable) = ready_of(f.0);
    (readable && f.1.records(), writable && f.1.plays())
}

fn ready_of(card: Card) -> (bool, bool) {
    match card {
        Card::Usb(id) => {
            uac::poll();
            uac::ready(id)
        }
        Card::Bridge(i) => (ton::readable(i), ton::writable(i)),
        Card::Display => (false, bild::writable()),
        _ => (gen_hda::pcm_readable(), gen_hda::pcm_writable()),
    }
}

/// Where the streams of `card` are, or the error of the call.
fn position(card: Card) -> Result<Position, i64> {
    match card {
        Card::Switch | Card::Ends => Err(-ENOTTY),
        Card::Usb(id) => {
            uac::poll();
            uac::position(id).map_err(|_| -ENODEV)
        }
        Card::Bridge(i) if !ton::present(i) => Err(-ENODEV),
        Card::Bridge(i) => ton::position(i).ok_or(-EAGAIN),
        Card::Display => bild::position().ok_or(-ENODEV),
        Card::Kernel => gen_hda::pcm_position().ok_or(-ENODEV),
    }
}

/// `ioctl` on the node; `None` if `fd` is not it.
pub fn sys_ioctl(fd: u64, req: u64, arg: u64) -> Option<i64> {
    let (_, card, _) = handle(fd)?;
    if req != PCM_POSITION {
        return Some(-ENOTTY);
    }
    let p = match position(card) {
        Ok(p) => p,
        Err(e) => return Some(e),
    };
    let mut out = [0u8; 32];
    for (to, word) in out.chunks_exact_mut(8).zip([p.written, p.played, p.recorded, p.read]) {
        to.copy_from_slice(&word.to_le_bytes());
    }
    let done = with(|p| proc::write_user(p.space(), arg, &out)).unwrap_or(false);
    Some(if done { 0 } else { -EFAULT })
}
