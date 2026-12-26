//! USB sound cards of the xHCI driver (USB Audio Class 1.0 and 2.0, PCM; 2.0 also 24/32 bit): headsets, microphones,
//! the microphone of a camera, USB speakers. Every card gets a node `/dev/ultar/pcm-usb<N>` (`mic-usb<N>` if it only records)
//! (`svcdev/pcm.rs`) that speaks like the built-in card's node: 48 kHz, 16 bit, stereo.
//!
//! * At attach the descriptors are read (`ultar_uac::desc`); a class 2.0 card is asked for the
//!   rates of its clocks (RANGE, `ultar_uac::v2`). One alternate setting for playing and one for
//!   recording, each with its rate. A card that starts muted or at no volume is opened
//!   (`ultar_uac::units`).
//! * Opening the node selects the settings, sets the rate where the card has a control for it,
//!   configures the isochronous endpoints and queues [`TDS`] transfers per direction, one
//!   service interval each. Closing selects alternate setting 0 again and drops the endpoints.
//! * Playing: what a program writes is converted to the card's format at once and waits in a
//!   queue (at most [`AHEAD_MS`]); every completed transfer is filled with the next packet
//!   (`ultar_uac::pace`) and queued again – without sound to play it carries silence.
//! * Recording: every completed transfer is converted to the system's format and kept for the
//!   reader (at most [`KEEP`] bytes: a reader that falls behind loses the oldest part).
//! * An asynchronous output of class 2.0 with a feedback endpoint: the packets follow the rate the
//!   card asks for (`uac_takt.rs`).
//!
//! The driver has no interrupts: the host controller is pumped by the node's reads and writes and
//! by the system's tick (`poll`), so [`TDS`] transfers cover more than a tick.

use crate::iommu::dma_alloc;
use super::free_dma_page;
use super::teardown::drop_ep;
use super::{config_ep, w32, Hc};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_ringe::richtung::Dirs;
use ultar_uac::conv::{self, Resampler};
use ultar_uac::desc::{self, Choice, Layout};
use ultar_uac::pace::{interval_us, Pacer};
use ultar_uac::slots::Slots;
use ultar_uac::who;
use ultar_uac::{SYSTEM_FRAME, SYSTEM_RATE};

/// Isochronous TRB.
const TRB_ISOCH: u32 = 5;
/// Transfers queued per direction while the node is open.
pub const TDS: usize = 48;
/// Most cards with a node.
pub const MAX_CARDS: usize = 4;
/// How far ahead of the card a writer may run (milliseconds of sound).
pub const AHEAD_MS: usize = 200;
/// Recorded sound kept for the reader (system bytes, ≈ 341 ms).
pub const KEEP: usize = 64 * 1024;

#[path = "uac_takt.rs"]
mod takt;
pub use takt::position;
use takt::{clock_ranges, open_ways, set_rate, Fb};

/// One running direction of a card.
struct Dir {
    choice: Choice,
    dci: u32,
    pacer: Pacer,
    resampler: Resampler,
    /// One DMA page per transfer.
    pages: Vec<u64>,
    /// The queued transfers by their TRB address.
    slots: Slots<TDS>,
    /// Playing: sound in the card's format waiting for its packets. Recording: sound in the
    /// system's format waiting for the reader.
    queue: VecDeque<u8>,
    /// Transfers completed, with an error, packets without sound to play (silence sent), times every
    /// transfer was queued anew, code of the last error.
    seen: [u32; 5],
    /// For the position: playing, frames of the card in all packets queued so far and in each one
    /// that is on its way; recording, frames (48 kHz) kept so far.
    moved: u64,
    packet: [u32; TDS],
    /// The feedback endpoint of an asynchronous output.
    fb: Option<Fb>,
}

impl Drop for Dir {
    /// Gives back the pages of its transfers and of its feedback (the endpoints are dropped by then).
    fn drop(&mut self) {
        self.pages.iter().copied().chain(self.fb.iter().map(|f| f.page)).for_each(free_dma_page);
    }
}

