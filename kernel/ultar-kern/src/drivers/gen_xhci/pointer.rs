//! USB pointing devices of the xHCI driver: every HID interface whose report descriptor has X and Y
//! (mice, absolute tablets such as QEMU's `usb-tablet`) is read in report protocol and its reports go
//! to the device's own input node (`input.rs`).

use crate::iommu::dma_alloc;
use super::free_dma_page;
use super::hid::{self, Layout};
use super::{config_ep, w32, Desc, Hc, TRB_NORMAL};
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

/// Room for one report (the parts of the page that requests point at); see [`Pointer::len`].
const REPORT: u32 = 64;
/// Reports asked for ahead. The driver takes completed transfers only when the kernel looks; with
/// a single request outstanding a press and its release that fall between two looks reach the
/// host as one report without a change – the click is lost (seen on the Beelink: 5 of 10).
const AHEAD: u64 = 16;

/// An attached pointing device.
struct Pointer {
    hc: usize,
    slot: u32,
    dci: u32,
    buf: u64,
    /// Bytes asked for per request: one packet of the endpoint. A request for more is only
    /// answered when it is full or a short packet came – a mouse whose report fills its packet
    /// (Logitech receiver: 8 bytes in 8-byte packets) then delivered 8 reports at once every
    /// 64 ms, of which the first was read: the pointer crawled and clicks were lost.
    len: u32,
    layout: Layout,
    /// Report id of the keyboard on the same interface ([`attach_both`]); its reports go to the keyboard's node.
    keys: Option<u8>,
}

/// The pointing devices of every controller (locked after the controller list).
static PTRS: Mutex<Vec<Pointer>> = Mutex::new(Vec::new());

/// Whether controller `hc` has a pointing device (its events must be pumped).
pub(super) fn any(hc: usize) -> bool {
    PTRS.lock().iter().any(|p| p.hc == hc)
}

/// Keyboard and pointer behind one interface and one endpoint, told apart by the report id (the ESP32-S3 of the
/// device test, KVM switches, some wireless receivers). Such an interface says "boot keyboard" (3/1/1): read
/// as one, in boot protocol, the keys worked and the pointer did not move – its reports were taken for keys
/// (device G1, 2026-12-23). `false`: a plain keyboard, the caller reads it in boot protocol.
pub(super) fn attach_both(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), d: &Desc) -> Result<bool, String> {
    Ok(attach_as(hc, slot, ctx, d, true)?.is_some())
}

/// Set up interface `d` of the device in `slot` if it is a pointing device; `Ok(None)`: it is not.
pub(super) fn attach(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), d: &Desc) -> Result<Option<String>, String> {
    attach_as(hc, slot, ctx, d, false)
}

fn attach_as(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), d: &Desc, both: bool) -> Result<Option<String>, String> {
    let Some(&(addr, _, mp, interval)) = d.eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 3) else { return Ok(None) };
    let buf = dma_alloc(hc.dma, 1).ok_or("no memory")?;
    // GET_DESCRIPTOR (HID report descriptor) of the interface
    // a wireless receiver may not answer right after it was configured: ask up to three times
    let mut n = 0;
    for _ in 0..3 {
        n = hc.control(slot, 0x81, 6, 0x2200, d.iface as u16, 4096, buf).unwrap_or(0);
        if n > 0 {
            break;
        }
        crate::arch::sleep_us(30_000);
    }
    // SAFETY: `buf` is a fresh page of this driver; the device wrote `n` <= 4096 bytes into it.
    let desc = unsafe { core::slice::from_raw_parts(buf as *const u8, n.min(4096)) };
    let Some(layout) = hid::parse(desc) else {
        free_dma_page(buf);
        return Ok(None);
    };
    let keys = if both { hid::keyboard(desc).filter(|id| layout.id != 0 && *id != layout.id) } else { None };
    if both && keys.is_none() {
        free_dma_page(buf);
        return Ok(None);
    }
    let dci = (addr as u32 & 0xf) * 2 + 1;
    let set_up = config_ep(hc, slot, ctx.0, ctx.1, ctx.2, &[(dci, 7, mp as u32, interval)]);
    if set_up.is_err() {
        free_dma_page(buf);
    }
    set_up?;
    if d.sub == 1 {
        hc.control(slot, 0x21, 0x0B, 1, d.iface as u16, 0, 0); // SET_PROTOCOL: report
    }
    hc.control(slot, 0x21, 0x0A, 0, d.iface as u16, 0, 0); // SET_IDLE
    let abs = layout.x.abs;
    let len = u32::from(mp).clamp(1, REPORT);
    PTRS.lock().push(Pointer { hc: hc.index, slot, dci, buf, len, layout, keys });
    for i in 0..AHEAD {
        request(hc, slot, dci, buf + i * u64::from(REPORT), len);
    }
    Ok(Some(String::from(if abs { "tablet" } else { "mouse" })))
}

