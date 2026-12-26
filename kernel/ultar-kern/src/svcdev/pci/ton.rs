//! Sound bridge of a device handle: the sound card's driver (Intel HDA) runs as a process, the
//! node `/dev/ultar/pcm` (`svcdev/pcm.rs`) stays in the kernel. Up to [`MAX_USB`] more places serve
//! the USB sound cards of the USB host controllers' driver processes: node `/dev/ultar/pcm-usb<N>`
//! (`mic-usb<N>` for one that only records), so a headset never hides the built-in card; unplugged,
//! the process takes it away (`UPCI_SND_DETACH`). A process numbers its own cards (bits 16–19 of
//! the request, 0 for the first); the place – and with it `<N>` – is chosen here. Before HW-13 part 2
//! (G1 2026-12-21) there was one USB place: a webcam's microphone took it and a headset behind the
//! same hub stayed without a driver. The node with its rights, its single opener and its format
//! (48 kHz, 16 bit, stereo interleaved, little endian).
//!
//! The process announces the card (`UPCI_SND_ATTACH`), asks which directions programs hold
//! (`UPCI_SND_STATE`: it runs those and no other, a microphone nobody listens to is off), fetches what that program wrote (`UPCI_SND_FETCH`) into its device's
//! output ring and hands over what the card recorded (`UPCI_SND_DELIVER`). Bit 62 of the handle's
//! `read` mask says that something changed for the process: a program opened or closed the node,
//! or wrote sound.
//!
//! Which end of the card somebody chose (`/dev/ultar/pcm-weg`) comes with `UPCI_SND_STATE` too, numbered: a process
//! that was restarted learns it again.
//!
//! Where the sound is (`PCM_POSITION` of the node, for the echo cancellation of a call): the process
//! says after every turn where its card is (`UPCI_SND_POSITION`); the kernel adds its own queues
//! and the time since then.
//!
//! What crosses is plain sample bytes: only lengths are checked here (whole frames, bounded
//! queues). The kernel queue in front of the process holds at most 80 ms; the process runs at most
//! 120 ms ahead of the card – together the 200 ms the node promised before. The card outlives its
//! process: while nobody drives it the node stays, `open` gives `ENODEV`, and a writer that holds
//! it waits until the restarted process takes the queue again.

use super::super::{EAGAIN, EBUSY, EFAULT, EINVAL, ENODEV};
use super::{key, Bound, EACCES, PENDING};
use crate::drivers::gen_hda::Position;
use crate::proc;
use crate::syscall::with;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use spin::Mutex;
use ultar_hda::ways::{Chosen, Wish};
use ultar_ringe::richtung::Dirs;
use ultar_uac::who;

/// Announce the card; argument bit 0: it records (a way from a microphone or line in).
pub const UPCI_SND_ATTACH: u64 = 0x5550_430c;
/// Fetch sound to play; argument `buffer | capacity << 48`. Returns the bytes (whole frames),
/// `-EAGAIN` while none waits.
pub const UPCI_SND_FETCH: u64 = 0x5550_430d;
/// Hand over recorded sound; argument `buffer | length << 48` (whole frames). Returns the length.
pub const UPCI_SND_DELIVER: u64 = 0x5550_430e;
/// Returns the directions programs hold ([`Dirs::bits`]: 1 plays, 2 records); the process runs them only then. From bit 4
/// on which end of the card somebody chose ([`Chosen::bits`]).
pub const UPCI_SND_STATE: u64 = 0x5550_430f;
/// The card of this handle is gone (a USB sound card unplugged): its node goes.
pub const UPCI_SND_DETACH: u64 = 0x5550_4316;
/// Says where the card is; argument: address of four `u64` in frames since the streams started, as in
/// `PCM_POSITION` (`written`, `played`, `recorded`, `read`; `read`: handed over or lost).
pub const UPCI_SND_POSITION: u64 = 0x5550_432d;
/// Says who the card is; argument `address | length << 48`: lines of `ultar_uac::who` (its strings, or what is behind
/// the pins of an HDA codec), for `/proc/ultar/ton`.
pub const UPCI_SND_NAME: u64 = 0x5550_432e;
/// Places: the HDA card behind `/dev/ultar/pcm`; place `USB + N` behind `/dev/ultar/pcm-usb<N>`.
pub const HDA: usize = 0;
pub const USB: usize = 1;
/// USB sound cards behind driver processes at most (the node names the kernel has).
pub const MAX_USB: usize = crate::drivers::gen_xhci::uac::MAX_CARDS;
/// Bits 16–19 of a bridge request: the process's own number of the card (0 = its first).
const CARD_SHIFT: u64 = 16;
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
/// Longest time the card is taken to have gone on since its process last said where it is (ns): a
/// process that stands still must not make the place run away.
const STALE_NS: u64 = 100_000_000;

