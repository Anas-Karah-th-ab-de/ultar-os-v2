//! What a USB sound card (`uac.rs`) is asked and told: the ranges of its clocks (RANGE), mute and
//! volume (`ultar_uac::units`) at attach, selector and rate when the node opens; the feedback endpoint
//! of an asynchronous output (Audio 2.0
//! §5.12.4.2): [`FB_TDS`] transfers stay queued, each value moves the pace of the packets
//! (`ultar_uac::pace`; a value more than 1/64 off the nominal rate is not believed). Also where the
//! sound of an open card is ([`position`]), counted in its packets.

use super::super::{w32, Hc};
use super::super::free_dma_page;
use super::{arm_all, Dir, UacError, CARDS, TDS, TRB_ISOCH};
use crate::drivers::gen_hda::Position;
use crate::iommu::dma_alloc;
use alloc::vec::Vec;
use ultar_uac::desc::{self, Alt, Choice, Layout};
use ultar_uac::pace::{feedback_rate, interval_us};
use ultar_uac::{units, v2, SYSTEM_FRAME, SYSTEM_RATE};

/// "Set current value" and the sampling frequency control of an endpoint (Audio 1.0 §5.2.3.2.3.1).
const SET_CUR: u8 = 0x01;
const SAMPLING_FREQ: u16 = 0x0100;
/// Feedback transfers queued while the output runs, and the bytes each has in the page.
const FB_TDS: usize = 8;
const FB_SLOT: usize = 64;

/// A running feedback endpoint.
pub(super) struct Fb {
    pub(super) dci: u32,
    /// One DMA page, [`FB_SLOT`] bytes per transfer (freed with its direction).
    pub(super) page: u64,
    packet: usize,
    high_speed: bool,
    trb: [u64; FB_TDS],
    /// Values read.
    pub(super) values: u32,
}

impl Fb {
    /// The feedback endpoint of a setting that plays: (DCI, packet size, interval).
    pub(super) fn of(alt: &Alt) -> Option<(u32, u32, u8)> {
        let (addr, mps, interval) = alt.feedback.filter(|_| !alt.records())?;
        Some(((u32::from(addr) & 0xf) * 2 + 1, u32::from(mps & 0x7ff), interval))
    }

    /// Its state with a DMA page; `None`: no memory.
    pub(super) fn new(hc: &mut Hc, (dci, mps, _): (u32, u32, u8), high_speed: bool) -> Option<Fb> {
        let page = dma_alloc(hc.dma, 1)?;
        let packet = (mps as usize).clamp(3, FB_SLOT);
        Some(Fb { dci, page, packet, high_speed, trb: [0; FB_TDS], values: 0 })
    }

    fn arm(&mut self, hc: &mut Hc, slot: u32, i: usize) {
        let Some(ring) = hc.ring(slot, self.dci) else { return };
        // IOC, ISP, start as soon as possible
        let control = (TRB_ISOCH << 10) | (1 << 5) | (1 << 2) | (1 << 31);
        self.trb[i] = ring.push(self.page + (i * FB_SLOT) as u64, self.packet as u32, control);
    }

    /// Queues every transfer (the caller rings the doorbell).
    pub(super) fn arm_all(&mut self, hc: &mut Hc, slot: u32) {
        (0..FB_TDS).for_each(|i| self.arm(hc, slot, i));
    }
}

/// A feedback transfer of `d` ended: take the rate it names, queue it again.
pub(super) fn feedback(hc: &mut Hc, slot: u32, d: &mut Dir, trb: u64, code: u32, left: u32) {
    let nominal = d.choice.rate;
    let Some(fb) = d.fb.as_mut() else { return };
    if let Some(i) = fb.trb.iter().position(|&t| t == trb && t != 0) {
        if matches!(code, 1 | 13) {
            let got = fb.packet.saturating_sub(left as usize);
            // SAFETY: slot `i` of the page belongs to this transfer; the controller wrote at most
            // `packet` (≤ FB_SLOT) bytes there and gets it back only after this.
            let b = unsafe { core::slice::from_raw_parts((fb.page + (i * FB_SLOT) as u64) as *const u8, got) };
            if let Some(asked) = feedback_rate(b, fb.high_speed) {
                fb.values = fb.values.wrapping_add(1);
                d.pacer.follow(nominal, asked);
            }
        }
        fb.arm(hc, slot, i);
    } else if matches!(code, 14 | 15) {
        // the ring ran empty: queue them all again
        fb.arm_all(hc, slot);
    } else {
        return;
    }
    w32(hc.db + u64::from(slot) * 4, fb.dci);
}