impl Dir {
    /// Bytes of the largest packet (never more than the endpoint or a page takes).
    fn packet_max(&self) -> usize {
        usize::from(self.choice.alt.mps & 0x7ff).min(4096)
    }

    /// Most bytes the queue of a playing direction holds.
    fn play_room(&self) -> usize {
        self.choice.rate as usize * self.choice.alt.frame() * AHEAD_MS / 1000
    }
}

/// One sound card.
struct Card {
    /// Serial number (descriptors hold it; never reused).
    id: u64,
    /// Number in the node name.
    index: usize,
    hc: usize,
    slot: u32,
    /// Input and output context of the slot, speed.
    ctx: (u64, u64, u32),
    layout: Layout,
    /// Who it says it is (`ultar_uac::who`).
    about: String,
    play: Option<Dir>,
    record: Option<Dir>,
    /// The directions programs hold.
    open: Dirs,
}

static CARDS: Mutex<Vec<Card>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Some card runs (the tick pumps the host controllers).
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Note the sound card of the device in `slot` (`cd`: its configuration descriptor; `dd`: that of the device, plugged
/// in at `place`). Returns the number of its node and what it can do (plays, records).
pub(super) fn attach(
    hc: &mut Hc,
    slot: u32,
    ctx: (u64, u64, u32),
    cd: &[u8],
    (dd, place, buf): (&[u8], &str, u64),
) -> Option<(usize, bool, bool)> {
    let layout = desc::layout_with(cd, |clock| clock_ranges(hc, slot, clock))?;
    let strings = who::strings(dd, |(rt, req, value, index, len)| {
        let got = hc.control(slot, rt, req, value, index, len, buf)?;
        // SAFETY: `buf` is the device's own DMA page; the completed transfer brought at most `len` (255) bytes.
        Some(unsafe { core::slice::from_raw_parts(buf as *const u8, got.min(usize::from(len))) }.to_vec())
    });
    let about = who::report(dd, &alloc::format!("{}-{place}", hc.index + 1), &strings);
    let opened = open_ways(hc, slot, cd, &layout);
    let mut list = CARDS.lock();
    let index = (0..MAX_CARDS).find(|i| list.iter().all(|c| c.index != *i))?;
    crate::kprintln!("[uac] usb{index}: {opened}");
    if !crate::heap::kernel(|| list.try_reserve(1).is_ok()) {
        return None;
    }
    let what = (index, layout.play.is_some(), layout.record.is_some());
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    list.push(Card {
        id,
        index,
        hc: hc.index,
        slot,
        ctx,
        layout,
        about,
        play: None,
        record: None,
        open: Dirs::NONE,
    });
    Some(what)
}

/// Whether a program has one of controller `hc` open.
pub(super) fn held(hc: usize) -> bool {
    CARDS.lock().iter().any(|c| c.hc == hc && c.open.any())
}

/// The device in `slot` left: its card goes away (an open descriptor reads `ENODEV`).
pub(super) fn remove(hc: &mut Hc, slot: u32) {
    let mut list = CARDS.lock();
    for c in list
        .iter_mut()
        .filter(|c| c.hc == hc.index && c.slot == slot)
    {
        crate::kprintln!("[uac] sound card usb{} removed", c.index);
        // their pages go back with them
        (c.play, c.record) = (None, None);
    }
    list.retain(|c| !(c.hc == hc.index && c.slot == slot));
    RUNNING.store(list.iter().any(|c| c.open.any()), Ordering::Relaxed);
}

/// Fill transfer `i` of a playing direction with the next packet and queue it.
fn arm_out(hc: &mut Hc, slot: u32, d: &mut Dir, i: usize) {
    let frame = d.choice.alt.frame();
    let len = (d.pacer.frames() * frame).min(d.packet_max() / frame * frame);
    let have = d.queue.len().min(len);
    // SAFETY: the page belongs to this direction and holds 4096 bytes; `len` is at most 4096.
    let page = unsafe { core::slice::from_raw_parts_mut(d.pages[i] as *mut u8, len) };
    for (to, from) in page.iter_mut().zip(d.queue.drain(..have)) {
        *to = from;
    }
    page[have..].fill(0);
    if have < len {
        d.seen[2] += 1;
    }
    d.packet[i] = (len / frame) as u32;
    d.moved += u64::from(d.packet[i]);
    let Some(ring) = hc.ring(slot, d.dci) else { return };
    // IOC, start as soon as possible
    let trb = ring.push(d.pages[i], len as u32, (TRB_ISOCH << 10) | (1 << 5) | (1 << 31));
    d.slots.queued(i, trb);
}

/// Queue transfer `i` of a recording direction.
fn arm_in(hc: &mut Hc, slot: u32, d: &mut Dir, i: usize) {
    let len = d.packet_max() as u32;
    let Some(ring) = hc.ring(slot, d.dci) else { return };
    // IOC, ISP (a short packet is the normal case), start as soon as possible
    let trb = ring.push(d.pages[i], len, (TRB_ISOCH << 10) | (1 << 5) | (1 << 2) | (1 << 31));
    d.slots.queued(i, trb);
}

/// Queue transfer `i` of a direction.
fn arm(hc: &mut Hc, slot: u32, d: &mut Dir, i: usize) {
    if d.choice.alt.records() {
        arm_in(hc, slot, d, i);
    } else {
        arm_out(hc, slot, d, i);
    }
}

/// Queue every transfer of a direction anew: none of them is on its way.
fn arm_all(hc: &mut Hc, slot: u32, d: &mut Dir) {
    d.seen[3] += 1;
    (0..TDS).for_each(|i| arm(hc, slot, d, i));
}

/// Keep what a recording transfer brought (`got` bytes in page `i`) for the reader.
fn keep(d: &mut Dir, i: usize, got: usize) {
    // SAFETY: the page belongs to this direction; the controller wrote at most `packet_max`
    // bytes into it and the transfer is queued again only after this copy.
    let wire =
        unsafe { core::slice::from_raw_parts(d.pages[i] as *const u8, got.min(d.packet_max())) };
    let frames = conv::from_wire_as(wire, d.choice.alt.channels, d.choice.alt.subslot);
    let mut system = Vec::new();
    d.resampler.run(&frames, &mut system);
    let mut bytes = Vec::new();
    conv::bytes_of(&system, &mut bytes);
    d.moved += (bytes.len() / SYSTEM_FRAME) as u64;
    // a reader that fell behind loses the oldest part, never the newest
    let over = (d.queue.len() + bytes.len()).saturating_sub(KEEP);
    d.queue.drain(..over.min(d.queue.len()));
    d.queue.extend(bytes.iter().take(KEEP));
}

/// A transfer of endpoint `(slot, dci)` completed: if it is a sound card's, take or refill it,
/// queue it again and return true.
pub(super) fn report(hc: &mut Hc, (slot, dci): (u32, u32), trb: u64, code: u32, left: u32) -> bool {
    {
        let mut list = CARDS.lock();
        let Some(c) = list
            .iter_mut()
            .find(|c| c.hc == hc.index && c.slot == slot && c.open.any())
        else {
            return false;
        };
        if let Some(d) = c.play.as_mut().filter(|d| d.fb.as_ref().is_some_and(|f| f.dci == dci)) {
            takt::feedback(hc, slot, d, trb, code, left);
            return true;
        }
        let records = c.record.as_ref().is_some_and(|d| d.dci == dci);
        let Some(d) = (if records {
            c.record.as_mut()
        } else {
            c.play.as_mut().filter(|d| d.dci == dci)
        }) else {
            return false;
        };
        let ok = matches!(code, 1 | 13);
        d.seen[usize::from(!ok)] += 1;
        if !ok {
            d.seen[4] = code;
        }
        // ring underrun or overrun: what ended is queued again already
        if matches!(code, 14 | 15) {
            if d.slots.empty() {
                arm_all(hc, slot, d);
            }
        } else {
            let free = d.slots.ended(trb, crate::arch::uptime_ns() / 1000);
            if let (true, true, Some(&i)) = (records, ok, free.last()) {
                keep(d, i, d.packet_max().saturating_sub(left as usize));
            }
            free.into_iter().for_each(|i| arm(hc, slot, d, i));
        }
    }
    w32(hc.db + slot as u64 * 4, dci);
    // not every packet wakes every waiting thread of the system: a blocked reader or writer looks every 5 ms anyway (`svcdev/pcm.rs`)
    static LAST_BUMP: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    crate::socket::bump_paced(&LAST_BUMP, 5, crate::waitkey::Key::SOUND, crate::kernspeed::Src::Sound);
    true
}

// ------------------------------------------------------------------ for the node (svcdev/pcm.rs)

/// Errors of the node operations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UacError {
    /// No such card (it left).
    Gone,
    /// Already open.
    Busy,
    /// The card refused the stream or there is no memory.
    Io,
}

