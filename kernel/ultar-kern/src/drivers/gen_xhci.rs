//! Ultar-Kern – Treiber „gen-xhci“ (Treiber-Werkstatt).
//! Gerät: USB-3-Hostcontroller (xHCI) · Norm: eXtensible Host Controller Interface 1.2 (Intel, öffentlich),
//! USB 2.0/3.2 Kapitel 9 (Geräteanmeldung), HID 1.11 (Boot-Tastatur), USB Mass Storage BOT 1.0 + SCSI (SPC/SBC).
//! Auftrag: werkstatt/auftraege/xhci.md · Status: ausgeschrieben, in QEMU (qemu-xhci, usb-kbd, usb-storage) geprüft.
//!
//! Abfragebetrieb ohne Interrupts: Befehlsring, ein Ereignisring, Transferring je Endpunkt.
//! Unterstützt: Übergabe vom BIOS, Rücksetzen der Anschlüsse, Geräte am Controller und hinter Hubs
//! (USB 2.0 Kap. 11 / USB 3.2 Kap. 10, bis 5 Ebenen, Übersetzer/TT für Low-/Full-Speed hinter High-Speed-Hubs),
//! Boot-Tastaturen (Zeichen landen in der Konsole) und USB-Sticks/Festplatten (als Datenträger `usbN`).

use crate::driver::{BlockDev, Driver, Result, BLOCK};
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
pub(crate) const USE_INTERRUPT: bool = false;
mod net_common;
mod pointer;
mod rndis;
pub mod uac;
pub mod uvc;
mod uvc_bulk;
pub use hotplug::hotplug;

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

/// Gives one DMA page of a controller back (`iommu::dma_free`: out of its domain, IOTLB
/// invalidated, then freed).
fn free_dma_page(p: u64) {
    crate::iommu::dma_free(p, 1)
}

/// Ring aus TRBs (16 Byte) mit Link-TRB am Ende
struct Ring {
    base: u64,
    idx: usize,
    cycle: u32,
}

impl Ring {
    fn new(dma: DmaDev) -> Option<Ring> {
        Some(Ring { base: dma_alloc(dma, 1)?, idx: 0, cycle: 1 })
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
        ring.push(setup, 8, (TRB_SETUP << 10) | (1 << 6) | (trt << 16));
        if len > 0 {
            ring.push(buf, len as u32, (TRB_DATA << 10) | if input { 1 << 16 } else { 0 });
        }
        let st = ring.push(0, 0, (TRB_STATUS << 10) | (1 << 5) | if len == 0 || !input { 1 << 16 } else { 0 });
        w32(self.db + slot as u64 * 4, 1);
        // nur Ereignisse des Steuerendpunkts: ein noch ausstehendes Ereignis eines anderen Endpunkts desselben
        // Geräts (isochrone Reste einer eben beendeten Kamera-Übertragung, Code 13) ist nicht die Antwort
        let e = self.wait_for(|e| e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == 1 && (e.param == st || e.code() != 1), 2000)?;
        if e.code() == 6 {
            // STALL (Gerät lehnt die Anfrage ab): Endpunkt 0 wieder freigeben, sonst schlagen alle weiteren Anfragen fehl
            self.reset_ep(slot, 1);
            return None;
        }
        matches!(e.code(), 1 | 13).then_some(len as usize - (e.status & 0xff_ffff) as usize)
    }

