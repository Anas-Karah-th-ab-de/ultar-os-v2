//! Ultar-Kern – Treiber „gen-xhci“ (Treiber-Werkstatt).
//! Gerät: USB-3-Hostcontroller (xHCI) · Norm: eXtensible Host Controller Interface 1.2 (Intel, öffentlich),
//! USB 2.0/3.2 Kapitel 9 (Geräteanmeldung), HID 1.11 (Boot-Tastatur), USB Mass Storage BOT 1.0 + SCSI (SPC/SBC).
//! Auftrag: werkstatt/auftraege/xhci.md · Status: ausgeschrieben, in QEMU (qemu-xhci, usb-kbd, usb-storage) geprüft.
//!
//! Abfragebetrieb ohne Interrupts: Befehlsring, ein Ereignisring, Transferring je Endpunkt.
//! Unterstützt: Übergabe vom BIOS, Rücksetzen der Anschlüsse, Geräte am Controller und hinter Hubs
//! (USB 2.0 Kap. 11 / USB 3.2 Kap. 10, bis 5 Ebenen, Übersetzer/TT für Low-/Full-Speed hinter High-Speed-Hubs),
//! Boot-Tastaturen (Zeichen landen in der Konsole) und USB-Sticks/Festplatten (als Datenträger `usbN`).

use crate::driver::{Driver, Result, BLOCK};
use crate::iommu::{dma_alloc, DmaDev};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

pub mod bt;
mod cdc_ecm;
mod disk;
#[cfg(feature = "displaylink")]
pub mod dl3;
// shipped kernel: the DisplayLink driver is not compiled at all (GPL-2.0-only)
#[cfg(not(feature = "displaylink"))]
#[path = "gen_xhci/dl3_off.rs"]
pub mod dl3;
mod usbchip;
mod hid;
mod hotplug;
mod hub;
pub mod irq;
mod kbd;

/// Whether a started controller gets its interrupt (see the note in `Drv::probe`).
pub(crate) const USE_INTERRUPT: bool = cfg!(feature = "xhci-irq");
mod net_common;
mod pointer;
mod rndis;
mod teardown;
pub mod uac;
mod unmap;
pub mod uvc;
pub use hotplug::hotplug;
pub use teardown::give_up;

pub struct Drv;
pub static DRV: Drv = Drv;

/// Volatile 32-bit access to the controller: `a` is always a 4-aligned address either in its register
/// BAR (mapped uncached by the PCI scan, `probe`) or in one of its DMA buffers (`dma_alloc`,
/// identity-mapped); every caller in this driver and its class drivers builds it from those bases.
fn r32(a: u64) -> u32 {
    // SAFETY: see above – a mapped, aligned register or DMA word owned by this driver.
    unsafe { core::ptr::read_volatile(a as *const u32) }
}
fn w32(a: u64, v: u32) {
    // SAFETY: as for `r32`.
    unsafe { core::ptr::write_volatile(a as *mut u32, v) }
}
fn w64(a: u64, v: u64) {
    w32(a, v as u32);
    w32(a + 4, (v >> 32) as u32);
}
fn wait(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let end = crate::arch::uptime_ms() + ms;
    while crate::arch::uptime_ms() < end {
        if f() {
            return true;
        }
        crate::arch::pause();
    }
    f()
}

const TRB_NORMAL: u32 = 1;
const TRB_SETUP: u32 = 2;
const TRB_DATA: u32 = 3;
const TRB_STATUS: u32 = 4;
const TRB_LINK: u32 = 6;
const TRB_ENABLE_SLOT: u32 = 9;
const TRB_ADDRESS: u32 = 11;
const TRB_CONFIG_EP: u32 = 12;
const TRB_EVAL_CTX: u32 = 13;
use ultar_ringe::xhci::{gueltig, EV_CMD, EV_TRANSFER, ZURUECK_MAX};

/// Events dropped since boot: slot or endpoint impossible, or set aside past `ZURUECK_MAX` (oldest
/// first) – a broken or hostile controller or device (PRE-PRODUCTION-REMEDIATION-PLAN 4.4).
pub static DROPPED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
const RING: usize = 256;
/// Entries of the event ring (a camera completes a transfer every 125 µs; four pages).
const EV_RING: usize = 1024;

/// The DMA pages the controller itself reads and writes (rings, contexts, transfer buffers of the core
/// driver), with the device slot they belong to (0: the controller's own). Before 24.12.2026 nobody kept
/// them: every USB device that was pulled out left its contexts, rings and buffers behind.
struct Pages {
    dma: DmaDev,
    list: Vec<(u32, u64, usize)>,
}

impl Pages {
    /// `n` contiguous pages for `slot`.
    fn take(&mut self, slot: u32, n: usize) -> Option<u64> {
        self.list.try_reserve(1).ok()?;
        let a = dma_alloc(self.dma, n)?;
        self.list.push((slot, a, n));
        Some(a)
    }
    /// Gives the pages of `slot` back; the controller must have let go of them.
    fn free(&mut self, slot: u32) {
        self.list.retain(|&(s, a, n)| {
            if s == slot {
                crate::iommu::dma_free(a, n);
            }
            s != slot
        });
    }
}

/// Gives one DMA page of a controller back (`iommu::dma_free`: out of its domain, IOTLB
/// invalidated, then freed).
fn free_dma_page(p: u64) {
    crate::iommu::dma_free(p, 1)
}

/// Time a device has for its answer to a request …
const ANSWER_MS: u64 = 2_000;
/// … and the time it has once it left [`SILENT`] of them without one, the last less than [`SILENT_MS`] ago. The requests
/// run in the timer interrupt of the first processor: a keyboard that answers none cost it six to ten seconds for each
/// of its interfaces, one with many of them the restart by the watchdog.
const HURRY_MS: u64 = 100;
const SILENT: u32 = 3;
const SILENT_MS: u64 = 60_000;

/// Ring aus TRBs (16 Byte) mit Link-TRB am Ende
struct Ring {
    base: u64,
    idx: usize,
    cycle: u32,
    /// Requests at this control endpoint without an answer, and when the last was given up (ms since the start).
    silent: u32,
    given_up: u64,
}

impl Ring {
    fn new(dma: DmaDev) -> Option<Ring> {
        Some(Ring::at(dma_alloc(dma, 1)?))
    }

    /// An empty ring in the page at `base`.
    fn at(base: u64) -> Ring {
        Ring { base, idx: 0, cycle: 1, silent: 0, given_up: 0 }
    }

    /// How long the next request at this control endpoint waits for its answer.
    fn patience(&self) -> u64 {
        let lately = crate::arch::uptime_ms() < self.given_up + SILENT_MS;
        if lately && self.silent >= SILENT { HURRY_MS } else { ANSWER_MS }
    }