/// Why the node cannot be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No card, or no process drives it now.
    Gone,
    /// A program holds it.
    Busy,
}

/// Bytes that went through the bridge.
#[derive(Default)]
struct Moved {
    played: AtomicU64,
    recorded: AtomicU64,
    /// Recorded and dropped.
    lost: AtomicU64,
}

/// The card behind a driver process.
struct Card {
    /// `bus << 8 | device << 3 | function`.
    addr: u16,
    /// The driving process's own number of the card (bits 16–19 of its requests).
    local: u8,
    id: String,
    /// Slot of the handle that drives the card, plus one; 0: nobody.
    holder: AtomicUsize,
    records: AtomicBool,
    /// It plays (a USB card that only records takes what is written and plays nothing).
    plays: AtomicBool,
    /// The directions programs hold of its node ([`Dirs::bits`]).
    open: AtomicU8,
    /// Those of them the process has heard of since they were opened: what it says of the others is old.
    told: AtomicU8,
    out: Mutex<VecDeque<u8>>,
    inn: Mutex<VecDeque<u8>>,
    /// Who the process says the card is.
    about: Mutex<String>,
    /// Where the process said its card is, and when (`uptime_ns`; 0: never). Locked after `out`/`inn`.
    /// The third: what programs were told last (`ultar_ringe::lage`: never back).
    place: Mutex<(u64, Position, Position)>,
    moved: Moved,
    /// Which end of it somebody chose ([`Chosen::bits`]).
    chosen: AtomicU16,
}

impl Card {
    /// The directions programs hold.
    fn held(&self) -> Dirs {
        Dirs::from_bits(self.open.load(Ordering::Acquire))
    }

    /// Nothing waits any more in the queues of `dirs`, and their places count from the start.
    fn empty(&self, dirs: Dirs) {
        if dirs.plays() {
            self.out.lock().clear();
        }
        if dirs.records() {
            self.inn.lock().clear();
        }
        let mut place = self.place.lock();
        if dirs.plays() {
            (place.1.written, place.1.played) = (0, 0);
            (place.2.written, place.2.played) = (0, 0);
        }
        if dirs.records() {
            (place.1.recorded, place.1.read) = (0, 0);
            (place.2.recorded, place.2.read) = (0, 0);
        }
    }

    /// Tells the driver process that something changed.
    fn nudge(&self) {
        let h = self.holder.load(Ordering::Acquire);
        if h != 0 {
            PENDING[h - 1].fetch_or(SND_BIT, Ordering::AcqRel);
            key(h - 1).changed(crate::kernspeed::Src::Geraet);
        }
    }
}

static CARDS: [Mutex<Option<Arc<Card>>>; 1 + MAX_USB] = [const { Mutex::new(None) }; 1 + MAX_USB];

fn card(i: usize) -> Option<Arc<Card>> {
    CARDS.get(i)?.lock().clone()
}

// ------------------------------------------------------------------ the node's side

/// Whether card `i` announced itself (the node exists, also while its process restarts).
pub fn present(i: usize) -> bool {
    card(i).is_some()
}

/// Card `i` for `/proc/ultar/ton`: whether it plays, whether it records, who it is.
pub fn about(i: usize) -> Option<(bool, bool, String)> {
    let c = card(i)?;
    let about = c.about.lock().clone();
    Some((c.plays.load(Ordering::Relaxed), c.records.load(Ordering::Relaxed), about))
}

/// Whether USB card `index`'s node is `pcm-usb<index>` (it plays) rather than `mic-usb<index>`;
/// `None`: no such card behind a process.
pub fn usb_plays(index: usize) -> Option<bool> {
    card(USB + index).map(|c| c.plays.load(Ordering::Relaxed))
}