    /// Angehaltenen Endpunkt zurücksetzen (Reset Endpoint) und den Ring an die aktuelle Schreibstelle setzen
    fn reset_ep(&mut self, slot: u32, dci: u32) {
        self.command(0, (14 << 10) | (dci << 16) | (slot << 24));
        let Some(r) = self.ring(slot, dci) else { return };
        let deq = (r.base + r.idx as u64 * 16) | r.cycle as u64;
        self.command(deq, (16 << 10) | (dci << 16) | (slot << 24));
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
        let e = self.wait_for(|e| e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == dci, ms)?;
        if !matches!(e.code(), 1 | 13) {
            return None;
        }
        Some(len - (e.status & 0xff_ffff) as usize)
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

    /// An endpoint after a failed or abandoned transfer: Stop Endpoint (15), Reset Endpoint (14, for a
    /// halted one), then Set TR Dequeue Pointer (16) to the ring's next free TRB, so TRBs the device never
    /// finished are skipped; and the device's own halt cleared (CLEAR_FEATURE ENDPOINT_HALT).
    fn recover(&mut self, slot: u32, dci: u32) {
        let _ = self.command(0, (15 << 10) | (dci << 16) | (slot << 24));
        let _ = self.command(0, (14 << 10) | (dci << 16) | (slot << 24));
        let Some(r) = self.ring(slot, dci) else { return };
        let deq = (r.base + r.idx as u64 * 16) | r.cycle as u64;
        let _ = self.command(deq, (16 << 10) | (dci << 16) | (slot << 24));
        // drop late events of the abandoned transfer
        self.pump();
        self.pending.retain(|e| !(e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == dci));
        if dci > 1 {
            let addr = (dci / 2) as u16 | if dci % 2 == 1 { 0x80 } else { 0 };
            let _ = self.control(slot, 0x02, 0x01, 0, addr, 0, 0); // CLEAR_FEATURE(ENDPOINT_HALT)
        }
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
/// mouse crawl (measured on the Beelink: 12 reports a second instead of 125).
pub fn pump_input() {
    let Some(mut g) = HC.try_lock() else { return };
    for hc in g.iter_mut() {
        if !hc.kbds.is_empty() || pointer::any(hc.index) {
            hc.pump();
        }
    }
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

fn attach(hc: &mut Hc, lage: Lage, speed: u32) -> core::result::Result<String, String> {
    let port = lage.root;
    let ev = hc.command(0, TRB_ENABLE_SLOT << 10).ok_or("Slot freigeben fehlgeschlagen")?;
    let slot = ev.slot();
    let ctx = hc.ctx;
    let out = dma_alloc(hc.dma, 1).ok_or("kein Speicher")?;
    let inp = dma_alloc(hc.dma, 1).ok_or("kein Speicher")?;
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
    let buf = dma_alloc(hc.dma, 1).ok_or("kein Speicher")?;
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
        let cfg_val = cd[5];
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
    for d in &ifs {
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
            if let Some((n, plays, records)) = uac::attach(hc, slot, (inp, out, speed), &chosen) {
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
            let disk = UsbDisk::new(hc, slot, din, dout, d.iface as u16)?;
            what = format!("Datenträger {} {} MB ({what})", disk.name, disk.sectors * disk.bsize as u64 >> 20);
            USB_DISKS.lock().push((hc.index, slot, disk.left.clone()));
            BLOCK.lock().push(Box::new(disk));
        }
    }
    hotplug::register(hc, &lage, slot, speed, &dd, &ifs);
    if let Some((nports, pwr, ss)) = hub {
        crate::kprintln!("[xhci] Port {}: {what}", lage.name());
        hub::start(hc, hub::Hub { slot, ports: nports, pwr_ms: pwr, ss, speed, lage, buf: 0 });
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

// ------------------------------------------------------------------ USB-Massenspeicher

/// Mass storage figures since the last line (commands, bytes, milliseconds, slowest command, failures):
/// a line every 10 s while the disk is used, so a slow stick shows where its time goes.
static MSC: Mutex<(u64, u64, u64, u64, u64, u64)> = Mutex::new((0, 0, 0, 0, 0, 0));

fn msc_stat(len: usize, ms: u64, failed: bool) {
    let mut m = MSC.lock();
    m.0 += 1;
    m.1 += len as u64;
    m.2 += ms;
    m.3 = m.3.max(ms);
    m.4 += failed as u64;
    let now = crate::arch::uptime_ms();
    if m.5 == 0 {
        m.5 = now;
    }
    if now - m.5 >= 10_000 {
        crate::kprintln!("[usb-disk] in {} ms: {} commands, {} KiB, {} ms in them, slowest {} ms, {} failed", now - m.5, m.0, m.1 >> 10, m.2, m.3, m.4);
        *m = (0, 0, 0, 0, 0, now);
    }
}

struct UsbDisk {
    /// Interface number of the mass storage interface (Bulk-Only Mass Storage Reset goes to it)
    iface: u16,
    name: String,
    hc: usize,
    slot: u32,
    din: u32,
    dout: u32,
    sectors: u64,
    bsize: usize,
    buf: u64,
    tag: u32,
    /// Read cache of whole 32-KiB windows (at most [`FENSTER_ZAHL`], most recent last). Without it the
    /// file systems read a stick in 4-KiB pieces, one SCSI command (~3.6 ms on G1) each: ~0.5 MB/s,
    /// the installer session from the stick took minutes to start (G1, 14.12.2026).
    fenster: Vec<(u64, Vec<u8>)>,
    /// Set when the device left its port ([`disk_left`]); its slot may belong to another device then.
    left: alloc::sync::Arc<core::sync::atomic::AtomicBool>,
    /// The device refused SYNCHRONIZE CACHE: it has no cache of its own, nothing to flush.
    no_flush: bool,
}

/// A command the device ended with status 1 (CSW), the transport in order.
const REFUSED: &str = "SCSI-Status 1";
/// SYNCHRONIZE CACHE (10).
const SYNC_CACHE: u8 = 0x35;

/// The attached USB disks: controller, slot, their `left`.
type Attached = (usize, u32, alloc::sync::Arc<core::sync::atomic::AtomicBool>);
static USB_DISKS: Mutex<Vec<Attached>> = Mutex::new(Vec::new());

/// The device in `slot` of controller `hc` left: its disk, if it was one, answers nothing any more.
fn disk_left(hc: usize, slot: u32) {
    USB_DISKS.lock().retain(|(h, s, left)| {
        let it = (*h, *s) == (hc, slot);
        if it {
            left.store(true, core::sync::atomic::Ordering::Release);
            crate::driver::LEFT.fetch_add(1, core::sync::atomic::Ordering::AcqRel);
        }
        !it
    });
}

/// Sectors of one read-ahead window (32 KiB, one Bulk-Only data phase as before).
const FENSTER: u64 = 64;
/// Windows kept (2 MiB).
const FENSTER_ZAHL: usize = 64;

impl UsbDisk {
    fn new(hc: &mut Hc, slot: u32, din: u32, dout: u32, iface: u16) -> core::result::Result<UsbDisk, String> {
        let buf = dma_alloc(hc.dma, 17).ok_or("kein Speicher")?;
        let n = BLOCK.lock().len();
        let mut d = UsbDisk { iface, name: format!("usb{n}"), hc: hc.index, slot, din, dout, sectors: 0, bsize: 512, buf, tag: 1, fenster: Vec::new(), left: Default::default(), no_flush: false };
        // Gerät bereit? (TEST UNIT READY, ggf. mehrfach)
        for _ in 0..10 {
            if d.scsi_once(hc, &[0u8; 6], 0, false).is_ok() {
                break;
            }
            crate::arch::sleep_us(100_000);
        }
        let mut cap = [0u8; 16];
        cap[0] = 0x25;
        d.scsi(hc, &cap[..10], 8, true).map_err(|e| format!("Kapazität: {e}"))?;
        // SAFETY: `d.buf` is the disk's 17-page DMA buffer; READ CAPACITY put its 8 bytes there and
        // completed; the slice is dropped before the next transfer.
        let b = unsafe { core::slice::from_raw_parts(d.buf as *const u8, 8) };
        let last = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64;
        d.bsize = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) as usize;
        d.sectors = last + 1;
        if d.bsize == 0 || d.bsize > 4096 {
            return Err(format!("Blockgröße {}", d.bsize));
        }
        Ok(d)
    }

    /// SCSI-Befehl über Bulk-Only, with the reset recovery of the Bulk-Only spec (5.3.4) and up to three
    /// attempts: a failed phase leaves the device waiting for a CBW it will never get, so it is reset
    /// (Bulk-Only Mass Storage Reset, both endpoints cleared) before the next try.
    fn scsi(&mut self, hc: &mut Hc, cb: &[u8], len: usize, input: bool) -> core::result::Result<usize, String> {
        let mut last = String::new();
        for _ in 0..3 {
            // a stick that was pulled out fails at once: each try cost its time-outs (10 s) under the
            // controller's lock, and the installer never got to say that its medium is gone
            if self.gone() || hc.gone(self.slot) {
                return Err("Geraet abgezogen".into());
            }
            let t0 = crate::arch::uptime_ms();
            let r = self.scsi_once(hc, cb, len, input);
            msc_stat(len, crate::arch::uptime_ms() - t0, r.is_err());
            match r {
                Ok(n) => return Ok(n),
                Err(e) => last = e,
            }
            // the command came to its end and the device refused it: the transport is in order, so no reset
            // (Bulk-Only 5.3.3), only the reason is fetched, which also ends the condition. SYNCHRONIZE CACHE is
            // not asked again: the stick of G1 has no such command and was reset three times per write (23.12.2026)
            if last == REFUSED {
                let sense = self.sense(hc);
                if cb[0] == SYNC_CACHE {
                    if !self.no_flush {
                        crate::kprintln!("[usb-disk] {}: no cache to flush (sense {:02x}/{:02x})", self.name, sense.0, sense.1);
                    }
                    self.no_flush = true;
                    return Err(last);
                }
                last = format!("{REFUSED}, sense {:02x}/{:02x}", sense.0, sense.1);
                continue;
            }
            if hc.gone(self.slot) {
                return Err("Geraet abgezogen".into());
            }
            let _ = hc.control(self.slot, 0x21, 0xFF, 0, self.iface, 0, 0);
            hc.recover(self.slot, self.din);
            hc.recover(self.slot, self.dout);
        }
        Err(last)
    }

    /// REQUEST SENSE: (sense key, additional sense code); (0xff, 0xff) when the device gives none. The data
    /// part of the buffer is as before afterwards: a refused write is tried again from it.
    fn sense(&mut self, hc: &mut Hc) -> (u8, u8) {
        let mut kept = [0u8; 18];
        // SAFETY: the first 18 bytes of the disk's own 68-KiB DMA buffer; no transfer is under way.
        unsafe { core::ptr::copy_nonoverlapping(self.buf as *const u8, kept.as_mut_ptr(), kept.len()) };
        let r = self.scsi_once(hc, &[3, 0, 0, 0, 18, 0], 18, true);
        let mut reply = [0u8; 18];
        // SAFETY: as above; the transfer has ended.
        unsafe {
            core::ptr::copy_nonoverlapping(self.buf as *const u8, reply.as_mut_ptr(), reply.len());
            core::ptr::copy_nonoverlapping(kept.as_ptr(), self.buf as *mut u8, kept.len());
        }
        if r.is_ok_and(|n| n >= 14) { (reply[2] & 15, reply[12]) } else { (0xff, 0xff) }
    }

    /// One SCSI command: CBW → Daten (im Puffer) → CSW
    fn scsi_once(&mut self, hc: &mut Hc, cb: &[u8], len: usize, input: bool) -> core::result::Result<usize, String> {
        let cbw = self.buf + 64 * 1024;
        // SAFETY: the CBW lies in page 17 of the disk's own DMA buffer (64 KiB + 64 < 68 KiB).
        unsafe { core::ptr::write_bytes(cbw as *mut u8, 0, 64) };
        self.tag = self.tag.wrapping_add(1);
        w32(cbw, 0x4342_5355);
        w32(cbw + 4, self.tag);
        w32(cbw + 8, len as u32);
        // SAFETY: bytes 12..15 + cb.len() (a CDB is at most 16 bytes) inside the 64-byte CBW above.
        unsafe {
            *((cbw + 12) as *mut u8) = if input { 0x80 } else { 0 };
            *((cbw + 14) as *mut u8) = cb.len() as u8;
            core::ptr::copy_nonoverlapping(cb.as_ptr(), (cbw + 15) as *mut u8, cb.len());
        }
        hc.transfer_msc(self.slot, self.dout, cbw, 31, 2000).ok_or("CBW")?;
        let mut got = 0;
        if len > 0 {
            got = hc.transfer_msc(self.slot, if input { self.din } else { self.dout }, self.buf, len, 5000).ok_or("Daten")?;
        }
        let csw = cbw + 512;
        hc.transfer_msc(self.slot, self.din, csw, 13, 2000).ok_or("CSW")?;
        if r32(csw) != 0x5342_5355 {
            return Err("CSW ungültig".into());
        }
        // SAFETY: the 13-byte CSW at `cbw + 512` (same DMA page) was received; byte 12 is bStatus.
        let status = unsafe { *((csw + 12) as *const u8) };
        match status {
            0 => Ok(got),
            1 => Err(REFUSED.into()),
            _ => Err(format!("CSW: phase error ({status})")),
        }
    }

    fn rw(&mut self, write: bool, lba: u64, n: usize) -> core::result::Result<(), String> {
        let mut cb = [0u8; 10];
        cb[0] = if write { 0x2A } else { 0x28 };
        cb[2..6].copy_from_slice(&(lba as u32).to_be_bytes());
        cb[7..9].copy_from_slice(&(n as u16).to_be_bytes());
        let mut g = HC.lock();
        let hc = g.iter_mut().find(|h| h.index == self.hc).ok_or("kein Controller")?;
        self.scsi(hc, &cb, n * self.bsize, !write).map(|_| ())
    }
}

impl UsbDisk {
    /// Reads through the window cache (512-byte sectors): every window is one 32-KiB READ(10), the
    /// last window of the device is shorter.
    fn read_fenster(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        let mut done = 0usize;
        while done < buf.len() {
            let s = lba + (done / 512) as u64;
            let base = s - s % FENSTER;
            let at = match self.fenster.iter().position(|(b, _)| *b == base) {
                Some(i) => {
                    let w = self.fenster.remove(i);
                    self.fenster.push(w);
                    self.fenster.len() - 1
                }
                None => {
                    let n = FENSTER.min(self.sectors.saturating_sub(base)) as usize;
                    if n == 0 {
                        return Err("Lesen hinter dem Ende".into());
                    }
                    self.rw(false, base, n)?;
                    let mut w = alloc::vec![0u8; n * 512];
                    // SAFETY: READ(10) of `n <= 64` sectors put `n * 512 <= 32 KiB` bytes into the
                    // 64-KiB data part of the disk's own DMA buffer.
                    unsafe { core::ptr::copy_nonoverlapping(self.buf as *const u8, w.as_mut_ptr(), w.len()) };
                    if self.fenster.len() >= FENSTER_ZAHL {
                        self.fenster.remove(0);
                    }
                    self.fenster.push((base, w));
                    self.fenster.len() - 1
                }
            };
            let w = &self.fenster[at].1;
            let off = ((s - base) * 512) as usize;
            if off >= w.len() {
                return Err("Lesen hinter dem Ende".into());
            }
            let n = (w.len() - off).min(buf.len() - done);
            buf[done..done + n].copy_from_slice(&w[off..off + n]);
            done += n;
        }
        Ok(())
    }
}

impl BlockDev for UsbDisk {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn sectors(&self) -> u64 {
        self.sectors * self.bsize as u64 / 512
    }
    fn sector_size(&self) -> usize {
        512
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        if self.bsize == 512 {
            return self.read_fenster(lba, buf);
        }
        // Kern rechnet in 512-Byte-Sektoren; Gerät evtl. größer
        let per = self.bsize / 512;
        for (i, chunk) in buf.chunks_mut(32 * 1024).enumerate() {
            let s = lba + (i * 64) as u64;
            let first = s / per as u64;
            let last = (s + (chunk.len() / 512) as u64).div_ceil(per as u64);
            self.rw(false, first, (last - first) as usize)?;
            let off = ((s % per as u64) * 512) as usize;
            // SAFETY: `off < bsize <= 4096` and the chunk is at most 32 KiB: inside the 64-KiB data part.
            unsafe { core::ptr::copy_nonoverlapping((self.buf + off as u64) as *const u8, chunk.as_mut_ptr(), chunk.len()) };
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<()> {
        if self.bsize != 512 {
            return Err("Schreiben nur bei 512-Byte-Sektoren".into());
        }
        for (i, chunk) in buf.chunks(32 * 1024).enumerate() {
            // SAFETY: at most 32 KiB into the 64-KiB data part of the disk's own DMA buffer.
            unsafe { core::ptr::copy_nonoverlapping(chunk.as_ptr(), self.buf as *mut u8, chunk.len()) };
            self.rw(true, lba + (i * 64) as u64, chunk.len() / 512)?;
        }
        // written windows are read again from the device
        let end = lba + (buf.len() / 512) as u64;
        self.fenster.retain(|(b, _)| *b + FENSTER <= lba || *b >= end);
        Ok(())
    }
    fn gone(&self) -> bool {
        self.left.load(core::sync::atomic::Ordering::Acquire)
    }
    /// SYNCHRONIZE CACHE (10): what the stick holds in its cache goes to its memory (a writable
    /// FAT/exFAT/ext4 of a removable drive, `fs_rw.rs`). A stick that refuses the command (SCSI
    /// status, no cache of its own) has nothing to flush; a failed transfer is an error.
    fn flush(&mut self) -> Result<()> {
        if self.no_flush {
            return Ok(());
        }
        let cb = [SYNC_CACHE, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut g = HC.lock();
        let hc = g.iter_mut().find(|h| h.index == self.hc).ok_or("kein Controller")?;
        match self.scsi(hc, &cb, 0, false) {
            Ok(_) => Ok(()),
            Err(e) if e == REFUSED => Ok(()),
            Err(e) => Err(e),
        }
    }
}

// ------------------------------------------------------------------ Controller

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
    fn probe(&self, d: &PciDev) -> Result<()> {
        let bar = d.bars[0].filter(|b| !b.io).ok_or("BAR0 fehlt")?;
        d.enable();
        let base = bar.addr;
        let caplen = (r32(base) & 0xff) as u64;
        let hcs1 = r32(base + 4);
        let hcs2 = r32(base + 8);
        let hcc1 = r32(base + 0x10);
        let op = base + caplen;
        let db = base + (r32(base + 0x14) & !3) as u64;
        let rt = base + (r32(base + 0x18) & !0x1f) as u64;
        let max_slots = (hcs1 & 0xff).min(32);
        let ports = hcs1 >> 24;
        let ctx = if hcc1 & 4 != 0 { 64 } else { 32 };
        // Übergabe vom BIOS (erweiterte Fähigkeit 1)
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
        // anhalten, zurücksetzen
        w32(op, r32(op) & !1);
        wait(|| r32(op + 4) & 1 != 0, 100);
        w32(op, 2);
        if !wait(|| r32(op) & 2 == 0 && r32(op + 4) & (1 << 11) == 0, 1000) {
            return Err("Rücksetzen hängt".into());
        }
        w32(op + 0x38, max_slots);
        let dma = DmaDev::of(d);
        let dcbaa = dma_alloc(dma, 1).ok_or("kein Speicher")?;
        let sp = ((hcs2 >> 27) & 0x1f) | (((hcs2 >> 21) & 0x1f) << 5);
        if sp > 0 {
            let arr = dma_alloc(dma, 1).ok_or("kein Speicher")?;
            for i in 0..sp.min(512) as u64 {
                w64(arr + i * 8, dma_alloc(dma, 1).ok_or("kein Speicher")?);
            }
            w64(dcbaa, arr);
        }
        w64(op + 0x30, dcbaa);
        let cmd = Ring::new(dma).ok_or("kein Speicher")?;
        w64(op + 0x18, cmd.base | 1);
        // Ereignisring mit einem Segment
        let ev = dma_alloc(dma, EV_RING * 16 / 4096).ok_or("kein Speicher")?;
        let erst = dma_alloc(dma, 1).ok_or("kein Speicher")?;
        w64(erst, ev);
        w32(erst + 8, EV_RING as u32);
        let ir = rt + 0x20;
        w32(ir + 8, 1);
        w64(ir + 0x18, ev);
        w64(ir + 0x10, erst);
        w32(ir, r32(ir) & !2); // keine Interrupts
        w32(op, 1); // starten
        if !wait(|| r32(op + 4) & 1 == 0, 1000) {
            return Err("startet nicht".into());
        }
        crate::kprintln!("[xhci] Controller {:04x}:{:04x}: {} Port(s), {} Slots, Kontext {} Byte", d.vendor, d.device, ports, max_slots, ctx);
        let index = NEXT_HC.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        let mut hc = Hc { index, dma, ports, op, rt, db, ctx, dcbaa, cmd, ev_base: ev, ev_idx: 0, ev_cycle: 1, max_slots, rings: Vec::new(), pending: VecDeque::new(), kbds: Vec::new(), hubs: Vec::new(), next_hub: 0, keys: VecDeque::new() };
        // Anschlüsse mit Strom versorgen (falls der Controller das verlangt, HCCPARAMS1.PPC)
        if hcc1 & 8 != 0 {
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
        // Events are polled (timer tick, `irq::timer_pump`), as before 03.12. With the controller's
        // interrupt the Beelink stood still: once while the ports were attached (interrupt on
        // before the controller was in `HC`), and - with that moved here - the whole system froze
        // seconds after the start, as soon as the pointer moved (04.12., three starts; with
        // `USE_INTERRUPT` off the same image runs). The handler took input reports in interrupt
        // context (`pump_input`); since 21.12.2026 it only acknowledges and wakes (`irq.rs`,
        // second design), but that is not run on the device yet: stays off until it is
        // (`docs/OFFEN-PLAN.md` 4.7b, line `xhci-irq` in `/proc/ultar/geraet`).
        if USE_INTERRUPT {
            match irq::setup(d, op, rt) {
                Ok(v) => crate::kprintln!("[xhci] controller {index}: interrupt vector {v:#x}"),
                Err(e) => crate::kprintln!("[xhci] controller {index}: no interrupt ({e}), events are polled"),
            }
        }
        Ok(())
    }
}