    /// A request at this control endpoint got no answer.
    fn unanswered(&mut self) {
        let now = crate::arch::uptime_ms();
        self.silent = if now < self.given_up + SILENT_MS { self.silent + 1 } else { 1 };
        self.given_up = now;
    }

    /// TRB einreihen; liefert seine Adresse
    fn push(&mut self, param: u64, status: u32, control: u32) -> u64 {
        let a = self.base + self.idx as u64 * 16;
        w64(a, param);
        w32(a + 8, status);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        w32(a + 12, control | self.cycle);
        self.idx += 1;
        if self.idx == RING - 1 {
            let l = self.base + (RING as u64 - 1) * 16;
            w64(l, self.base);
            w32(l + 8, 0);
            core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
            w32(l + 12, (TRB_LINK << 10) | 2 | self.cycle);
            self.idx = 0;
            self.cycle ^= 1;
        }
        a
    }
}

#[derive(Clone, Copy)]
struct Event {
    param: u64,
    status: u32,
    control: u32,
}

impl Event {
    fn typ(&self) -> u32 {
        (self.control >> 10) & 0x3f
    }
    fn code(&self) -> u32 {
        self.status >> 24
    }
    fn slot(&self) -> u32 {
        self.control >> 24
    }
    fn ep(&self) -> u32 {
        (self.control >> 16) & 0x1f
    }
}

struct Kbd {
    slot: u32,
    dci: u32,
    buf: u64,
    last: [u8; 8],
}

struct Hc {
    index: usize,
    /// The controller as owner of all DMA buffers behind it (class drivers included).
    dma: DmaDev,
    /// Root ports.
    ports: u32,
    op: u64,
    rt: u64,
    db: u64,
    ctx: usize,
    dcbaa: u64,
    pages: Pages,
    cmd: Ring,
    ev_base: u64,
    ev_idx: usize,
    ev_cycle: u32,
    /// Slots switched on in the controller (CONFIG.MaxSlotsEn): events naming another are dropped.
    max_slots: u32,
    /// Transferringe je (Slot, DCI)
    rings: Vec<(u32, u32, Ring)>,
    pending: VecDeque<Event>,
    kbds: Vec<Kbd>,
    keys: VecDeque<char>,
    /// The hubs behind this controller (their ports are looked at for devices that come and go).
    hubs: Vec<hub::Hub>,
    /// The hub looked at last.
    next_hub: usize,
}

/// alle betriebenen Controller (Laptops haben oft mehrere: Chipsatz, Thunderbolt, Grafikkarte)
static HC: Mutex<Vec<Hc>> = Mutex::new(Vec::new());

/// Nobody works with a controller until what this gives is dropped (`pcie::pull`).
pub fn hold() -> impl Sized {
    HC.lock()
}
static NEXT_HC: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

impl Hc {
    /// The transfer ring of endpoint `dci` of `slot`; `None` once the device is gone (unplugged:
    /// `hotplug::detach_at` drops its rings) or the endpoint was dropped again – the caller then
    /// queues nothing (K-07: no panic on a device that left).
    fn ring(&mut self, slot: u32, dci: u32) -> Option<&mut Ring> {
        self.rings.iter_mut().find(|r| r.0 == slot && r.1 == dci).map(|r| &mut r.2)
    }

    /// Whether the device in `slot` has left: its rings are dropped, or its root port shows no connection
    /// (seen before `hotplug` could take the lock a failing transfer holds). Nothing to wait for or to reset.
    fn gone(&mut self, slot: u32) -> bool {
        self.ring(slot, 1).is_none()
            || crate::devices::usb::root_port(self.index, slot).is_some_and(|p| r32(self.op + 0x400 + (p as u64 - 1) * 0x10) & 1 == 0)
    }

    /// nächstes Ereignis vom Ereignisring holen
    fn next_event(&mut self) -> Option<Event> {
        let a = self.ev_base + self.ev_idx as u64 * 16;
        let control = r32(a + 12);
        if control & 1 != self.ev_cycle {
            return None;
        }
        let e = Event { param: r32(a) as u64 | (r32(a + 4) as u64) << 32, status: r32(a + 8), control };
        self.ev_idx += 1;
        if self.ev_idx == EV_RING {
            self.ev_idx = 0;
            self.ev_cycle ^= 1;
        }
        let dq = self.ev_base + self.ev_idx as u64 * 16;
        w64(self.rt + 0x20 + 0x18, dq | 8);
        Some(e)
    }

    /// Ereignisse verarbeiten (Tastatur sofort), andere zurücklegen
    fn pump(&mut self) {
        // at most one ring's worth per call: a controller that keeps filling the ring must not
        // hold the core
        for _ in 0..EV_RING {
            let Some(e) = self.next_event() else { break };
            if !gueltig(e.control, self.max_slots) {
                DROPPED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                continue;
            }
            if e.typ() == EV_TRANSFER {
                if let Some(k) = self.kbds.iter().position(|k| k.slot == e.slot() && k.dci == e.ep()) {
                    self.kbd_report(k, e.code());
                    continue;
                }
                if pointer::report(self, (e.slot(), e.ep()), e.param, e.code(), e.status & 0xff_ffff) {
                    continue;
                }
                if bt::report(self, (e.slot(), e.ep()), e.param, e.code(), e.status & 0xff_ffff) {
                    continue;
                }
                if rndis::report(self, (e.slot(), e.ep()), e.param, e.code(), e.status & 0xff_ffff) {
                    continue;
                }
                if cdc_ecm::report(self, (e.slot(), e.ep()), e.param, e.code(), e.status & 0xff_ffff) {
                    continue;
                }
                if usbchip::report(self, (e.slot(), e.ep()), e.param, e.code(), e.status & 0xff_ffff) {
                    continue;
                }
                if uvc::report(self, (e.slot(), e.ep()), e.param, e.code(), e.status & 0xff_ffff) {
                    continue;
                }
                if uac::report(self, (e.slot(), e.ep()), e.param, e.code(), e.status & 0xff_ffff) {
                    continue;
                }
            }
            if e.typ() == EV_TRANSFER || e.typ() == EV_CMD {
                if self.pending.len() >= ZURUECK_MAX {
                    self.pending.pop_front();
                    DROPPED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                }
                self.pending.push_back(e);
            }
        }
    }

    fn wait_for(&mut self, mut f: impl FnMut(&Event) -> bool, ms: u64) -> Option<Event> {
        let end = crate::arch::uptime_ms() + ms;
        loop {
            self.pump();
            if let Some(i) = self.pending.iter().position(|e| f(e)) {
                return self.pending.remove(i);
            }
            if crate::arch::uptime_ms() > end {
                return None;
            }
            crate::arch::pause();
        }
    }