/// The numbers of the cards that are there, each with whether it has an output (a card
/// without one is a microphone and gets a node of another name).
pub fn nodes() -> Vec<(usize, bool)> {
    CARDS.lock().iter().map(|c| (c.index, c.layout.play.is_some())).collect()
}

/// The cards for `/proc/ultar/ton`: number, whether it plays, whether it records, who it is.
pub fn about() -> Vec<(usize, bool, bool, String)> {
    let list = CARDS.lock();
    list.iter().map(|c| (c.index, c.layout.play.is_some(), c.layout.record.is_some(), c.about.clone())).collect()
}

/// The state of a direction that was just configured.
fn dir(ch: &Choice, dci: u32, pages: Vec<u64>, high_speed: bool) -> Dir {
    let records = ch.alt.records();
    let us = interval_us(ch.alt.interval, high_speed);
    let (from, to) = if records { (ch.rate, SYSTEM_RATE) } else { (SYSTEM_RATE, ch.rate) };
    let room = if records { KEEP } else { ch.rate as usize * ch.alt.frame() * AHEAD_MS / 1000 };
    Dir {
        choice: ch.clone(),
        dci,
        pacer: Pacer::new(ch.rate, us),
        resampler: Resampler::new(from, to),
        pages,
        slots: Slots::new(),
        queue: VecDeque::with_capacity(room + 4096),
        seen: [0; 5],
        moved: 0,
        packet: [0; TDS],
        fb: None,
    }
}