/// Opens the streams `dirs` of card `i` for one program.
pub fn open(i: usize, dirs: Dirs) -> Result<(), Refused> {
    let c = card(i).ok_or(Refused::Gone)?;
    if c.holder.load(Ordering::Acquire) == 0 {
        return Err(Refused::Gone);
    }
    let take = |held| {
        let mut held = Dirs::from_bits(held);
        held.take(dirs).then_some(held.bits())
    };
    let before = c.open.fetch_update(Ordering::AcqRel, Ordering::Acquire, take).map_err(|_| Refused::Busy)?;
    c.told.fetch_and(!dirs.bits(), Ordering::AcqRel);
    c.empty(dirs);
    if before == 0 {
        // nothing ran: what its process said is old
        c.place.lock().0 = 0;
    }
    c.nudge();
    Ok(())
}

/// The program let go: the process stops the streams of its directions.
pub fn close(i: usize, dirs: Dirs) {
    if let Some(c) = card(i) {
        c.open.fetch_and(!dirs.bits(), Ordering::AcqRel);
        c.empty(dirs);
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

/// Where the streams of card `i` are: what its process said, the kernel's queues and the time since.
/// `None`: no card, or its process has not said anything since the node was opened.
pub fn position(i: usize) -> Option<Position> {
    let c = card(i)?;
    let (out, inn) = (c.out.lock(), c.inn.lock());
    let mut place = c.place.lock();
    let (at, mut p, last) = *place;
    if at == 0 {
        return None;
    }
    let ns = crate::arch::uptime_ns().saturating_sub(at).min(STALE_NS);
    let since = ns * 48 / 1_000_000;
    let held = c.held();
    if held.plays() && c.plays.load(Ordering::Relaxed) {
        p.played += since;
        // (the card goes on with silence: what is written next comes after it)
        p.written = p.written.max(p.played) + out.len() as u64 / 4;
    }
    if held.records() && c.records.load(Ordering::Relaxed) {
        // a card records in steps: what was handed over since it was asked is recorded, whatever the clock says
        p.recorded = (p.recorded + since).max(p.read);
        p.read = p.read.saturating_sub(inn.len() as u64 / 4);
    }
    let on = |now, last| ultar_ringe::lage::told(now, last, STALE_NS * 48 / 1_000_000);
    p = Position {
        written: on(p.written, last.written),
        played: on(p.played, last.played),
        recorded: on(p.recorded, last.recorded),
        read: on(p.read, last.read),
    };
    place.2 = p;
    Some(p)
}

/// Somebody chooses which end of card `i` plays and which one hears (`None`: as it is). `false`: no such card.
pub fn choose(i: usize, out: Option<Wish>, inn: Option<Wish>) -> bool {
    let Some(c) = card(i) else { return false };
    let next = |bits| Some(Chosen::of_bits(bits).then(out, inn).bits());
    let _ = c.chosen.fetch_update(Ordering::AcqRel, Ordering::Acquire, next);
    c.nudge();
    true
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

/// The place and card `local` the handle `b` drives.
fn of(b: &Bound, local: u8) -> Option<(usize, Arc<Card>)> {
    (0..CARDS.len()).find_map(|i| card(i).filter(|c| c.holder.load(Ordering::Acquire) == b.slot + 1 && c.local == local).map(|c| (i, c)))
}

/// The USB place for card `local` of the controller at `addr`: the one it had (a restarted process
/// finds its node again), else the first free one whose node number the kernel's own USB driver does
/// not use; `None`: all taken.
fn usb_place(addr: u16, local: u8) -> Option<usize> {
    let had = (USB..USB + MAX_USB).find(|&i| card(i).is_some_and(|c| c.addr == addr && c.local == local));
    had.or_else(|| {
        let kernel = crate::drivers::gen_xhci::uac::nodes();
        (USB..USB + MAX_USB).find(|&i| card(i).is_none() && !kernel.iter().any(|n| n.0 == i - USB))
    })
}

/// Splits a bridge request into its base and the process's card number; `None`: not a bridge
/// request.
pub fn split(req: u64) -> Option<(u64, u8)> {
    let base = req & !(0xf << CARD_SHIFT);
    let known = matches!(base, UPCI_SND_ATTACH | UPCI_SND_FETCH | UPCI_SND_DELIVER | UPCI_SND_STATE | UPCI_SND_DETACH | UPCI_SND_POSITION | UPCI_SND_NAME);
    known.then_some((base, ((req >> CARD_SHIFT) & 0xf) as u8))
}

/// The card in slot `i`: the one this controller already had, else a new one; `None`: the slot
/// belongs to another controller or card number.
fn claim_card(i: usize, addr: u16, local: u8, b: &Bound) -> Option<Arc<Card>> {
    let mut slot = CARDS[i].lock();
    match slot.as_ref() {
        Some(c) if c.addr != addr || c.local != local => None,
        Some(c) => Some(c.clone()),
        None => {
            let c = Arc::new(Card {
                addr,
                local,
                id: b.dev.id(),
                holder: AtomicUsize::new(0),
                records: AtomicBool::new(false),
                plays: AtomicBool::new(true),
                open: AtomicU8::new(0),
                told: AtomicU8::new(0),
                out: Mutex::new(VecDeque::new()),
                inn: Mutex::new(VecDeque::new()),
                about: Mutex::new(String::new()),
                place: Mutex::new((0, Position::default(), Position::default())),
                moved: Moved::default(),
                chosen: AtomicU16::new(0),
            });
            *slot = Some(c.clone());
            Some(c)
        }
    }
}

/// Names the node a driver process now serves.
fn announce(b: &Bound, i: usize, arg: u64) {
    crate::kprintln!(
        "[pci-griff] {} -> /dev/ultar/{} ({}, treiberprozess, tonbruecke)",
        b.dev.id(),
        match (i, arg & ATTACH_NO_OUTPUT != 0) {
            (HDA, _) => String::from("pcm"),
            (_, false) => alloc::format!("pcm-usb{}", i - USB),
            _ => alloc::format!("mic-usb{}", i - USB),
        },
        match (arg & ATTACH_RECORDS != 0, arg & ATTACH_NO_OUTPUT != 0) {
            (true, false) => "ausgabe und eingabe",
            (false, _) => "nur ausgabe",
            (true, true) => "nur eingabe",
        }
    );
}

fn attach(b: &Bound, arg: u64, local: u8) -> i64 {
    // HDA (04/03) and AC'97 (04/01): the sound node; USB host (0c/03): its USB card
    let (i, most) = match (b.dev.class, b.dev.subclass) {
        (0x04, 0x01 | 0x03) => (HDA, ATTACH_RECORDS),
        (0x0c, 0x03) => (USB, ATTACH_RECORDS | ATTACH_NO_OUTPUT),
        _ => return -EACCES,
    };
    if arg & !most != 0 || arg == ATTACH_NO_OUTPUT {
        return -EINVAL;
    }
    let addr = (b.dev.bus as u16) << 8 | (b.dev.dev as u16) << 3 | b.dev.func as u16;
    let i = match i {
        HDA if local != 0 => return -EINVAL,
        HDA => HDA,
        _ => match usb_place(addr, local) {
            Some(p) => p,
            None => return -EBUSY,
        },
    };
    let c = match claim_card(i, addr, local, b) {
        Some(c) => c,
        None => return -EBUSY,
    };
    if c.holder.compare_exchange(0, b.slot + 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return -EBUSY;
    }
    c.records.store(arg & ATTACH_RECORDS != 0, Ordering::Relaxed);
    c.plays.store(arg & ATTACH_NO_OUTPUT == 0, Ordering::Relaxed);
    announce(b, i, arg);
    // a program that held the node across a restart: the new process starts the streams
    if c.held().any() {
        c.nudge();
    }
    // the node's number (`pcm-usb<N>`) for the process's log; the sound node itself: 0
    if i == HDA { 0 } else { (i - USB) as i64 }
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
    c.place.lock().1.written += n as u64 / 4;
    drop(q);
    if !with(|p| proc::write_user(p.space(), buf, &data)).unwrap_or(false) {
        // put it back in front: nothing is lost by a bad buffer
        let mut q = c.out.lock();
        data.iter().rev().for_each(|&x| q.push_front(x));
        let mut place = c.place.lock();
        place.1.written = place.1.written.saturating_sub(n as u64 / 4);
        return -EFAULT;
    }
    c.moved.played.fetch_add(n as u64, Ordering::Relaxed);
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
    if !c.held().records() {
        return len as i64;
    }
    let mut q = c.inn.lock();
    q.extend(&data);
    c.place.lock().1.read += len as u64 / 4;
    let over = q.len().saturating_sub(IN_MAX);
    if over > 0 {
        // whole frames: IN_MAX and every delivery are multiples of 4
        q.drain(..over);
        c.moved.lost.fetch_add(over as u64, Ordering::Relaxed);
    }
    drop(q);
    c.moved.recorded.fetch_add(len as u64, Ordering::Relaxed);
    proc::device_wake();
    len as i64
}

/// The process says where its card is.
fn say_position(c: &Card, arg: u64) -> i64 {
    let Some(b) = with(|p| proc::read_user(p.space(), arg, 32)).flatten() else { return -EFAULT };
    let word = |i: usize| b[i * 8..i * 8 + 8].iter().rev().fold(0u64, |a, &x| a << 8 | u64::from(x));
    let mut p = Position { written: word(0), played: word(1), recorded: word(2), read: word(3) };
    // frames since the start: nothing near the end of the number range is a place
    if [p.written, p.played, p.recorded, p.read].iter().any(|&w| w >> 48 != 0) {
        return -EINVAL;
    }
    // a direction nobody holds stays at 0, one opened a moment ago until the process has started it
    // (its last places came back after the close: a microphone that was off seemed to run on)
    let now = Dirs::from_bits(c.held().bits() & c.told.load(Ordering::Acquire));
    if !now.plays() {
        (p.written, p.played) = (0, 0);
    }
    if !now.records() {
        (p.recorded, p.read) = (0, 0);
    }
    let mut place = c.place.lock();
    (place.0, place.1) = (crate::arch::uptime_ns().max(1), p);
    0
}

/// The process says who its card is: only the lines a report has are taken.
fn say_name(c: &Card, arg: u64) -> i64 {
    let (at, len) = (arg & ((1 << 48) - 1), (arg >> 48) as usize);
    if len > who::MAX_REPORT {
        return -EINVAL;
    }
    let Some(said) = with(|p| proc::read_user(p.space(), at, len)).flatten() else { return -EFAULT };
    let Ok(said) = core::str::from_utf8(&said) else { return -EINVAL };
    *c.about.lock() = who::checked(said, &c.id);
    0
}

/// The bridge's `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    let (req, local) = split(req)?;
    if req == UPCI_SND_ATTACH {
        return Some(attach(b, arg, local));
    }
    let Some((i, c)) = of(b, local) else { return Some(-ENODEV) };
    Some(match req {
        UPCI_SND_FETCH => fetch(&c, arg),
        UPCI_SND_DELIVER => deliver(&c, arg),
        UPCI_SND_POSITION => say_position(&c, arg),
        UPCI_SND_NAME => say_name(&c, arg),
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
        _ => {
            let held = c.held().bits();
            c.told.store(held, Ordering::Release);
            i64::from(held) | i64::from(c.chosen.load(Ordering::Acquire)) << 4
        }
    })
}

/// The handle in `slot` is gone: its card waits without driver, what was queued is dropped.
pub fn detach(slot: usize) {
    for i in 0..CARDS.len() {
        if let Some(c) = card(i) {
            if c.holder.compare_exchange(slot + 1, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                c.out.lock().clear();
                c.inn.lock().clear();
                *c.place.lock() = (0, Position::default(), Position::default());
            }
        }
    }
}

/// Line of `/proc/ultar/pci-griffe` for the card behind a driver process.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    for c in (0..CARDS.len()).filter_map(card) {
        let state = match (c.holder.load(Ordering::Acquire), c.held()) {
            (0, _) => "ohne-treiber",
            (_, d) if d.plays() => "spielt",
            (_, d) if d.records() => "nimmt-auf",
            _ => "bereit",
        };
        let _ = writeln!(
            out,
            "ton {} {state} abgespielt:{} aufgenommen:{} verworfen:{}",
            c.id,
            c.moved.played.load(Ordering::Relaxed),
            c.moved.recorded.load(Ordering::Relaxed),
            c.moved.lost.load(Ordering::Relaxed)
        );
    }
}