    fn command(&mut self, param: u64, control: u32) -> Option<Event> {
        let a = self.cmd.push(param, 0, control);
        w32(self.db, 0);
        let e = self.wait_for(|e| e.typ() == EV_CMD && e.param == a, 1000)?;
        (e.code() == 1).then_some(e)
    }

    /// Steuerübertragung auf Endpunkt 0
    fn control(&mut self, slot: u32, rt: u8, req: u8, value: u16, index: u16, len: u16, buf: u64) -> Option<usize> {
        let setup = rt as u64 | (req as u64) << 8 | (value as u64) << 16 | (index as u64) << 32 | (len as u64) << 48;
        let input = rt & 0x80 != 0;
        let trt = if len == 0 { 0 } else if input { 3 } else { 2 };
        let ring = self.ring(slot, 1)?;
        let ms = ring.patience();
        ring.push(setup, 8, (TRB_SETUP << 10) | (1 << 6) | (trt << 16));
        if len > 0 {
            ring.push(buf, len as u32, (TRB_DATA << 10) | if input { 1 << 16 } else { 0 });
        }
        let st = ring.push(0, 0, (TRB_STATUS << 10) | (1 << 5) | if len == 0 || !input { 1 << 16 } else { 0 });
        w32(self.db + slot as u64 * 4, 1);
        // nur Ereignisse des Steuerendpunkts: ein noch ausstehendes Ereignis eines anderen Endpunkts desselben
        // Geräts (isochrone Reste einer eben beendeten Kamera-Übertragung, Code 13) ist nicht die Antwort
        let ours = |e: &Event| e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == 1 && (e.param == st || e.code() != 1);
        let answer = self.wait_for(ours, ms);
        if let Some(e) = answer.filter(|e| matches!(e.code(), 1 | 13)) {
            return Some((len as usize).saturating_sub((e.status & 0xff_ffff) as usize));
        }
        // refused (STALL), an error on the way, or no answer
        if answer.is_none() {
            self.ring(slot, 1)?.unanswered();
        }
        self.let_go(slot, 1);
        None
    }

    /// Whether the device in `slot` leaves requests without an answer ([`HURRY_MS`]): none is repeated then.
    fn mute(&mut self, slot: u32) -> bool {
        self.ring(slot, 1).is_none_or(|r| r.patience() < ANSWER_MS)
    }

    /// The interrupt endpoint `d` reports through, as (DCI, packet size, interval); `None`: it has none of its own
    /// (another interface of the device may have named the same one before).
    fn reports_at(&mut self, slot: u32, d: &Desc) -> Option<(u32, u16, u8)> {
        let &(addr, _, mp, interval) = d.eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 3)?;
        let dci = u32::from(addr & 0xf) * 2 + 1;
        (dci > 1 && self.ring(slot, dci).is_none()).then_some((dci, mp, interval))
    }

    /// The controller lets go of what is queued at an endpoint: Stop Endpoint (15), Reset Endpoint (14, for a halted
    /// one), then Set TR Dequeue Pointer (16) to the ring's next free TRB. Only then do the buffers of a transfer that
    /// was given up belong to the driver again: a device that answered later than the driver waited wrote into a page
    /// that was already somebody else's (the ring of its own next endpoint), and what was asked next waited behind it.
    fn let_go(&mut self, slot: u32, dci: u32) {
        let _ = self.command(0, (15 << 10) | (dci << 16) | (slot << 24));
        let _ = self.command(0, (14 << 10) | (dci << 16) | (slot << 24));
        let Some(r) = self.ring(slot, dci) else { return };
        let deq = (r.base + r.idx as u64 * 16) | r.cycle as u64;
        let _ = self.command(deq, (16 << 10) | (dci << 16) | (slot << 24));
        // late events of these transfers
        self.pump();
        self.pending.retain(|e| !(e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == dci));
    }

    /// Bulk-/Interrupt-Übertragung (seitenweise verkettet), liefert übertragene Bytes
    fn transfer(&mut self, slot: u32, dci: u32, buf: u64, len: usize, ms: u64) -> Option<usize> {
        let ring = self.ring(slot, dci)?;
        let mut off = 0usize;
        let mut last;
        loop {
            let a = buf + off as u64;
            let n = (4096 - (a & 0xfff) as usize).min(len - off);
            let end = off + n >= len;
            last = ring.push(a, n as u32, (TRB_NORMAL << 10) | if end { 1 << 5 } else { (1 << 4) | (1 << 2) });
            off += n;
            if end {
                break;
            }
        }
        let _ = last;
        w32(self.db + slot as u64 * 4, dci);
        let Some(e) = self.wait_for(|e| e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == dci, ms) else {
            self.let_go(slot, dci);
            return None;
        };
        matches!(e.code(), 1 | 13).then_some(len.saturating_sub((e.status & 0xff_ffff) as usize))
    }

    /// Bulk transfer of the mass storage driver (Bulk-Only): like [`Hc::transfer`], but the answer is the event of THIS transfer: the one for its last TRB, or – with a short packet – the
    /// one for the TRB where the device stopped (and the end event after it, if the controller sends one).
    /// With `transfer` the first event of the endpoint counts: a late event of an earlier transfer then
    /// answered the next one, every later transfer of the endpoint was one event behind, and a failed or
    /// timed-out transfer left the endpoint halted – every further read waited its full timeout (Beelink
    /// G1, USB stick: the installer's session needed minutes per step). A failure now resets the endpoint
    /// (stop, reset, dequeue behind the abandoned TRBs) so the next transfer starts clean.
    fn transfer_msc(&mut self, slot: u32, dci: u32, buf: u64, len: usize, ms: u64) -> Option<usize> {
        let ring = self.ring(slot, dci)?;
        let mut off = 0usize;
        // (address, offset, length) of every TRB of this transfer
        let mut trbs: Vec<(u64, usize, usize)> = Vec::new();
        loop {
            let a = buf + off as u64;
            let n = (4096 - (a & 0xfff) as usize).min(len - off);
            let end = off + n >= len;
            let at = ring.push(a, n as u32, (TRB_NORMAL << 10) | if end { (1 << 5) | (1 << 2) } else { (1 << 4) | (1 << 2) });
            trbs.push((at, off, n));
            off += n;
            if end {
                break;
            }
        }
        let last = trbs.last().map(|t| t.0).unwrap_or(0);
        w32(self.db + slot as u64 * 4, dci);
        let ours = |e: &Event| e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == dci && trbs.iter().any(|t| t.0 == e.param);
        let Some(e) = self.wait_for(ours, ms) else {
            if !self.gone(slot) {
                self.recover(slot, dci);
            }
            return None;
        };
        if !matches!(e.code(), 1 | 13) {
            self.recover(slot, dci);
            return None;
        }
        let rest = (e.status & 0xff_ffff) as usize;
        let Some(&(_, at, n)) = trbs.iter().find(|t| t.0 == e.param) else { return None };
        if e.param != last {
            // short packet in the middle: the controller may still report the end of the TD
            let _ = self.wait_for(|x| x.typ() == EV_TRANSFER && x.slot() == slot && x.ep() == dci && x.param == last, 20);
        }
        Some(at + n.saturating_sub(rest))
    }

    /// An endpoint after a failed or abandoned transfer: [`Hc::let_go`], and the device's own halt cleared
    /// (CLEAR_FEATURE ENDPOINT_HALT).
    fn recover(&mut self, slot: u32, dci: u32) {
        self.let_go(slot, dci);
        let addr = (dci / 2) as u16 | if dci % 2 == 1 { 0x80 } else { 0 };
        let _ = self.control(slot, 0x02, 0x01, 0, addr, 0, 0); // CLEAR_FEATURE(ENDPOINT_HALT)
    }
}

