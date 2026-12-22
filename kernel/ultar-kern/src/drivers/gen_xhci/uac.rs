//! USB sound cards of the xHCI driver (USB Audio Class 1.0 and 2.0, 16-bit PCM): headsets, microphones,
//! the microphone of a camera, USB speakers. Every card gets a node `/dev/ultar/pcm-usb<N>` (`mic-usb<N>` if it only records)
//! (`svcdev/pcm.rs`) that speaks like the built-in card's node: 48 kHz, 16 bit, stereo.
//!
//! * At attach the descriptors are read (`ultar_uac::desc`); a class 2.0 card is asked for the
//!   rates of its clocks (RANGE, `ultar_uac::v2`). One alternate setting for playing and one for
//!   recording, each with its rate.
//! * Opening the node selects the settings, sets the rate where the card has a control for it,
//!   configures the isochronous endpoints and queues [`TDS`] transfers per direction, one
//!   service interval each. Closing selects alternate setting 0 again and drops the endpoints.
//! * Playing: what a program writes is converted to the card's format at once and waits in a
//!   queue (at most [`AHEAD_MS`]); every completed transfer is filled with the next packet
//!   (`ultar_uac::pace`) and queued again – without sound to play it carries silence.
//! * Recording: every completed transfer is converted to the system's format and kept for the
//!   reader (at most [`KEEP`] bytes: a reader that falls behind loses the oldest part).
//!
//! The driver has no interrupts: the host controller is pumped by the node's reads and writes and
//! by the system's tick (`poll`), so [`TDS`] transfers cover more than a tick.

use crate::iommu::dma_alloc;
use super::free_dma_page;
use super::{config_ep, ictx, r32, w32, Hc, TRB_CONFIG_EP};
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_uac::conv::{self, Resampler};
use ultar_uac::desc::{self, Choice, Layout};
use ultar_uac::pace::{interval_us, Pacer};
use ultar_uac::v2;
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
/// "Set current value" and the sampling frequency control of an endpoint (Audio 1.0 §5.2.3.2.3.1).
const SET_CUR: u8 = 0x01;
const SAMPLING_FREQ: u16 = 0x0100;

/// One running direction of a card.
struct Dir {
    choice: Choice,
    dci: u32,
    pacer: Pacer,
    resampler: Resampler,
    /// One DMA page per transfer.
    pages: Vec<u64>,
    /// TRB address of each queued transfer.
    trb: [u64; TDS],
    /// Playing: sound in the card's format waiting for its packets. Recording: sound in the
    /// system's format waiting for the reader.
    queue: VecDeque<u8>,
    /// Transfers completed, with an error, packets without sound to play (silence sent).
    seen: [u32; 3],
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
    play: Option<Dir>,
    record: Option<Dir>,
    open: bool,
}

static CARDS: Mutex<Vec<Card>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Some card runs (the tick pumps the host controllers).
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Note the sound card of the device in `slot` (`cd`: its configuration descriptor). Returns
/// the number of its node and what it can do (plays, records).
pub(super) fn attach(
    hc: &mut Hc,
    slot: u32,
    ctx: (u64, u64, u32),
    cd: &[u8],
) -> Option<(usize, bool, bool)> {
    let layout = desc::layout_with(cd, |clock| clock_ranges(hc, slot, clock))?;
    let mut list = CARDS.lock();
    let index = (0..MAX_CARDS).find(|i| list.iter().all(|c| c.index != *i))?;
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
        play: None,
        record: None,
        open: false,
    });
    Some(what)
}

/// The device in `slot` left: its card goes away (an open descriptor reads `ENODEV`).
pub(super) fn remove(hc: &mut Hc, slot: u32) {
    let mut list = CARDS.lock();
    for c in list
        .iter_mut()
        .filter(|c| c.hc == hc.index && c.slot == slot)
    {
        crate::kprintln!("[uac] sound card usb{} removed", c.index);
        for d in [c.play.take(), c.record.take()].into_iter().flatten() {
            d.pages.iter().copied().for_each(free_dma_page);
        }
    }
    list.retain(|c| !(c.hc == hc.index && c.slot == slot));
    RUNNING.store(list.iter().any(|c| c.open), Ordering::Relaxed);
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
    let Some(ring) = hc.ring(slot, d.dci) else { return };
    // IOC, start as soon as possible
    d.trb[i] = ring.push(
        d.pages[i],
        len as u32,
        (TRB_ISOCH << 10) | (1 << 5) | (1 << 31),
    );
}