/// Ask for a report (one packet of `len` bytes) into the part of the page at `buf`.
fn request(hc: &mut Hc, slot: u32, dci: u32, buf: u64, len: u32) {
    let Some(ring) = hc.ring(slot, dci) else { return };
    ring.push(buf, len, (TRB_NORMAL << 10) | (1 << 5) | (1 << 2));
    w32(hc.db + slot as u64 * 4, dci);
}

/// Absolute ranges of a tablet (min/max of X and Y), `Some(None)` for a relative mouse, `None` if the
/// device in `slot` is no pointing device.
pub(super) fn ranges(hc: &Hc, slot: u32) -> Option<Option<[i32; 4]>> {
    let list = PTRS.lock();
    let l = &list.iter().find(|p| p.hc == hc.index && p.slot == slot)?.layout;
    Some(l.x.abs.then_some([l.x.min, l.x.max, l.y.min, l.y.max]))
}

/// Pointer reports taken and transfers that ended in an error, since the last look (for the log).
pub(super) static REPORTS: [core::sync::atomic::AtomicU32; 2] = [const { core::sync::atomic::AtomicU32::new(0) }; 2];

/// A transfer of endpoint `(slot, dci)` completed (`code`, `left` bytes not transferred): if it is a
/// pointer's report, hand it to its input node, ask for the next one and return true.
pub(super) fn report(hc: &mut Hc, (slot, dci): (u32, u32), trb: u64, code: u32, left: u32) -> bool {
    let mut typed = None;
    let (buf, len) = {
        let list = PTRS.lock();
        let Some(p) = list.iter().find(|p| p.hc == hc.index && p.slot == slot && p.dci == dci) else { return false };
        REPORTS[usize::from(!matches!(code, 1 | 13))].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        // the completed request, one in this endpoint's ring, names its part of the page in its first word
        let ring = hc.rings.iter().find(|r| (r.0, r.1) == (slot, dci)).map_or(0, |r| r.2.base);
        let queued = ring != 0 && trb & 15 == 0 && (ring..ring + 4096).contains(&trb);
        let named = if queued { u64::from(super::r32(trb)) | u64::from(super::r32(trb + 4)) << 32 } else { 0 };
        let at = if (p.buf..p.buf + AHEAD * u64::from(REPORT)).contains(&named) && (named - p.buf) % u64::from(REPORT) == 0 { named } else { p.buf };
        if matches!(code, 1 | 13) {
            let n = p.len.saturating_sub(left) as usize;
            // SAFETY: `at` is a REPORT-sized part of this pointer's page; the controller wrote `n` <= REPORT bytes into it.
            let data = unsafe { core::slice::from_raw_parts(at as *const u8, n) };
            if let Some((_, r)) = data.split_first().filter(|(id, _)| Some(**id) == p.keys) {
                typed = r.first_chunk::<8>().copied();
            }
            let l = &p.layout;
            let body = if l.id != 0 { data.split_first().filter(|(id, _)| **id == l.id).map(|x| x.1) } else { Some(data) };
            if let Some(body) = body {
                let buttons = l.buttons.iter().enumerate().fold(0u8, |b, (i, f)| b | ((f.read(body) != 0) as u8) << i);
                let wheel = l.wheel.map_or(0, |f| f.read(body));
                crate::input::usb_pointer(hc.index, slot, buttons, l.x.read(body), l.y.read(body), wheel);
            }
        }
        (at, p.len)
    };
    if let (Some(rep), Some(k)) = (typed, hc.kbds.iter().position(|k| k.slot == slot && k.dci == 0)) {
        hc.kbd_keys(k, rep);
    }
    request(hc, slot, dci, buf, len);
    true
}

/// The device in `slot` left: forget its pointers and give their pages back.
pub(super) fn remove(hc: &mut Hc, slot: u32) {
    let mut list = PTRS.lock();
    for p in list.iter().filter(|p| p.hc == hc.index && p.slot == slot) {
        free_dma_page(p.buf);
    }
    list.retain(|p| !(p.hc == hc.index && p.slot == slot));
}