/// HID-Verwendung → Zeichen (deutsch/US wie die PS/2-Tastatur)
fn hid_chars(u: u8, shift: bool, altgr: bool, ctrl: bool) -> Vec<char> {
    let de = crate::drivers::ps2kbd::GERMAN.load(core::sync::atomic::Ordering::Relaxed);
    let mut v = Vec::new();
    let c = match u {
        4..=29 => {
            let mut b = b'a' + (u - 4);
            if de && b == b'y' {
                b = b'z';
            } else if de && b == b'z' {
                b = b'y';
            }
            if ctrl {
                v.push((b - b'a' + 1) as char);
                return v;
            }
            if altgr && de && b == b'q' {
                '@'
            } else if shift {
                (b - 32) as char
            } else {
                b as char
            }
        }
        30..=39 => {
            let n = (u - 30 + 1) % 10;
            if altgr && de {
                match n {
                    7 => '{',
                    8 => '[',
                    9 => ']',
                    0 => '}',
                    2 => '²',
                    _ => return v,
                }
            } else if shift {
                if de {
                    ['=', '!', '"', '§', '$', '%', '&', '/', '(', ')'][n as usize]
                } else {
                    [')', '!', '@', '#', '$', '%', '^', '&', '*', '('][n as usize]
                }
            } else {
                (b'0' + n) as char
            }
        }
        40 => '\r',
        41 => '\x1b',
        42 => '\x08',
        43 => '\t',
        44 => ' ',
        45 => if de { if altgr { '\\' } else if shift { '?' } else { 'ß' } } else if shift { '_' } else { '-' },
        46 => if de { if shift { '`' } else { '´' } } else if shift { '+' } else { '=' },
        47 => if de { if shift { 'Ü' } else { 'ü' } } else if shift { '{' } else { '[' },
        48 => if de { if altgr { '~' } else if shift { '*' } else { '+' } } else if shift { '}' } else { ']' },
        49 | 50 => if de { if shift { '\'' } else { '#' } } else if shift { '|' } else { '\\' },
        51 => if de { if shift { 'Ö' } else { 'ö' } } else if shift { ':' } else { ';' },
        52 => if de { if shift { 'Ä' } else { 'ä' } } else if shift { '"' } else { '\'' },
        53 => if de { if shift { '°' } else { '^' } } else if shift { '~' } else { '`' },
        54 => if shift { if de { ';' } else { '<' } } else { ',' },
        55 => if shift { if de { ':' } else { '>' } } else { '.' },
        56 => if de { if shift { '_' } else { '-' } } else if shift { '?' } else { '/' },
        100 => if de { if altgr { '|' } else if shift { '>' } else { '<' } } else { '\\' },
        79 | 80 | 81 | 82 => {
            v.extend(['\x1b', '[', ['C', 'D', 'B', 'A'][(u - 79) as usize]]);
            return v;
        }
        76 => {
            v.extend(['\x1b', '[', '3', '~']);
            return v;
        }
        74 | 77 => {
            v.extend(['\x1b', '[', if u == 74 { 'H' } else { 'F' }]);
            return v;
        }
        _ => return v,
    };
    v.push(c);
    v
}

/// Take what keyboards and pointers reported (the driver uses no interrupts). From the kernel's
/// regular poll: without it reports were only taken when the console asked for a key – about a
/// dozen times a second on a machine whose screen is not the console's, which is what made a
/// mouse crawl (measured on the Beelink: 12 reports a second instead of 125). The records of a Bluetooth
/// controller a program has open come in here as well: its reader waits for `waitkey::Key::BLUETOOTH`.
/// `false`: somebody else works with a controller, nobody looked.
pub fn pump_input() -> bool {
    let Some(mut g) = HC.try_lock() else { return false };
    for hc in g.iter_mut() {
        if !hc.kbds.is_empty() || pointer::any(hc.index) || bt::held(hc.index) {
            hc.pump();
        }
    }
    true
}

/// Zeichen von USB-Tastaturen (für Konsole und Terminal)
pub fn poll_key() -> Option<char> {
    let mut g = HC.try_lock()?;
    for hc in g.iter_mut() {
        if hc.keys.is_empty() && (!hc.kbds.is_empty() || pointer::any(hc.index) || bt::any(hc.index)) {
            crate::kernspeed::timed(4, || hc.pump());
        }
        if let Some(c) = hc.keys.pop_front() {
            return Some(c);
        }
    }
    None
}

// ------------------------------------------------------------------ Geräte anmelden

struct Desc {
    class: u8,
    sub: u8,
    proto: u8,
    iface: u8,
    alt: u8,
    config: u8,
    eps: Vec<(u8, u8, u16, u8)>, // (Adresse, Attribute, max. Paket, Intervall)
}

/// Kontext-Zeiger: Eingabekontext hat einen Steuerkontext vor dem Slot-Kontext
fn ictx(base: u64, ctx: usize, idx: usize) -> u64 {
    base + (idx * ctx) as u64
}

fn enable_port(hc: &Hc, port: u32) -> Option<u32> {
    let pr = hc.op + 0x400 + (port as u64 - 1) * 0x10;
    let sc = r32(pr);
    if sc & 1 == 0 {
        return None;
    }
    // RW1C-Bits nicht versehentlich löschen: nur PP behalten
    let keep = sc & 0x0e00_c3e0 & !(1 << 1) & !(0x1f << 17);
    if sc & 2 == 0 {
        w32(pr, keep | (1 << 4)); // Rücksetzen
        wait(|| r32(pr) & (1 << 21) != 0 || r32(pr) & 2 != 0, 500);
        crate::arch::sleep_us(20_000);
    }
    let sc = r32(pr);
    w32(pr, (sc & 0x0e00_c3e0 & !(1 << 1)) | (0x7f << 17)); // Änderungsbits quittieren
    if sc & 2 == 0 {
        return None;
    }
    Some((sc >> 10) & 0xf)
}

