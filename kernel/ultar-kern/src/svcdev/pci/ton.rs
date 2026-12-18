//! Sound bridge of a device handle: the sound card's driver (Intel HDA) runs as a process, the
//! node `/dev/ultar/pcm` (`svcdev/pcm.rs`) stays in the kernel. A second place serves a USB sound
//! card of a USB host controller's driver process: its node is `/dev/ultar/pcm-usb0`
//! (`mic-usb0` for one that only records), so a headset never hides the built-in card; unplugged,
//! the process takes it away (`UPCI_SND_DETACH`). The node with its rights, its single opener
//! and its format (48 kHz, 16 bit, stereo interleaved, little endian).
//!
//! The process announces the card (`UPCI_SND_ATTACH`), asks whether a program holds the streams
//! (`UPCI_SND_STATE`), fetches what that program wrote (`UPCI_SND_FETCH`) into its device's
//! output ring and hands over what the card recorded (`UPCI_SND_DELIVER`). Bit 62 of the handle's
//! `read` mask says that something changed for the process: a program opened or closed the node,
//! or wrote sound.
//!
//! What crosses is plain sample bytes: only lengths are checked here (whole frames, bounded
//! queues). The kernel queue in front of the process holds at most 80 ms; the process runs at most
//! 120 ms ahead of the card – together the 200 ms the node promised before. The card outlives its
//! process: while nobody drives it the node stays, `open` gives `ENODEV`, and a writer that holds
//! it waits until the restarted process takes the queue again.

use super::super::{EAGAIN, EBUSY, EFAULT, EINVAL, ENODEV};
use super::{key, Bound, EACCES, PENDING};
use crate::proc;
use crate::syscall::with;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

/// Announce the card; argument bit 0: it records (a way from a microphone or line in).
pub const UPCI_SND_ATTACH: u64 = 0x5550_430c;
/// Fetch sound to play; argument `buffer | capacity << 48`. Returns the bytes (whole frames),
/// `-EAGAIN` while none waits.
pub const UPCI_SND_FETCH: u64 = 0x5550_430d;
/// Hand over recorded sound; argument `buffer | length << 48` (whole frames). Returns the length.
pub const UPCI_SND_DELIVER: u64 = 0x5550_430e;
/// Returns bit 0 set while a program holds the streams (the process runs them only then).
pub const UPCI_SND_STATE: u64 = 0x5550_430f;
/// The card of this handle is gone (a USB sound card unplugged): its node goes.
pub const UPCI_SND_DETACH: u64 = 0x5550_4316;
/// Places: the HDA card behind `/dev/ultar/pcm`, the USB card behind `/dev/ultar/pcm-usb0`.
pub const HDA: usize = 0;
pub const USB: usize = 1;
/// Argument bits of `UPCI_SND_ATTACH`: the card records; (USB only) it has no output.
const ATTACH_RECORDS: u64 = 1;
const ATTACH_NO_OUTPUT: u64 = 2;
/// Bit of the `read` mask: a program opened, closed or wrote.
pub const SND_BIT: u64 = 1 << 62;

/// Bytes waiting for the process at most (80 ms at 192 000 bytes/s).
pub const OUT_MAX: usize = 15_360;
/// Recorded bytes kept at most (≈ 341 ms); a reader that falls further behind loses the oldest.
const IN_MAX: usize = 65_536;
/// Largest single fetch or delivery.
const MAX_IO: usize = 65_536;

/// Why the node cannot be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No card, or no process drives it now.
    Gone,
    /// A program holds it.
    Busy,
}

/// The card behind a driver process.
struct Card {
    /// `bus << 8 | device << 3 | function`.
    addr: u16,
    id: String,
    /// Slot of the handle that drives the card, plus one; 0: nobody.
    holder: AtomicUsize,
    records: AtomicBool,
    /// It plays (a USB card that only records takes what is written and plays nothing).
    plays: AtomicBool,
    /// A program holds `/dev/ultar/pcm`.
    open: AtomicBool,
    out: Mutex<VecDeque<u8>>,
    inn: Mutex<VecDeque<u8>>,
    /// Bytes played and recorded through the bridge, recorded bytes dropped.
    played: AtomicU64,
    recorded: AtomicU64,
    lost: AtomicU64,
}

impl Card {
    /// Tells the driver process that something changed.
    fn nudge(&self) {
        let h = self.holder.load(Ordering::Acquire);
        if h != 0 {
            PENDING[h - 1].fetch_or(SND_BIT, Ordering::AcqRel);
            key(h - 1).changed(crate::kernspeed::Src::Geraet);
        }
    }
}

static CARDS: [Mutex<Option<Arc<Card>>>; 2] = [Mutex::new(None), Mutex::new(None)];