/// One DMA page per transfer; `None` (nothing kept): no memory.
fn pages(dma: crate::iommu::DmaDev) -> Option<Vec<u64>> {
    let mut pages = Vec::new();
    for _ in 0..TDS {
        match dma_alloc(dma, 1) {
            Some(p) => pages.push(p),
            None => {
                pages.iter().copied().for_each(free_dma_page);
                return None;
            }
        }
    }
    Some(pages)
}

/// Configure the endpoint of one direction, select its alternate setting and build its state;
/// `None`: refused (the endpoint is dropped again) or no memory.
fn start_dir(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), ch: &Choice) -> Option<Dir> {
    let records = ch.alt.records();
    let dci = (u32::from(ch.alt.ep) & 0xf) * 2 + u32::from(records);
    let typ = if records { 5 } else { 1 };
    let fb = Fb::of(&ch.alt);
    let mut eps = alloc::vec![(dci, typ, u32::from(ch.alt.mps), ch.alt.interval)];
    eps.extend(fb.map(|f| (f.0, 5, f.1, f.2)));
    let dcis: Vec<u32> = eps.iter().map(|e| e.0).collect();
    if config_ep(hc, slot, ctx.0, ctx.1, ctx.2, &eps).is_err() {
        for i in (0..hc.rings.len()).rev() {
            if hc.rings[i].0 == slot && dcis.contains(&hc.rings[i].1) {
                free_dma_page(hc.rings.remove(i).2.base);
            }
        }
        return None;
    }
    let undo = |hc: &mut Hc| dcis.iter().for_each(|d| drop_ep(hc, slot, ctx, *d));
    // SET_INTERFACE
    if hc
        .control(
            slot,
            0x01,
            11,
            u16::from(ch.alt.alt),
            u16::from(ch.alt.iface),
            0,
            0,
        )
        .is_none()
    {
        undo(hc);
        return None;
    }
    set_rate(hc, slot, ch);
    let Some(pages) = pages(hc.dma) else {
        undo(hc);
        return None;
    };
    let mut d = dir(ch, dci, pages, ctx.2 >= 3);
    if let Some(f) = fb {
        d.fb = Fb::new(hc, f, ctx.2 >= 3);
        if d.fb.is_none() {
            // no memory: the output runs at the nominal rate
            drop_ep(hc, slot, ctx, f.0);
        }
    }
    Some(d)
}