/// Lage eines Geräts im USB-Baum: Anschluss am Controller, Route (4 Bit je Hub-Ebene), Tiefe,
/// Übersetzer (TT: Slot und Anschluss des High-Speed-Hubs) für Low-/Full-Speed-Geräte
#[derive(Clone, Copy)]
struct Lage {
    root: u32,
    route: u32,
    depth: u32,
    tt_slot: u32,
    tt_port: u32,
}

impl Lage {
    fn wurzel(port: u32) -> Lage {
        Lage { root: port, route: 0, depth: 0, tt_slot: 0, tt_port: 0 }
    }
    fn name(&self) -> String {
        let mut s = format!("{}", self.root);
        for i in 0..self.depth {
            s += &format!(".{}", (self.route >> (4 * i)) & 0xf);
        }
        s
    }
}

/// Schnittstellen und Endpunkte aus einem Konfigurations-Deskriptor ziehen.
fn parse_descs(cd: &[u8], config: u8) -> Vec<Desc> {
    let mut ifs: Vec<Desc> = Vec::new();
    let mut o = 0usize;
    while o + 2 <= cd.len() {
        let l = cd[o] as usize;
        if l < 2 || o + l > cd.len() {
            break;
        }
        match cd[o + 1] {
            4 if l >= 9 => ifs.push(Desc { class: cd[o + 5], sub: cd[o + 6], proto: cd[o + 7], iface: cd[o + 2], alt: cd[o + 3], config, eps: Vec::new() }),
            5 if l >= 7 => {
                if let Some(d) = ifs.last_mut() {
                    d.eps.push((cd[o + 2], cd[o + 3], u16::from_le_bytes([cd[o + 4], cd[o + 5]]) & 0x7ff, cd[o + 6]));
                }
            }
            _ => {}
        }
        o += l;
    }
    ifs
}

/// Gives the device at `lage` a slot and sets it up; a device that fails on the way gives the slot and all
/// its memory back (it is not in the device list yet, so nothing else would).
fn attach(hc: &mut Hc, lage: Lage, speed: u32) -> core::result::Result<String, String> {
    let ev = hc.command(0, TRB_ENABLE_SLOT << 10).ok_or("Slot freigeben fehlgeschlagen")?;
    let slot = ev.slot();
    let done = set_up(hc, lage, speed, slot);
    if done.is_err() {
        teardown::forget(hc, slot);
    }
    done
}