/// One class request with its data; what the card answers (nothing to data towards it). `None`: no
/// memory, or the card refused or did not answer.
fn request(hc: &mut Hc, slot: u32, (rt, req, value, index, len): v2::Request, data: &[u8]) -> Option<Vec<u8>> {
    let buf = dma_alloc(hc.dma, 1)?;
    let len = len.min(4096);
    let sent = data.len().min(usize::from(len));
    // SAFETY: `buf` is a page (4096 bytes) of this function; at most `len` bytes are written.
    unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), buf as *mut u8, sent) };
    let got = hc.control(slot, rt, req, value, index, len, buf);
    let answer = got.map(|n| {
        let n = if rt & 0x80 != 0 { n.min(usize::from(len)) } else { 0 };
        // SAFETY: `buf` is a page of this function; the transfer into it has ended.
        unsafe { core::slice::from_raw_parts(buf as *const u8, n) }.to_vec()
    });
    free_dma_page(buf);
    answer
}

/// RANGE of the sampling frequency control of a class 2.0 clock (the raw answer).
pub(super) fn clock_ranges(hc: &mut Hc, slot: u32, clock: &v2::Clock) -> Option<Vec<u8>> {
    request(hc, slot, v2::range_request(clock), &[])
}

/// Mute and volume of a card that was just plugged in: it may start shut.
pub(super) fn open_ways(hc: &mut Hc, slot: u32, cd: &[u8], layout: &Layout) -> units::Opened {
    units::open_ways(cd, layout, |req, data| request(hc, slot, req, data))
}

/// Class 2.0: set the selector on the way to the clock and then the clock's rate.
fn set_clock_rate(hc: &mut Hc, slot: u32, clock: &v2::Clock, rate: u32) {
    if let Some((req, pin)) = v2::selector_request(clock) {
        request(hc, slot, req, &[pin]);
    }
    if clock.programmable {
        request(hc, slot, v2::set_rate_request(clock), &v2::rate_bytes(rate));
    }
}

/// Set the rate of an endpoint that has a control for it; a card that refuses keeps running at
/// the rate its descriptor names.
pub(super) fn set_rate(hc: &mut Hc, slot: u32, ch: &Choice) {
    if let Some(clock) = ch.alt.clock {
        set_clock_rate(hc, slot, &clock, ch.rate);
        return;
    }
    if ch.alt.rate_control {
        let req = (0x22, SET_CUR, SAMPLING_FREQ, u16::from(ch.alt.ep), 3);
        request(hc, slot, req, &desc::rate_bytes(ch.rate));
    }
}

/// Queues every transfer anew on a direction of controller `hc` where none ended for twice the time they all take and
/// 100 ms: the controller may say only once that a ring is empty.
pub(super) fn wake(hc: &mut Hc) {
    let (now, own) = (crate::arch::uptime_ns() / 1000, hc.index);
    for c in CARDS.lock().iter_mut().filter(|c| c.hc == own) {
        let (slot, high_speed) = (c.slot, c.ctx.2 >= 3);
        for d in c.play.iter_mut().chain(c.record.iter_mut()) {
            let all = u64::from(interval_us(d.choice.alt.interval, high_speed)) * TDS as u64;
            if d.slots.quiet(now, 2 * all + 100_000) {
                arm_all(hc, slot, d);
                w32(hc.db + u64::from(slot) * 4, d.dci);
            }
        }
    }
}

/// Where the open card `id` is: a packet counts as played when it is done, those queued (with sound
/// or silence) and the sound waiting for a packet are still to come. In frames of the system.
pub fn position(id: u64) -> Result<Position, UacError> {
    let list = CARDS.lock();
    let c = list.iter().find(|c| c.id == id).ok_or(UacError::Gone)?;
    let mut p = Position::default();
    if let Some(d) = &c.play {
        let system = |frames: u64| frames * u64::from(SYSTEM_RATE) / u64::from(d.choice.rate.max(1));
        let coming: u64 = d.packet.iter().map(|&n| u64::from(n)).sum();
        p.played = system(d.moved.saturating_sub(coming));
        p.written = system(d.moved + (d.queue.len() / d.choice.alt.frame().max(1)) as u64);
    }
    if let Some(d) = &c.record {
        p.recorded = d.moved;
        p.read = d.moved.saturating_sub((d.queue.len() / SYSTEM_FRAME) as u64);
    }
    Ok(p)
}
