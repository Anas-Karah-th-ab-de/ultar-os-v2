//! USB cameras of the xHCI driver (USB Video Class 1.1/1.5), offered to the camera service as
//! `/dev/ultar/kamera`, `kamera2`, … in the order they were plugged in (`svcdev/kamera.rs` is the node,
//! this file is the transport; what the descriptors and payloads mean is `drivers/kernel/uvc`).
//!
//! * At attach only the descriptors are read: the video streaming interface, its MJPEG format – without one YUY2 or
//!   NV12 – and the frame size used (exactly 320×240, else the smallest one at least as large, else the
//!   largest), and the alternate settings with an isochronous IN endpoint, or without one the bulk
//!   IN endpoint.
//! * Opening the node negotiates the stream (VS_PROBE / VS_COMMIT, 15 pictures a second), picks the
//!   smallest alternate setting that carries the camera's payload, configures the endpoint and
//!   queues [`TDS`] isochronous transfers of one service interval each ("start as soon as
//!   possible"). Closing stops and drops the endpoint, then selects alternate setting 0 again.
//! * Every completed transfer carries one payload: a UVC header (frame id, end of frame, error)
//!   and a piece of the picture. Pieces are put together until the end of the frame (or the frame id
//!   changes); a frame with a lost piece or an error bit is dropped. Only the newest finished
//!   picture is kept for the reader – a slow reader skips pictures, it never sees old ones.
//!
//! The driver has no interrupts: the host controller is pumped by the node's reads and the
//! system's tick (`poll`), so [`TDS`] transfers cover more than a tick.

use crate::iommu::dma_alloc;
use super::free_dma_page;
use super::teardown::drop_ep;
use super::{config_ep, w32, Hc, TRB_NORMAL};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_uvc::{alt_order, layout, max_payload, probe, probe_len, Alt, Frames, Layout, Payload, GET_CUR, SET_CUR, VS_COMMIT, VS_PROBE};

/// Isochronous TRB.
const TRB_ISOCH: u32 = 5;
/// Endpoint types of the endpoint context: isochronous and bulk IN.
const ISO_IN: u32 = 5;
const BULK_IN: u32 = 6;
/// Transfers queued while streaming (one service interval each).
pub const TDS: usize = 192;
/// Configure the endpoint of `alt` and select it; false (endpoint dropped again): refused, e.g.
/// not enough bandwidth on the bus.
fn select(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), vs: u8, alt: Alt) -> bool {
    let dci = (alt.ep as u32 & 0xf) * 2 + 1;
    if config_ep(hc, slot, ctx.0, ctx.1, ctx.2, &[(dci, if alt.bulk { BULK_IN } else { ISO_IN }, alt.mps as u32, alt.interval)]).is_err() {
        if let Some(i) = hc.rings.iter().position(|r| r.0 == slot && r.1 == dci) {
            let (_, _, ring) = hc.rings.remove(i);
            free_dma_page(ring.base);
        }
        return false;
    }
    if !(alt.bulk && alt.alt == 0 /* selected already */) && hc.control(slot, 0x01, 11, alt.alt as u16, vs as u16, 0, 0).is_none() {
        drop_ep(hc, slot, ctx, dci);
        return false;
    }
    true
}

/// The streaming state of a camera.
struct Stream {
    alt: Alt,
    dci: u32,
    /// Bytes per transfer.
    td: u32,
    /// TRB address of each queued transfer.
    trb: [u64; TDS],
    /// Of a bulk endpoint: the payload that arrives.
    payload: Option<Payload>,
}

/// One camera.
struct Cam {
    /// Serial number (descriptors hold it; never reused).
    id: u64,
    hc: usize,
    slot: u32,
    /// Input and output context of the slot (for configuring the endpoint), speed.
    ctx: (u64, u64, u32),
    layout: Layout,
    /// One DMA page per transfer (taken at the first open, kept).
    pages: Vec<u64>,
    stream: Option<Stream>,
    frames: Frames,
    open: bool,
    /// The opener asked for the full picture.
    full: bool,
    /// Transfers while streaming: completed, with an error, without a transfer of ours; the
    /// last completion code and the last error code (reported when the stream stops).
    seen: [u32; 5],
}