fn set_up(hc: &mut Hc, lage: Lage, speed: u32, slot: u32) -> core::result::Result<String, String> {
    let port = lage.root;
    let ctx = hc.ctx;
    let out = hc.pages.take(slot, 1).ok_or("kein Speicher")?;
    let inp = hc.pages.take(slot, 1).ok_or("kein Speicher")?;
    w64(hc.dcbaa + slot as u64 * 8, out);
    let ep0 = Ring::new(hc.dma).ok_or("kein Speicher")?;
    let ep0_base = ep0.base;
    hc.rings.push((slot, 1, ep0));
    let mps: u32 = match speed {
        2 => 8,
        1 => 8,
        3 => 64,
        _ => 512,
    };
    // Eingabe-Steuerkontext: Slot (A0) und EP0 (A1) hinzufügen
    w32(inp + 4, 0b11);
    let sc = ictx(inp, ctx, 1);
    w32(sc, (1 << 27) | (speed << 20) | (lage.route & 0xf_ffff));
    w32(sc + 4, port << 16);
    w32(sc + 8, lage.tt_slot | (lage.tt_port << 8));
    let e0 = ictx(inp, ctx, 2);
    w32(e0 + 4, (3 << 1) | (4 << 3) | (mps << 16));
    w64(e0 + 8, ep0_base | 1);
    w32(e0 + 16, 8);
    hc.command(inp, (TRB_ADDRESS << 10) | (slot << 24)).ok_or("Adresse vergeben fehlgeschlagen")?;
    crate::arch::sleep_us(10_000); // SetAddress-Erholzeit (USB 2.0 9.2.6.3; der USB-2-Hub eines USB-C-Docks braucht sie)
    let buf = hc.pages.take(slot, 1).ok_or("kein Speicher")?;
    // Gerätebeschreibung (erst 8 Byte für die Paketgröße von EP0)
    hc.control(slot, 0x80, 6, 0x0100, 0, 8, buf).ok_or("Gerätebeschreibung fehlt")?;
    // SAFETY: `buf` is a fresh DMA page of this controller; the 8-byte control transfer has completed.
    let real = unsafe { *((buf + 7) as *const u8) } as u32;
    if speed <= 2 && real != mps && real != 0 {
        // SAFETY: `inp` is this device's input context page (DMA, 4096 bytes), idle between commands.
        unsafe { core::ptr::write_bytes(inp as *mut u8, 0, 4096) };
        w32(inp + 4, 0b10);
        w32(e0 + 4, (3 << 1) | (4 << 3) | (real << 16));
        hc.command(inp, (TRB_EVAL_CTX << 10) | (slot << 24));
    }
    hc.control(slot, 0x80, 6, 0x0100, 0, 18, buf).ok_or("Gerätebeschreibung fehlt")?;
    // SAFETY: completed 18-byte transfer into the DMA page `buf` (4096 bytes).
    let dd: Vec<u8> = unsafe { core::slice::from_raw_parts(buf as *const u8, 18) }.to_vec();
    let (vid, pid) = (u16::from_le_bytes([dd[8], dd[9]]), u16::from_le_bytes([dd[10], dd[11]]));
    // Konfigurationen lesen (USB-Netz in QEMU und manche Tether bieten zwei: RNDIS + CDC-ECM):
    // höchstens zwei, jede Kennung mit ihrem rohen Deskriptor und ihren Schnittstellen.
    let num_cfg = (dd[17] as usize).max(1).min(2);
    let mut configs: Vec<(u8, Vec<u8>, Vec<Desc>)> = Vec::new();
    for ci in 0..num_cfg {
        hc.control(slot, 0x80, 6, 0x0200 | ci as u16, 0, 9, buf).ok_or("Konfiguration fehlt")?;
        // SAFETY: completed 9-byte transfer into `buf`; read unaligned (wTotalLength at offset 2).
        let total = unsafe { core::ptr::read_unaligned((buf + 2) as *const u16) }.min(4096) as usize;
        hc.control(slot, 0x80, 6, 0x0200 | ci as u16, 0, total as u16, buf).ok_or("Konfiguration fehlt")?;
        // SAFETY: `total <= 4096` (clamped above) stays inside the DMA page `buf`; the transfer completed.
        let cd: Vec<u8> = unsafe { core::slice::from_raw_parts(buf as *const u8, total) }.to_vec();
        let cfg_val = *cd.get(5).ok_or("Konfiguration zu kurz")?;
        let ifs = parse_descs(&cd, cfg_val);
        configs.push((cfg_val, cd, ifs));
    }
    // Netzfunktion wählen: zuerst RNDIS (Handy-Tether, QEMU usb-net Konfiguration 1, wie Linux),
    // dann CDC-ECM (Dongles), sonst die erste Konfiguration.
    let pick = configs
        .iter()
        .position(|(_, _, ifs)| ifs.iter().any(|d| d.class == 0x02 && d.sub == 0x02 && d.proto == 0xff))
        .or_else(|| configs.iter().position(|(_, _, ifs)| ifs.iter().any(|d| d.class == 0x02 && d.sub == 0x06)))
        .or_else(|| configs.iter().position(|(_, _, ifs)| ifs.iter().any(cdc_ecm::is_ctrl)))
        .unwrap_or(0);
    let (cfg_val, chosen, ifs) = configs.swap_remove(pick);
    if vid == dl3::VENDOR {
        crate::kprintln!("[dl3] {vid:04x}:{pid:04x} display={}{}", ifs.iter().any(dl3::is_display), dl3::describe(&chosen, &ifs));
    }
    hc.control(slot, 0x00, 9, cfg_val as u16, 0, 0, 0).ok_or("Konfiguration setzen fehlgeschlagen")?;
    let mut what = format!("{vid:04x}:{pid:04x}");
    let mut hub: Option<(u32, u64, bool)> = None;
    let mut bt_bound = false;
    let mut cam_bound = false;
    let mut sound_bound = false;
    let mut net_bound = false;
    let mut hid = 0;
    for d in &ifs {
        // (each keyboard or mouse needs an input endpoint of its own, and a device has fifteen)
        hid += u32::from(d.class == 3);
        if d.class == 3 && hid > 15 {
            continue;
        }
        if d.class == 9 && hub.is_none() {
            // Hub (USB 2.0 Kap. 11 / USB 3.2 Kap. 10)
            let ss = speed >= 4;
            let typ: u16 = if ss { 0x2A } else { 0x29 };
            hc.control(slot, 0xA0, 6, typ << 8, 0, 12, buf).ok_or("Hub-Beschreibung fehlt")?;
            // SAFETY: the 12-byte hub descriptor transfer into the DMA page `buf` completed; bytes 2..6
            // lie inside it (wHubCharacteristics read unaligned).
            let (nports, chars, pwr) = unsafe { (*((buf + 2) as *const u8) as u32, core::ptr::read_unaligned((buf + 3) as *const u16) as u32, *((buf + 5) as *const u8) as u64 * 2) };
            let ttt = if ss { 0 } else { (chars >> 5) & 3 };
            let mtt = !ss && d.proto == 2;
            let eps: Vec<(u32, u32, u32, u8)> = d
                .eps
                .iter()
                .filter(|e| e.0 & 0x80 != 0 && e.1 & 3 == 3)
                .map(|&(a, _, mp, iv)| ((a as u32 & 0xf) * 2 + 1, 7, mp as u32, iv))
                .take(1)
                .collect();
            config_ep_x(hc, slot, inp, out, speed, &eps, Some((nports, mtt, ttt)))?;
            if ss {
                hc.control(slot, 0x20, 12, lage.depth as u16, 0, 0, 0); // SET_HUB_DEPTH
            }
            what = format!("Hub mit {nports} Anschlüssen {what}");
            hub = Some((nports, pwr, ss));
        } else if d.class == 3 && d.sub == 1 && d.proto == 1 {
            if let Some(kind) = kbd::attach(hc, slot, (inp, out, speed), d)? {
                what = format!("{kind} {what}");
            }
        } else if d.class == 3 {
            // mouse or tablet (report descriptor with X and Y)
            if let Some(kind) = pointer::attach(hc, slot, (inp, out, speed), d)? {
                what = format!("{kind} {what}");
            }
        } else if bt::is_bt(d) && !bt_bound {
            // Bluetooth primary controller: interface 0 (events, ACL); the SCO interface has no
            // interrupt/bulk endpoints and is left alone
            match bt::attach(hc, slot, (inp, out, speed), d, vid) {
                Ok(n) => {
                    bt_bound = true;
                    what = format!("Bluetooth hci{n} {what}");
                }
                Err(e) if d.eps.iter().any(|e| e.1 & 3 == 3) => crate::kprintln!("[xhci] {e}"),
                Err(_) => {}
            }
        } else if d.class == 0x0E && d.sub == 1 && !cam_bound {
            // camera (video class): only the descriptors now, the stream starts when the node opens
            if let Some((w, h)) = uvc::attach(hc, slot, (inp, out, speed), &chosen) {
                cam_bound = true;
                what = format!("Kamera {w}x{h} MJPEG {what}");
            }
        } else if d.class == 1 && d.sub == 2 && !sound_bound {
            // sound card (audio class 1.0 and 2.0): the descriptors and the clocks' rates now, the streams start when its node opens
            if let Some((n, plays, records)) = uac::attach(hc, slot, (inp, out, speed), &chosen, (&dd, &lage.name(), buf)) {
                sound_bound = true;
                let kind = match (plays, records) {
                    (true, true) => "Ausgabe und Mikrofon",
                    (true, false) => "Ausgabe",
                    _ => "Mikrofon",
                };
                what = format!("Tonkarte usb{n} ({kind}) {what}");
            }
        } else if cdc_ecm::is_ctrl(d) && !net_bound {
            // CDC-ECM- oder CDC-NCM-Steuer-Schnittstelle (USB-C-zu-Ethernet-Dongles; QEMU usb-net Konfiguration 2)
            match cdc_ecm::attach(hc, slot, (inp, out, speed), d, &ifs, &chosen, buf) {
                Ok(Some(n)) => {
                    net_bound = true;
                    what = format!("USB-Netz {n} {what}");
                }
                Ok(None) => {}
                Err(e) => crate::kprintln!("[usb-net] {e}"),
            }
        } else if rndis::is_data_iface(d) && !net_bound {
            // CDC-Daten-Schnittstelle: Teil einer RNDIS-USB-Netzfunktion (Handy-Tethering, QEMU usb-net).
            // rndis::attach prüft die Steuer-Schnittstelle; keine RNDIS-Funktion → Ok(None).
            match rndis::attach(hc, slot, (inp, out, speed), d, &ifs, buf) {
                Ok(Some(n)) => {
                    net_bound = true;
                    what = format!("USB-Netz {n} {what}");
                }
                Ok(None) => {}
                Err(e) => crate::kprintln!("[usb-net] {e}"),
            }
        } else if vid == dl3::VENDOR && dl3::is_display(d) {
            // DisplayLink DL3 display function (test branch): its session is opened from the regular poll
            let Some(&(ina, _, inmp, _)) = d.eps.iter().find(|e| e.0 == 0x84) else { continue };
            let Some(&(outa, _, outmp, _)) = d.eps.iter().find(|e| e.0 == 0x02) else { continue };
            let (din, dout) = ((ina as u32 & 0xf) * 2 + 1, (outa as u32 & 0xf) * 2);
            config_ep(hc, slot, inp, out, speed, &[(din, 6, inmp as u32, 0), (dout, 2, outmp as u32, 0)])?;
            dl3::attach(hc, slot, d.iface, (dout, din));
        } else if let (0xff, false, Some(chip)) = (d.class, net_bound, ultar_usbnetz::hersteller::baustein(vid, pid)) {
            // Netzadapter mit eigenem Protokoll (AX88179, RTL8153); CDC geht vor, wo das Gerät es anbietet
            match usbchip::attach(hc, slot, (inp, out, speed), chip, &chosen, buf) {
                Ok(n) => {
                    net_bound = true;
                    what = format!("USB-Netz {n} {what}");
                }
                Err(e) => crate::kprintln!("[usb-net] {e}"),
            }
        } else if d.class == 8 && d.sub == 6 && d.proto == 0x50 {
            // Massenspeicher (Bulk-Only, SCSI)
            let Some(&(ina, _, inmp, _)) = d.eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 2) else { continue };
            let Some(&(outa, _, outmp, _)) = d.eps.iter().find(|e| e.0 & 0x80 == 0 && e.1 & 3 == 2) else { continue };
            let (din, dout) = ((ina as u32 & 0xf) * 2 + 1, (outa as u32 & 0xf) * 2);
            config_ep(hc, slot, inp, out, speed, &[(din, 6, inmp as u32, 0), (dout, 2, outmp as u32, 0)])?;
            let _ = d.config;
            let disk = disk::UsbDisk::new(hc, slot, din, dout, d.iface as u16)?;
            what = format!("Datenträger {} ({what})", disk.describe());
            disk.announce();
            BLOCK.lock().push(Box::new(disk));
        }
    }
    hotplug::register(hc, &lage, slot, speed, &dd, &ifs);
    if let Some((ports, pwr_ms, ss)) = hub {
        crate::kprintln!("[xhci] Port {}: {what}", lage.name());
        hub::start(hc, hub::Hub { slot, ports, pwr_ms, ss, speed, lage, buf: 0, again: 0 });
        return Ok(format!("Hub {vid:04x}:{pid:04x} fertig"));
    }
    Ok(what)
}