fn card(i: usize) -> Option<Arc<Card>> {
    CARDS.get(i)?.lock().clone()
}

// ------------------------------------------------------------------ the node's side

/// Whether card `i` announced itself (the node exists, also while its process restarts).
pub fn present(i: usize) -> bool {
    card(i).is_some()
}

/// Whether the USB card's node is `pcm-usb0` (it plays) rather than `mic-usb0`; `None`: no card.
pub fn usb_plays() -> Option<bool> {
    card(USB).map(|c| c.plays.load(Ordering::Relaxed))
}

/// Opens the streams of card `i` for one program.
pub fn open(i: usize) -> Result<(), Refused> {
    let c = card(i).ok_or(Refused::Gone)?;
    if c.holder.load(Ordering::Acquire) == 0 {
        return Err(Refused::Gone);
    }
    if c.open.swap(true, Ordering::AcqRel) {
        return Err(Refused::Busy);
    }
    c.out.lock().clear();
    c.inn.lock().clear();
    c.nudge();
    Ok(())
}

/// The program let go: the process stops the streams.
pub fn close(i: usize) {
    if let Some(c) = card(i) {
        c.open.store(false, Ordering::Release);
        c.out.lock().clear();
        c.inn.lock().clear();
        c.nudge();
    }
}

/// Queues sound; returns the bytes taken (whole frames, 0 while the queue is full).
pub fn write(i: usize, data: &[u8]) -> usize {
    let Some(c) = card(i) else { return 0 };
    if !c.plays.load(Ordering::Relaxed) {
        return data.len() & !3;
    }
    let mut q = c.out.lock();
    let n = data.len().min(OUT_MAX.saturating_sub(q.len())) & !3;
    q.extend(&data[..n]);
    drop(q);
    if n > 0 {
        c.nudge();
    }
    n
}

/// Reads recorded sound (whole frames).
pub fn read(i: usize, out: &mut [u8]) -> usize {
    let Some(c) = card(i) else { return 0 };
    let mut q = c.inn.lock();
    let n = out.len().min(q.len()) & !3;
    for (o, b) in out[..n].iter_mut().zip(q.drain(..n)) {
        *o = b;
    }
    n
}

/// Whether recorded sound waits.
pub fn readable(i: usize) -> bool {
    card(i).is_some_and(|c| c.inn.lock().len() >= 4)
}

/// Whether the queue has room.
pub fn writable(i: usize) -> bool {
    card(i).is_some_and(|c| c.out.lock().len() + 4 <= OUT_MAX)
}

// ------------------------------------------------------------------ the process's side

/// The place and card the handle `b` drives.
fn of(b: &Bound) -> Option<(usize, Arc<Card>)> {
    (0..CARDS.len()).find_map(|i| card(i).filter(|c| c.holder.load(Ordering::Acquire) == b.slot + 1).map(|c| (i, c)))
}

fn attach(b: &Bound, arg: u64) -> i64 {
    // an HDA controller (class 04, subclass 03) becomes the sound node, a USB host controller
    // (0c/03) the node of the USB card behind it; nothing else
    let (i, most) = match (b.dev.class, b.dev.subclass) {
        (0x04, 0x03) => (HDA, ATTACH_RECORDS),
        (0x0c, 0x03) => (USB, ATTACH_RECORDS | ATTACH_NO_OUTPUT),
        _ => return -EACCES,
    };
    if arg & !most != 0 || arg == ATTACH_NO_OUTPUT {
        return -EINVAL;
    }
    let addr = (b.dev.bus as u16) << 8 | (b.dev.dev as u16) << 3 | b.dev.func as u16;
    let mut slot = CARDS[i].lock();
    let c = match slot.as_ref() {
        Some(c) if c.addr != addr => return -EBUSY,
        Some(c) => c.clone(),
        None => {
            let c = Arc::new(Card {
                addr,
                id: b.dev.id(),
                holder: AtomicUsize::new(0),
                records: AtomicBool::new(false),
                plays: AtomicBool::new(true),
                open: AtomicBool::new(false),
                out: Mutex::new(VecDeque::new()),
                inn: Mutex::new(VecDeque::new()),
                played: AtomicU64::new(0),
                recorded: AtomicU64::new(0),
                lost: AtomicU64::new(0),
            });
            *slot = Some(c.clone());
            c
        }
    };
    drop(slot);
    if c.holder.compare_exchange(0, b.slot + 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return -EBUSY;
    }
    c.records.store(arg & ATTACH_RECORDS != 0, Ordering::Relaxed);
    c.plays.store(arg & ATTACH_NO_OUTPUT == 0, Ordering::Relaxed);
    crate::kprintln!(
        "[pci-griff] {} -> /dev/ultar/{} ({}, treiberprozess, tonbruecke)",
        b.dev.id(),
        match (i, arg & ATTACH_NO_OUTPUT != 0) {
            (HDA, _) => "pcm",
            (_, false) => "pcm-usb0",
            _ => "mic-usb0",
        },
        match (arg & ATTACH_RECORDS != 0, arg & ATTACH_NO_OUTPUT != 0) {
            (true, false) => "ausgabe und eingabe",
            (false, _) => "nur ausgabe",
            (true, true) => "nur eingabe",
        }
    );
    // a program that held the node across a restart: the new process starts the streams
    if c.open.load(Ordering::Acquire) {
        c.nudge();
    }
    0
}