/// Queue transfer `i` of a recording direction.
fn arm_in(hc: &mut Hc, slot: u32, d: &mut Dir, i: usize) {
    let len = d.packet_max() as u32;
    let Some(ring) = hc.ring(slot, d.dci) else { return };
    // IOC, ISP (a short packet is the normal case), start as soon as possible
    d.trb[i] = ring.push(
        d.pages[i],
        len,
        (TRB_ISOCH << 10) | (1 << 5) | (1 << 2) | (1 << 31),
    );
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
            .find(|c| c.hc == hc.index && c.slot == slot && c.open)
        else {
            return false;
        };
        let records = c.record.as_ref().is_some_and(|d| d.dci == dci);
        let Some(d) = (if records {
            c.record.as_mut()
        } else {
            c.play.as_mut().filter(|d| d.dci == dci)
        }) else {
            return false;
        };
        let Some(i) = d.trb.iter().position(|&t| t == trb && t != 0) else {
            // ring underrun or overrun (every transfer done): queue them all again
            if matches!(code, 14 | 15) {
                d.seen[1] += 1;
                (0..TDS).for_each(|i| {
                    if records {
                        arm_in(hc, slot, d, i)
                    } else {
                        arm_out(hc, slot, d, i)
                    }
                });
                w32(hc.db + slot as u64 * 4, dci);
            }
            return true;
        };
        let ok = matches!(code, 1 | 13);
        d.seen[if ok { 0 } else { 1 }] += 1;
        if records {
            if ok {
                keep(d, i, d.packet_max().saturating_sub(left as usize));
            }
            arm_in(hc, slot, d, i);
        } else {
            arm_out(hc, slot, d, i);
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

/// Drop endpoint `dci` of `slot` (Configure Endpoint with only its drop flag).
fn drop_ep(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), dci: u32) {
    let (inp, out) = (ctx.0, ctx.1);
    // SAFETY: `inp` is the slot's input context page.
    unsafe { core::ptr::write_bytes(inp as *mut u8, 0, 4096) };
    w32(inp, 1 << dci);
    w32(inp + 4, 1);
    let sc = ictx(inp, hc.ctx, 1);
    for i in 0..4 {
        w32(sc + i * 4, r32(out + i * 4));
    }
    hc.command(inp, (TRB_CONFIG_EP << 10) | (slot << 24));
    if let Some(i) = hc.rings.iter().position(|r| r.0 == slot && r.1 == dci) {
        let (_, _, ring) = hc.rings.remove(i);
        free_dma_page(ring.base);
    }
}

/// RANGE of the sampling frequency control of a class 2.0 clock (the raw answer); `None`: no
/// memory or the card did not answer.
fn clock_ranges(hc: &mut Hc, slot: u32, clock: &v2::Clock) -> Option<Vec<u8>> {
    let (rt, req, value, index, len) = v2::range_request(clock);
    let buf = dma_alloc(hc.dma, 1)?;
    let got = hc.control(slot, rt, req, value, index, len, buf);
    let answer = got.map(|n| {
        let n = n.min(usize::from(len));
        let mut out = alloc::vec![0u8; n];
        // SAFETY: `buf` is a page of this function; the card wrote at most `len` (< 4096) bytes.
        unsafe { core::ptr::copy_nonoverlapping(buf as *const u8, out.as_mut_ptr(), n) };
        out
    });
    free_dma_page(buf);
    answer
}

/// Class 2.0: set the selector on the way to the clock and then the clock's rate.
fn set_clock_rate(hc: &mut Hc, slot: u32, clock: &v2::Clock, rate: u32) {
    let Some(buf) = dma_alloc(hc.dma, 1) else { return };
    if let Some(((rt, req, value, index, len), pin)) = v2::selector_request(clock) {
        // SAFETY: `buf` is a page of this function; one byte is written.
        unsafe { core::ptr::write(buf as *mut u8, pin) };
        hc.control(slot, rt, req, value, index, len, buf);
    }
    if clock.programmable {
        let bytes = v2::rate_bytes(rate);
        // SAFETY: `buf` is a page of this function; four bytes are written.
        unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, 4) };
        let (rt, req, value, index, len) = v2::set_rate_request(clock);
        hc.control(slot, rt, req, value, index, len, buf);
    }
    free_dma_page(buf);
}