/// Endpunkte einrichten: (DCI, Typ, max. Paket, Intervall)
fn config_ep(hc: &mut Hc, slot: u32, inp: u64, out: u64, speed: u32, eps: &[(u32, u32, u32, u8)]) -> core::result::Result<(), String> {
    config_ep_x(hc, slot, inp, out, speed, eps, None)
}

/// wie `config_ep`, für Hubs zusätzlich Slot-Kontext: Hub-Bit, MTT, Zahl der Anschlüsse, TT-Denkzeit
fn config_ep_x(
    hc: &mut Hc,
    slot: u32,
    inp: u64,
    out: u64,
    speed: u32,
    eps: &[(u32, u32, u32, u8)],
    hub: Option<(u32, bool, u32)>,
) -> core::result::Result<(), String> {
    let ctx = hc.ctx;
    // SAFETY: `inp` is the device's input context page (DMA, 4096 bytes); no command uses it now.
    unsafe { core::ptr::write_bytes(inp as *mut u8, 0, 4096) };
    let mut add = 1u32;
    let mut maxdci = 1;
    for &(dci, _, _, _) in eps {
        add |= 1 << dci;
        maxdci = maxdci.max(dci);
    }
    w32(inp + 4, add);
    // Slot-Kontext aus dem Ausgabekontext übernehmen, Zahl der Kontexte anpassen
    let sc = ictx(inp, ctx, 1);
    for i in 0..4 {
        w32(sc + i * 4, r32(out + i * 4));
    }
    w32(sc, (r32(sc) & !(0x1f << 27)) | (maxdci.max((r32(out) >> 27) & 0x1f) << 27));
    if let Some((nports, mtt, ttt)) = hub {
        w32(sc, r32(sc) | (1 << 26) | if mtt { 1 << 25 } else { 0 });
        w32(sc + 4, (r32(sc + 4) & 0x00ff_ffff) | (nports.min(255) << 24));
        w32(sc + 8, (r32(sc + 8) & !(3 << 16)) | (ttt << 16));
    }
    for &(dci, typ, mp, interval) in eps {
        let ring = Ring::new(hc.dma).ok_or("kein Speicher")?;
        let base = ring.base;
        hc.rings.push((slot, dci, ring));
        let ec = ictx(inp, ctx, dci as usize + 1);
        // isochronous (1 OUT, 5 IN): bInterval is 2^(n-1) frames (full speed) or microframes
        let iso = typ == 1 || typ == 5;
        let iv = if typ == 7 {
            // Intervall in 125-µs-Einheiten (2^n): Voll-/Niedriggeschwindigkeit in ms → ×8
            let us = if speed <= 2 { (interval.max(1) as u32) * 8 } else { 1 << (interval.clamp(1, 16) - 1) };
            31 - us.max(1).leading_zeros()
        } else if iso {
            interval.clamp(1, 16) as u32 - 1 + if speed <= 2 { 3 } else { 0 }
        } else {
            0
        };
        w32(ec, iv << 16);
        // isochronous: no error retries, high-speed transactions per microframe as Max Burst
        let (cerr, burst) = if iso { (0, (mp >> 11) & 3) } else { (3, 0) };
        w32(ec + 4, (cerr << 1) | (typ << 3) | (burst << 8) | ((mp & 0x7ff) << 16));
        w64(ec + 8, base | 1);
        // interrupt: Max ESIT Payload (bits 31:16, one packet times the high-speed multiplier) and
        // the average TRB length; a periodic endpoint without its payload gets no bandwidth on
        // some host controllers
        let esit = (mp & 0x7ff) * (((mp >> 11) & 3) + 1);
        w32(ec + 16, if typ == 7 { (esit << 16) | (mp & 0x7ff).min(8) } else if iso { (esit << 16) | esit } else { 1024 });
    }
    hc.command(inp, (TRB_CONFIG_EP << 10) | (slot << 24)).ok_or("Endpunkte einrichten fehlgeschlagen")?;
    Ok(())
}