/// Stop and drop the endpoint of a direction, select alternate setting 0 again and free its pages.
fn stop_dir(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), d: Dir, what: &str) {
    crate::kprintln!(
        "[uac] {what} stopped: {} transfers, {} with errors (last {}), {} packets of silence, queued anew {} times",
        d.seen[0],
        d.seen[1],
        d.seen[4],
        d.seen[2],
        d.seen[3]
    );
    if let Some(fb) = &d.fb {
        crate::kprintln!("[uac] {what} feedback: {} values, last rate {} Hz", fb.values, d.pacer.rate());
        drop_ep(hc, slot, ctx, fb.dci);
    }
    drop_ep(hc, slot, ctx, d.dci);
    hc.control(slot, 0x01, 11, 0, u16::from(d.choice.alt.iface), 0, 0);
}

/// One direction of the card, if the caller wants it and the card has it.
fn start_wanted(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), ch: Option<&Choice>, wanted: bool) -> Option<Dir> {
    ch.filter(|_| wanted).and_then(|ch| start_dir(hc, slot, ctx, ch))
}

/// Opens the directions `dirs` of card `index` and starts their streams: returns its serial number.
pub fn open(index: usize, dirs: Dirs) -> Result<u64, UacError> {
    let mut g = super::shared::all();
    let (id, hci, slot, ctx, layout) = {
        let mut list = CARDS.lock();
        let c = list
            .iter_mut()
            .find(|c| c.index == index)
            .ok_or(UacError::Gone)?;
        if c.open.shared(dirs).any() {
            return Err(UacError::Busy);
        }
        (c.id, c.hc, c.slot, c.ctx, c.layout.clone())
    };
    let hc = g
        .iter_mut()
        .find(|h| h.index == hci)
        .ok_or(UacError::Gone)?;
    let mut play = start_wanted(hc, slot, ctx, layout.play.as_ref(), dirs.plays());
    let mut record = start_wanted(hc, slot, ctx, layout.record.as_ref(), dirs.records());
    // (a direction the card does not have is none that failed: it plays nothing, or records nothing)
    let has = dirs.plays() && layout.play.is_some() || dirs.records() && layout.record.is_some();
    if has && play.is_none() && record.is_none() {
        return Err(UacError::Io);
    }
    for i in 0..TDS {
        play.iter_mut().for_each(|d| arm_out(hc, slot, d, i));
        record.iter_mut().for_each(|d| arm_in(hc, slot, d, i));
    }
    play.iter_mut().filter_map(|d| d.fb.as_mut()).for_each(|f| f.arm_all(hc, slot));
    let mut dcis: Vec<u32> = play.iter().chain(record.iter()).map(|d| d.dci).collect();
    dcis.extend(play.iter().filter_map(|d| d.fb.as_ref()).map(|f| f.dci));
    let started = [(play.as_ref(), "playing"), (record.as_ref(), "recording")];
    for (d, what) in started.into_iter().filter_map(|(d, w)| d.map(|d| (d, w))) {
        crate::kprintln!("[uac] usb{index} runs: {what} at {} Hz", d.choice.rate);
    }
    let mut list = CARDS.lock();
    let Some(c) = list.iter_mut().find(|c| c.id == id) else {
        drop(list);
        stop_dirs(hc, slot, ctx, play, record);
        return Err(UacError::Gone);
    };
    c.open.take(dirs);
    if dirs.plays() {
        c.play = play;
    }
    if dirs.records() {
        c.record = record;
    }
    drop(list);
    RUNNING.store(true, Ordering::Relaxed);
    dcis.into_iter()
        .for_each(|dci| w32(hc.db + slot as u64 * 4, dci));
    Ok(id)
}