static CAMS: Mutex<Vec<Cam>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Some camera streams (the tick pumps the host controllers).
static STREAMING: AtomicBool = AtomicBool::new(false);

/// Note the camera of the device in `slot` (`cd`: its configuration descriptor). Returns the
/// chosen picture size.
pub(super) fn attach(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), cd: &[u8]) -> Option<(u16, u16)> {
    let layout = layout(cd)?;
    let size = (layout.frame.1, layout.frame.2);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let cam = Cam { id, hc: hc.index, slot, ctx, layout, pages: Vec::new(), stream: None, frames: Frames::default(), open: false, full: false, seen: [0; 5] };
    if !crate::heap::kernel(|| CAMS.lock().try_reserve(1).is_ok()) {
        return None;
    }
    CAMS.lock().push(cam);
    Some(size)
}

/// Whether a program has one of controller `hc` open.
pub(super) fn held(hc: usize) -> bool {
    CAMS.lock().iter().any(|c| c.hc == hc && c.open)
}

/// The device in `slot` left: its camera goes away (an open descriptor reads `ENODEV`).
pub(super) fn remove(hc: &mut Hc, slot: u32) {
    let mut list = CAMS.lock();
    for c in list.iter().filter(|c| c.hc == hc.index && c.slot == slot) {
        crate::kprintln!("[uvc] camera removed");
        c.pages.iter().copied().for_each(free_dma_page);
    }
    list.retain(|c| !(c.hc == hc.index && c.slot == slot));
    STREAMING.store(list.iter().any(|c| c.stream.is_some()), Ordering::Relaxed);
}

/// Queue transfer `i` of a stream.
fn arm(hc: &mut Hc, slot: u32, s: &mut Stream, page: u64, i: usize) {
    let burst = ((s.alt.mps >> 11) & 3) as u32;
    let Some(ring) = hc.ring(slot, s.dci) else { return };
    // IOC, ISP; isochronous: TLBPC = transactions - 1, start as soon as possible
    let kind = if s.alt.bulk { TRB_NORMAL << 10 } else { (TRB_ISOCH << 10) | (burst << 16) | (1 << 31) };
    s.trb[i] = ring.push(page, s.td, kind | (1 << 5) | (1 << 2));
}

/// A transfer of endpoint `(slot, dci)` completed: if it is a camera's, take the payload, queue
/// the transfer again and return true.
pub(super) fn report(hc: &mut Hc, (slot, dci): (u32, u32), trb: u64, code: u32, left: u32) -> bool {
    {
        let mut list = CAMS.lock();
        let Some(c) = list.iter_mut().find(|c| c.hc == hc.index && c.slot == slot && c.stream.as_ref().is_some_and(|s| s.dci == dci)) else { return false };
        let Some(s) = c.stream.as_mut() else { return true };
        c.seen[3] = code;
        let Some(i) = s.trb.iter().position(|&t| t == trb && t != 0) else {
            c.seen[2] += 1;
            // ring underrun (every transfer done) or an event without a transfer: queue them all again
            if code == 14 {
                c.frames.put(&[], false);
                for i in 0..TDS {
                    arm(hc, slot, s, c.pages[i], i);
                }
                w32(hc.db + slot as u64 * 4, dci);
            }
            return true;
        };
        let ok = matches!(code, 1 | 13);
        c.seen[if ok { 0 } else { 1 }] += 1;
        if !ok {
            c.seen[4] = code;
        }
        let n = s.td.saturating_sub(left).min(s.td) as usize;
        // SAFETY: the page belongs to this camera; the controller wrote at most `td` bytes into
        // it and the transfer is queued again only after the copy.
        let payload = unsafe { core::slice::from_raw_parts(c.pages[i] as *const u8, if ok { n } else { 0 }) };
        // (the picture is the kernel's until somebody reads it)
        crate::heap::kernel(|| match s.payload.as_mut() {
            Some(p) => p.add(payload, n < s.td as usize, ok, &mut c.frames),
            None => c.frames.put(payload, ok),
        });
        arm(hc, slot, s, c.pages[i], i);
    }
    w32(hc.db + slot as u64 * 4, dci);
    // not every packet wakes every waiting thread of the system: a blocked reader looks every 4 ms anyway (`svcdev/kamera.rs`)
    static LAST_BUMP: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    crate::socket::bump_paced(&LAST_BUMP, 4, crate::waitkey::Key::CAMERA, crate::kernspeed::Src::Camera);
    true
}