/// Set the rate of an endpoint that has a control for it; a card that refuses keeps running at
/// the rate its descriptor names.
fn set_rate(hc: &mut Hc, slot: u32, ch: &Choice) {
    if let Some(clock) = ch.alt.clock {
        set_clock_rate(hc, slot, &clock, ch.rate);
        return;
    }
    if !ch.alt.rate_control {
        return;
    }
    let Some(buf) = dma_alloc(hc.dma, 1) else { return };
    let rate = desc::rate_bytes(ch.rate);
    // SAFETY: `buf` is a page of this function; three bytes are written.
    unsafe { core::ptr::copy_nonoverlapping(rate.as_ptr(), buf as *mut u8, 3) };
    hc.control(
        slot,
        0x22,
        SET_CUR,
        SAMPLING_FREQ,
        u16::from(ch.alt.ep),
        3,
        buf,
    );
    free_dma_page(buf);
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
        trb: [0; TDS],
        queue: VecDeque::with_capacity(room + 4096),
        seen: [0; 3],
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
    if config_ep(
        hc,
        slot,
        ctx.0,
        ctx.1,
        ctx.2,
        &[(dci, typ, u32::from(ch.alt.mps), ch.alt.interval)],
    )
    .is_err()
    {
        if let Some(i) = hc.rings.iter().position(|r| r.0 == slot && r.1 == dci) {
            let (_, _, ring) = hc.rings.remove(i);
            free_dma_page(ring.base);
        }
        return None;
    }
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
        drop_ep(hc, slot, ctx, dci);
        return None;
    }
    set_rate(hc, slot, ch);
    let Some(pages) = pages(hc.dma) else {
        drop_ep(hc, slot, ctx, dci);
        return None;
    };
    Some(dir(ch, dci, pages, ctx.2 >= 3))
}

/// Select alternate setting 0 of a direction again, drop its endpoint and free its pages.
fn stop_dir(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), d: Dir, what: &str) {
    crate::kprintln!(
        "[uac] {what} stopped: {} transfers, {} with errors, {} packets of silence",
        d.seen[0],
        d.seen[1],
        d.seen[2]
    );
    hc.control(slot, 0x01, 11, 0, u16::from(d.choice.alt.iface), 0, 0);
    drop_ep(hc, slot, ctx, d.dci);
    d.pages.iter().copied().for_each(free_dma_page);
}

/// Opens card `index` and starts its streams: returns its serial number.
pub fn open(index: usize) -> Result<u64, UacError> {
    let mut g = super::HC.lock();
    let (id, hci, slot, ctx, layout) = {
        let mut list = CARDS.lock();
        let c = list
            .iter_mut()
            .find(|c| c.index == index)
            .ok_or(UacError::Gone)?;
        if c.open {
            return Err(UacError::Busy);
        }
        (c.id, c.hc, c.slot, c.ctx, c.layout.clone())
    };
    let hc = g
        .iter_mut()
        .find(|h| h.index == hci)
        .ok_or(UacError::Gone)?;
    let mut play = layout
        .play
        .as_ref()
        .and_then(|ch| start_dir(hc, slot, ctx, ch));
    let mut record = layout
        .record
        .as_ref()
        .and_then(|ch| start_dir(hc, slot, ctx, ch));
    if play.is_none() && record.is_none() {
        return Err(UacError::Io);
    }
    for i in 0..TDS {
        play.iter_mut().for_each(|d| arm_out(hc, slot, d, i));
        record.iter_mut().for_each(|d| arm_in(hc, slot, d, i));
    }
    let rates = (
        play.as_ref().map_or(0, |d| d.choice.rate),
        record.as_ref().map_or(0, |d| d.choice.rate),
    );
    let dcis: Vec<u32> = play.iter().chain(record.iter()).map(|d| d.dci).collect();
    let mut list = CARDS.lock();
    let Some(c) = list.iter_mut().find(|c| c.id == id) else {
        drop(list);
        [(play, "playing"), (record, "recording")]
            .into_iter()
            .for_each(|(d, w)| d.into_iter().for_each(|d| stop_dir(hc, slot, ctx, d, w)));
        return Err(UacError::Gone);
    };
    (c.play, c.record, c.open) = (play, record, true);
    drop(list);
    RUNNING.store(true, Ordering::Relaxed);
    dcis.into_iter()
        .for_each(|dci| w32(hc.db + slot as u64 * 4, dci));
    crate::kprintln!(
        "[uac] usb{index} runs: playing at {} Hz, recording at {} Hz (0: not there)",
        rates.0,
        rates.1
    );
    Ok(id)
}

/// The descriptor of card `id` was closed: stop its streams.
pub fn close(id: u64) {
    let mut g = super::HC.lock();
    let stop = {
        let mut list = CARDS.lock();
        let Some(c) = list.iter_mut().find(|c| c.id == id) else {
            return;
        };
        c.open = false;
        (c.hc, c.slot, c.ctx, c.play.take(), c.record.take())
    };
    let (hci, slot, ctx, play, record) = stop;
    if let Some(hc) = g.iter_mut().find(|h| h.index == hci) {
        play.into_iter()
            .for_each(|d| stop_dir(hc, slot, ctx, d, "playing"));
        record
            .into_iter()
            .for_each(|d| stop_dir(hc, slot, ctx, d, "recording"));
    }
    RUNNING.store(CARDS.lock().iter().any(|c| c.open), Ordering::Relaxed);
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
        .filter(|c| c.open)
        .map(|c| c.hc)
        .collect();
    for hc in g.iter_mut().filter(|h| hcs.contains(&h.index)) {
        hc.pump();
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