fn stop_dirs(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), play: Option<Dir>, record: Option<Dir>) {
    play.into_iter().for_each(|d| stop_dir(hc, slot, ctx, d, "playing"));
    record.into_iter().for_each(|d| stop_dir(hc, slot, ctx, d, "recording"));
}

/// A descriptor of card `id` was closed: the streams of its directions stop.
pub fn close(id: u64, dirs: Dirs) {
    let mut g = super::shared::all();
    let (hci, slot, ctx, play, record) = {
        let mut list = CARDS.lock();
        let Some(c) = list.iter_mut().find(|c| c.id == id) else {
            return;
        };
        c.open.give(dirs);
        let play = if dirs.plays() { c.play.take() } else { None };
        let record = if dirs.records() { c.record.take() } else { None };
        (c.hc, c.slot, c.ctx, play, record)
    };
    if let Some(hc) = g.iter_mut().find(|h| h.index == hci) {
        stop_dirs(hc, slot, ctx, play, record);
    }
    RUNNING.store(CARDS.lock().iter().any(|c| c.open.any()), Ordering::Relaxed);
}

/// Pump the host controllers while a card runs (quick; from reads, writes and the tick).
pub fn poll() {
    if !RUNNING.load(Ordering::Relaxed) {
        return;
    }
    let Some(mut g) = super::HC.try_lock() else {
        return;
    };
    let hcs: Vec<usize> = CARDS
        .lock()
        .iter()
        .filter(|c| c.open.any())
        .map(|c| c.hc)
        .collect();
    for hc in g.iter_mut().filter(|h| hcs.contains(&h.index)) {
        hc.pump();
        takt::wake(hc);
    }
}

/// Queues system sound (whole frames) for card `id`; returns the bytes taken (0: no room now).
/// A card without an output takes everything and plays nothing.
pub fn write(id: u64, data: &[u8]) -> Result<usize, UacError> {
    let mut list = CARDS.lock();
    let c = list.iter_mut().find(|c| c.id == id).ok_or(UacError::Gone)?;
    let Some(d) = c.play.as_mut() else {
        return Ok(data.len());
    };
    let frame = d.choice.alt.frame();
    let room = d.play_room().saturating_sub(d.queue.len()) / frame;
    // system frames that become at most `room` frames of the card
    let fit = (room as u64 * u64::from(SYSTEM_RATE) / u64::from(d.choice.rate.max(1))) as usize;
    let take = (data.len() / SYSTEM_FRAME).min(fit.saturating_sub(1));
    if take == 0 {
        return Ok(0);
    }
    let mut card = Vec::new();
    d.resampler
        .run(&conv::frames_of(&data[..take * SYSTEM_FRAME]), &mut card);
    let mut wire = Vec::new();
    conv::to_wire_as(&card, d.choice.alt.channels, d.choice.alt.subslot, &mut wire);
    d.queue.extend(wire);
    Ok(take * SYSTEM_FRAME)
}

/// Takes recorded system sound of card `id` (whole frames); returns the bytes copied.
pub fn read(id: u64, out: &mut [u8]) -> Result<usize, UacError> {
    let mut list = CARDS.lock();
    let c = list.iter_mut().find(|c| c.id == id).ok_or(UacError::Gone)?;
    let Some(d) = c.record.as_mut() else {
        return Ok(0);
    };
    let n = out.len().min(d.queue.len()) / SYSTEM_FRAME * SYSTEM_FRAME;
    for (to, from) in out.iter_mut().zip(d.queue.drain(..n)) {
        *to = from;
    }
    Ok(n)
}

/// `(recorded sound waits, the output has room)` of card `id`; a card that left is both, so
/// that a waiting program learns of it.
pub fn ready(id: u64) -> (bool, bool) {
    let list = CARDS.lock();
    let Some(c) = list.iter().find(|c| c.id == id) else {
        return (true, true);
    };
    let readable = c
        .record
        .as_ref()
        .is_some_and(|d| d.queue.len() >= SYSTEM_FRAME);
    let writable = c
        .play
        .as_ref()
        .is_none_or(|d| d.queue.len() + 4 * d.choice.alt.frame() < d.play_room());
    (readable, writable)
}