// ------------------------------------------------------------------ Controller

/// The controller's register blocks and figures.
struct Regs {
    op: u64,
    rt: u64,
    db: u64,
    hcs2: u32,
    hcc1: u32,
    max_slots: u32,
    ports: u32,
    ctx: usize,
}

impl Regs {
    fn read(base: u64) -> Regs {
        let (hcs1, hcc1) = (r32(base + 4), r32(base + 0x10));
        Regs {
            op: base + (r32(base) & 0xff) as u64,
            rt: base + (r32(base + 0x18) & !0x1f) as u64,
            db: base + (r32(base + 0x14) & !3) as u64,
            hcs2: r32(base + 8),
            hcc1,
            max_slots: (hcs1 & 0xff).min(32),
            ports: hcs1 >> 24,
            ctx: if hcc1 & 4 != 0 { 64 } else { 32 },
        }
    }
}

/// Übergabe vom BIOS (erweiterte Fähigkeit 1)
fn take_over(base: u64, hcc1: u32) {
    let mut x = ((hcc1 >> 16) as u64) << 2;
    while x != 0 {
        let cap = base + x;
        let v = r32(cap);
        if v & 0xff == 1 {
            w32(cap, v | (1 << 24));
            wait(|| r32(cap) & (1 << 16) == 0, 1000);
            w32(cap + 4, r32(cap + 4) & 0xffff_e000);
        }
        let next = (v >> 8) & 0xff;
        x = if next == 0 { 0 } else { x + ((next as u64) << 2) };
    }
}

/// Gives the reset controller its memory (slot 0 of `pages`) and starts it: context table, command ring,
/// event ring.
fn start(r: &Regs, pages: &mut Pages) -> Result<(u64, Ring, u64)> {
    const NO_MEMORY: &str = "kein Speicher";
    w32(r.op + 0x38, r.max_slots);
    let dcbaa = pages.take(0, 1).ok_or(NO_MEMORY)?;
    let sp = ((r.hcs2 >> 27) & 0x1f) | (((r.hcs2 >> 21) & 0x1f) << 5);
    if sp > 0 {
        let arr = pages.take(0, 1).ok_or(NO_MEMORY)?;
        for i in 0..sp.min(512) as u64 {
            w64(arr + i * 8, pages.take(0, 1).ok_or(NO_MEMORY)?);
        }
        w64(dcbaa, arr);
    }
    w64(r.op + 0x30, dcbaa);
    let cmd = Ring::at(pages.take(0, 1).ok_or(NO_MEMORY)?);
    w64(r.op + 0x18, cmd.base | 1);
    // Ereignisring mit einem Segment
    let ev = pages.take(0, EV_RING * 16 / 4096).ok_or(NO_MEMORY)?;
    let erst = pages.take(0, 1).ok_or(NO_MEMORY)?;
    w64(erst, ev);
    w32(erst + 8, EV_RING as u32);
    let ir = r.rt + 0x20;
    w32(ir + 8, 1);
    w64(ir + 0x18, ev);
    w64(ir + 0x10, erst);
    w32(ir, r32(ir) & !2); // keine Interrupts
    w32(r.op, 1); // starten
    if !wait(|| r32(r.op + 4) & 1 == 0, 1000) {
        return Err("startet nicht".into());
    }
    Ok((dcbaa, cmd, ev))
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-xhci"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.class == 0x0c && d.subclass == 0x03 && d.prog_if == 0x30
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// A disk behind the controller that something holds, an open camera, sound card or Bluetooth node.
    fn in_use(&self, d: &PciDev) -> bool {
        teardown::busy(DmaDev::of(d))
    }
    fn remove(&self, d: &PciDev) -> Result<()> {
        teardown::remove(d)
    }
    fn failed(&self, d: &PciDev) -> bool {
        teardown::failed(DmaDev::of(d))
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let bar = d.bars[0].filter(|b| !b.io).ok_or("BAR0 fehlt")?;
        d.enable();
        let regs = Regs::read(bar.addr);
        take_over(bar.addr, regs.hcc1);
        // anhalten, zurücksetzen
        if !teardown::reset(regs.op) {
            return Err("Rücksetzen hängt".into());
        }
        let mut pages = Pages { dma: DmaDev::of(d), list: Vec::new() };
        let (dcbaa, cmd, ev) = match start(&regs, &mut pages) {
            Ok(x) => x,
            Err(e) => {
                // only a controller that confirms its reset gives its memory back
                if teardown::reset(regs.op) {
                    pages.free(0);
                }
                return Err(e);
            }
        };
        let Regs { op, rt, db, max_slots, ports, ctx, .. } = regs;
        crate::kprintln!("[xhci] Controller {:04x}:{:04x}: {} Port(s), {} Slots, Kontext {} Byte", d.vendor, d.device, ports, max_slots, ctx);
        let index = teardown::free_index();
        let mut hc = Hc { index, dma: pages.dma, ports, op, rt, db, ctx, dcbaa, pages, cmd, ev_base: ev, ev_idx: 0, ev_cycle: 1, max_slots, rings: Vec::new(), pending: VecDeque::new(), kbds: Vec::new(), hubs: Vec::new(), next_hub: 0, keys: VecDeque::new() };
        // Anschlüsse mit Strom versorgen (falls der Controller das verlangt, HCCPARAMS1.PPC)
        if regs.hcc1 & 8 != 0 {
            for p in 1..=ports {
                let pr = op + 0x400 + (p as u64 - 1) * 0x10;
                let sc = r32(pr);
                if sc & (1 << 9) == 0 {
                    w32(pr, (sc & 0x0e00_c3e0 & !(1 << 1)) | (1 << 9));
                }
            }
            crate::arch::sleep_us(20_000);
        }
        // Geräte an den Anschlüssen anmelden (USB-3-Verbindungen brauchen etwas Zeit zum Aufbau)
        crate::arch::sleep_us(300_000);
        for p in 1..=ports {
            hotplug::attach_port(&mut hc, p);
        }
        HC.lock().push(hc);
        // Events are polled (timer tick, `irq::timer_pump`) unless the kernel is built with the feature
        // `xhci-irq`: why the first design froze the Beelink on 04.12. and what the second one does
        // differently stands in `irq.rs`; it stays off until it ran on the device (OFFEN-PLAN 4.7b).
        if USE_INTERRUPT {
            match irq::setup(d, op, rt) {
                Ok(v) => crate::kprintln!("[xhci] controller {index}: interrupt vector {v:#x}"),
                Err(e) => crate::kprintln!("[xhci] controller {index}: no interrupt ({e}), events are polled"),
            }
        }
        Ok(())
    }
}