// ------------------------------------------------------------------ for the node (svcdev/kamera.rs)

/// Errors of the node operations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CamError {
    /// No camera (it left).
    Gone,
    /// Already open.
    Busy,
    /// The camera refused the stream or there is no memory.
    Io,
}

/// How many cameras are there.
pub fn count() -> usize {
    CAMS.lock().len()
}

/// Opens camera `which` (in the order they came) and starts its stream (`full`: the full picture
/// instead of the small one of a call): returns its serial number.
pub fn open(which: usize, full: bool) -> Result<u64, CamError> {
    let mut g = super::shared::all();
    let (id, hci) = {
        let mut list = CAMS.lock();
        let c = list.get_mut(which).ok_or(CamError::Gone)?;
        if c.open {
            return Err(CamError::Busy);
        }
        c.open = true;
        c.full = full;
        (c.id, c.hc)
    };
    let started = g.iter_mut().find(|h| h.index == hci).ok_or(CamError::Gone).and_then(|hc| start(hc, id));
    if started.is_err() {
        if let Some(c) = CAMS.lock().iter_mut().find(|c| c.id == id) {
            c.open = false;
        }
    }
    started.map(|_| id)
}

/// What [`snapshot`] copies: slot, contexts and speed ([`Cam::ctx`]), layout, number of pages.
type Snapshot = (u32, (u64, u64, u32), Layout, usize);

/// The camera's state copied out (the list lock is not held across control transfers).
fn snapshot(id: u64) -> Option<Snapshot> {
    CAMS.lock().iter().find(|c| c.id == id).map(|c| {
        let mut layout = c.layout.clone();
        if c.full {
            layout.frame = layout.full;
        }
        (c.slot, c.ctx, layout, c.pages.len())
    })
}

/// Negotiate the stream, configure the endpoint and queue the transfers.
fn start(hc: &mut Hc, id: u64) -> Result<(), CamError> {
    let (slot, ctx, l, have) = snapshot(id).ok_or(CamError::Gone)?;
    let payload = negotiate(hc, slot, &l).ok_or(CamError::Io)?;
    let size = (l.frame.1, l.frame.2);
    // the pages stay with the camera, also when the stream does not start or memory is short of some
    let pages: Vec<u64> = (have..TDS).map_while(|_| dma_alloc(hc.dma, 1)).collect();
    let enough = have + pages.len() >= TDS;
    match CAMS.lock().iter_mut().find(|c| c.id == id) {
        Some(c) => c.pages.extend(pages),
        None => pages.into_iter().for_each(free_dma_page),
    }
    if !enough {
        return Err(CamError::Io);
    }
    let alt = alt_order(&l.alts, payload).into_iter().find(|&a| select(hc, slot, ctx, l.vs, a)).ok_or(CamError::Io)?;
    let dci = (alt.ep as u32 & 0xf) * 2 + 1;
    let td = if alt.bulk { 4096 } else { alt.payload().min(4096) as u32 };
    let mut s = Stream { alt, dci, td, trb: [0; TDS], payload: alt.bulk.then(|| Payload::new(payload)) };
    let mut list = CAMS.lock();
    let c = list.iter_mut().find(|c| c.id == id).ok_or(CamError::Gone)?;
    if c.pages.len() < TDS {
        return Err(CamError::Io);
    }
    c.frames.begin(l.kind, size);
    c.seen = [0; 5];
    for i in 0..TDS {
        arm(hc, slot, &mut s, c.pages[i], i);
    }
    c.stream = Some(s);
    STREAMING.store(true, Ordering::Relaxed);
    w32(hc.db + slot as u64 * 4, dci);
    crate::kprintln!("[uvc] streaming {}x{} {}, alt {} ({} bytes/interval, {payload} asked)", size.0, size.1, l.kind.name(), alt.alt, alt.payload());
    Ok(())
}