fn fetch(c: &Card, arg: u64) -> i64 {
    let (buf, cap) = (arg & ((1 << 48) - 1), ((arg >> 48) as usize).min(MAX_IO) & !3);
    let mut q = c.out.lock();
    if q.is_empty() {
        return -EAGAIN;
    }
    let n = cap.min(q.len()) & !3;
    if n == 0 {
        return -EINVAL;
    }
    let data: Vec<u8> = q.drain(..n).collect();
    drop(q);
    if !with(|p| proc::write_user(p.space(), buf, &data)).unwrap_or(false) {
        // put it back in front: nothing is lost by a bad buffer
        let mut q = c.out.lock();
        data.iter().rev().for_each(|&x| q.push_front(x));
        return -EFAULT;
    }
    c.played.fetch_add(n as u64, Ordering::Relaxed);
    // room in the queue: a writer that waited may go on
    proc::device_wake();
    n as i64
}

fn deliver(c: &Card, arg: u64) -> i64 {
    let (buf, len) = (arg & ((1 << 48) - 1), (arg >> 48) as usize);
    if len == 0 || len > MAX_IO || len % 4 != 0 {
        return -EINVAL;
    }
    let Some(data) = with(|p| proc::read_user(p.space(), buf, len)).flatten() else { return -EFAULT };
    if !c.open.load(Ordering::Acquire) {
        return len as i64;
    }
    let mut q = c.inn.lock();
    q.extend(&data);
    let over = q.len().saturating_sub(IN_MAX);
    if over > 0 {
        // whole frames: IN_MAX and every delivery are multiples of 4
        q.drain(..over);
        c.lost.fetch_add(over as u64, Ordering::Relaxed);
    }
    drop(q);
    c.recorded.fetch_add(len as u64, Ordering::Relaxed);
    proc::device_wake();
    len as i64
}

/// The bridge's `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    if req == UPCI_SND_ATTACH {
        return Some(attach(b, arg));
    }
    if !matches!(req, UPCI_SND_FETCH | UPCI_SND_DELIVER | UPCI_SND_STATE | UPCI_SND_DETACH) {
        return None;
    }
    let Some((i, c)) = of(b) else { return Some(-ENODEV) };
    Some(match req {
        UPCI_SND_FETCH => fetch(&c, arg),
        UPCI_SND_DELIVER => deliver(&c, arg),
        UPCI_SND_DETACH => {
            // the node goes; a program that holds it gets ENODEV (the card is no longer found)
            let mut slot = CARDS[i].lock();
            if slot.as_ref().is_some_and(|x| Arc::ptr_eq(x, &c)) {
                *slot = None;
            }
            drop(slot);
            crate::kprintln!("[pci-griff] {} -> tonkarte abgemeldet", b.dev.id());
            proc::device_wake();
            0
        }
        _ => c.open.load(Ordering::Acquire) as i64,
    })
}

/// The handle in `slot` is gone: its card waits without driver, what was queued is dropped.
pub fn detach(slot: usize) {
    for i in 0..CARDS.len() {
        if let Some(c) = card(i) {
            if c.holder.compare_exchange(slot + 1, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                c.out.lock().clear();
                c.inn.lock().clear();
            }
        }
    }
}

/// Line of `/proc/ultar/pci-griffe` for the card behind a driver process.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    for c in (0..CARDS.len()).filter_map(card) {
        let state = match (c.holder.load(Ordering::Acquire) != 0, c.open.load(Ordering::Acquire)) {
            (false, _) => "ohne-treiber",
            (true, true) => "spielt",
            (true, false) => "bereit",
        };
        let _ = writeln!(
            out,
            "ton {} {state} abgespielt:{} aufgenommen:{} verworfen:{}",
            c.id,
            c.played.load(Ordering::Relaxed),
            c.recorded.load(Ordering::Relaxed),
            c.lost.load(Ordering::Relaxed)
        );
    }
}