/// VS_PROBE (set, get) and VS_COMMIT: returns the payload size per interval the camera needs. Before that alternate setting 0
/// is selected, though it is the one there is: some cameras refuse every video request until they got a SET_INTERFACE (the
/// XBox Live Vision Cam, everything built with TinyUSB). Whether they take it does not matter: one with a single setting
/// may refuse it.
fn negotiate(hc: &mut Hc, slot: u32, l: &Layout) -> Option<usize> {
    let buf = dma_alloc(hc.dma, 1)?;
    _ = hc.control(slot, 0x01, 11, 0, l.vs as u16, 0, 0);
    let len = probe_len(l.uvc);
    let p = probe(len, l.format, l.frame.0);
    let wr = |hc: &mut Hc, cs: u16| {
        // SAFETY: `buf` is a page of this function; `p` is at most 48 bytes.
        unsafe { core::ptr::copy_nonoverlapping(p.as_ptr(), buf as *mut u8, p.len()) };
        hc.control(slot, 0x21, SET_CUR, cs << 8, l.vs as u16, len as u16, buf)
    };
    let mut out = None;
    if wr(hc, VS_PROBE).is_some() && hc.control(slot, 0xA1, GET_CUR, VS_PROBE << 8, l.vs as u16, len as u16, buf).is_some() {
        // SAFETY: as above; the camera wrote at most `len` bytes.
        let got = unsafe { core::slice::from_raw_parts(buf as *const u8, len) }.to_vec();
        // commit what the camera answered
        // SAFETY: as above.
        unsafe { core::ptr::copy_nonoverlapping(got.as_ptr(), buf as *mut u8, len) };
        if hc.control(slot, 0x21, SET_CUR, VS_COMMIT << 8, l.vs as u16, len as u16, buf).is_some() {
            out = Some(max_payload(&got));
        }
    }
    free_dma_page(buf);
    out
}

/// The descriptor of camera `id` was closed: stop the stream.
pub fn close(id: u64) {
    let mut g = super::shared::all();
    let stop = {
        let mut list = CAMS.lock();
        let Some(c) = list.iter_mut().find(|c| c.id == id) else { return };
        c.open = false;
        c.frames.reset();
        let k = c.frames.counts;
        crate::kprintln!("[uvc] stopped: {} transfers, {} with errors (last {}), {} other events, last code {}; {} bytes, {} frames, {} dropped", c.seen[0], c.seen[1], c.seen[4], c.seen[2], c.seen[3], k[0], k[1], k[2]);
        c.frames.counts = [0; 3];
        c.stream.take().map(|s| (c.hc, c.slot, c.ctx, c.layout.vs, s.dci, s.alt))
    };
    if let Some((hci, slot, ctx, vs, dci, alt)) = stop {
        if let Some(hc) = g.iter_mut().find(|h| h.index == hci) {
            drop_ep(hc, slot, ctx, dci);
            match alt.bulk {
                // a bulk camera has no other setting to go to, it stops at the endpoint's CLEAR_FEATURE(ENDPOINT_HALT)
                // (UVC 1.1 §4.3.1.1)
                true => _ = hc.control(slot, 0x02, 0x01, 0, u16::from(alt.ep), 0, 0),
                false => _ = hc.control(slot, 0x01, 11, 0, vs as u16, 0, 0),
            }
        }
    }
    STREAMING.store(CAMS.lock().iter().any(|c| c.stream.is_some()), Ordering::Relaxed);
}

/// Pump the host controllers while a camera streams (quick; from reads and the tick).
pub fn poll() {
    if !STREAMING.load(Ordering::Relaxed) {
        return;
    }
    let Some(mut g) = super::HC.try_lock() else { return };
    let hcs: Vec<usize> = CAMS.lock().iter().filter(|c| c.stream.is_some()).map(|c| c.hc).collect();
    for hc in g.iter_mut().filter(|h| hcs.contains(&h.index)) {
        hc.pump();
    }
}

/// The newest picture of camera `id` not yet taken; `Ok(None)`: none yet.
pub fn take(id: u64) -> Result<Option<Vec<u8>>, CamError> {
    let mut list = CAMS.lock();
    let c = list.iter_mut().find(|c| c.id == id).ok_or(CamError::Gone)?;
    Ok(c.frames.ready.take())
}

/// Whether a read would not wait (a new picture is there, or the camera left).
pub fn ready(id: u64) -> bool {
    CAMS.lock().iter().find(|c| c.id == id).is_none_or(|c| c.frames.ready.is_some())
}
