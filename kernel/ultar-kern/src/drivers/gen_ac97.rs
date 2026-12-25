//! Ultar-Kern – Treiber „gen-ac97“ (Treiber-Werkstatt).
//! Gerät: AC'97-Tonausgabe am Intel-ICH-Busmaster (Klasse 04.01) und baugleichen Controllern – Intel
//! ICH–ICH7 und 440MX, SiS 7012, nVidia nForce, AMD 8111; QEMU `AC97`, VirtualBox „ICH AC97“ ·
//! Norm: Intel „AC '97 Component Specification“ 2.3 (Codec-Register) und „I/O Controller Hub AC '97
//! Programmer's Reference Manual“ (NAMBAR/NABMBAR, Pufferliste); Ablauf wie der Redox-Treiber `ac97d`
//! (MIT, Hinweis in `drivers/kernel/THIRD-PARTY.md`).
//! Umfang: Ausgabe 48 kHz / 16 Bit / Stereo (die feste Rate jedes AC'97-Codecs) als Ring für
//! `/dev/ultar/pcm` – dieselbe Schnittstelle wie `gen-hda`, das zuerst gefragt wird. Keine Aufnahme.
//! Abfragebetrieb: die Lage im Ring kommt aus CIV/PICB, das Ende der Pufferliste (LVI) läuft immer
//! einen Eintrag hinter dem Controller her, damit er nie anhält.

use super::gen_hda::{PcmError, Position};
use crate::arch::{inb, inl, inw, outb, outl, outw};
use crate::driver::{Driver, Result};
use crate::iommu::{dma_alloc, DmaDev};
use crate::pci::PciDev;
use alloc::format;
use ultar_ringe::richtung::Dirs;
use alloc::string::String;
use spin::Mutex;

pub struct Drv;
pub static DRV: Drv = Drv;

/// (Hersteller, Gerät) mit ICH-kompatiblem Busmaster.
const IDS: &[(u16, u16)] = &[
    (0x8086, 0x2415), (0x8086, 0x2425), (0x8086, 0x2445), (0x8086, 0x2485), (0x8086, 0x24c5), (0x8086, 0x24d5),
    (0x8086, 0x25a6), (0x8086, 0x266e), (0x8086, 0x27de), (0x8086, 0x7195), (0x1039, 0x7012), (0x10de, 0x01b1),
    (0x10de, 0x003a), (0x10de, 0x006a), (0x10de, 0x008a), (0x10de, 0x00da), (0x10de, 0x00ea), (0x10de, 0x0059),
    (0x1022, 0x746d), (0x1022, 0x7445),
];

// Codec-Register (NAMBAR)
const NAM_RESET: u16 = 0x00;
const NAM_MASTER: u16 = 0x02;
const NAM_HEADPHONE: u16 = 0x04;
const NAM_PCM_OUT: u16 = 0x18;
const NAM_VENDOR1: u16 = 0x7c;
const NAM_VENDOR2: u16 = 0x7e;
// Busmaster (NABMBAR): PCM-Ausgabe ab 0x10, globale Register
const PO_BDBAR: u16 = 0x10;
const PO_CIV: u16 = 0x14;
const PO_LVI: u16 = 0x15;
const PO_SR: u16 = 0x16;
const PO_PICB: u16 = 0x18;
const PO_CR: u16 = 0x1b;
const GLOB_CNT: u16 = 0x2c;
const GLOB_STA: u16 = 0x30;

const CR_RUN: u8 = 1 << 0;
const CR_RESET: u8 = 1 << 1;
const SR_DCH: u16 = 1 << 0;
/// Statusbits, die durch Schreiben einer 1 gelöscht werden (LVBCI, BCIS, FIFOE).
const SR_CLEAR: u16 = 0x1c;

/// Einträge der Pufferliste (fest 32) und Bytes je Eintrag: Ring 64 KiB ≈ 341 ms.
const ENTRIES: usize = 32;
const PART: usize = 2048;
const RING: usize = ENTRIES * PART;
const RING_PAGES: usize = RING / 4096;
/// Stille vor dem Ton eines Schreibers, der zurückgefallen ist (50 ms), und wie weit er vorauslaufen darf (200 ms).
const LEAD: u64 = 9600;
const AHEAD: u64 = 38_400;

struct Ac97 {
    nabm: u16,
    bdl: u64,
    buf: u64,
    name: String,
    offen: Dirs,
    last: usize,
    hw: u64,
    sw: u64,
}

static AC97: Mutex<Option<Ac97>> = Mutex::new(None);

// Ports der beiden I/O-BARs, die `probe` diesem Controller zugeordnet hat: sie gehören diesem Treiber.
fn nam_w(b: u16, r: u16, v: u16) {
    // SAFETY: see above.
    unsafe { outw(b + r, v) }
}
fn nam_r(b: u16, r: u16) -> u16 {
    // SAFETY: as for `nam_w`.
    unsafe { inw(b + r) }
}
fn r8(b: u16, r: u16) -> u8 {
    // SAFETY: as for `nam_w`.
    unsafe { inb(b + r) }
}
fn w8(b: u16, r: u16, v: u8) {
    // SAFETY: as for `nam_w`.
    unsafe { outb(b + r, v) }
}
fn r16(b: u16, r: u16) -> u16 {
    // SAFETY: as for `nam_w`.
    unsafe { inw(b + r) }
}
fn w16(b: u16, r: u16, v: u16) {
    // SAFETY: as for `nam_w`.
    unsafe { outw(b + r, v) }
}
fn r32(b: u16, r: u16) -> u32 {
    // SAFETY: as for `nam_w`.
    unsafe { inl(b + r) }
}
fn w32(b: u16, r: u16, v: u32) {
    // SAFETY: as for `nam_w`.
    unsafe { outl(b + r, v) }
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

fn io_bar(d: &PciDev, i: usize) -> Option<u16> {
    d.bars[i].filter(|b| b.io && b.addr != 0 && b.addr < 0x10000).map(|b| b.addr as u16)
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-ac97"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.class == 0x04 && d.subclass == 0x01 && IDS.contains(&(d.vendor, d.device))
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let nam = io_bar(d, 0).ok_or("NAMBAR missing")?;
        let nabm = io_bar(d, 1).ok_or("NABMBAR missing")?;
        d.enable_io();
        // Kaltstart des AC-Links aufheben (Bit 1 = 1), Unterbrechungen aus; dann auf den Codec warten
        let g = r32(nabm, GLOB_CNT);
        if g & 2 == 0 {
            w32(nabm, GLOB_CNT, 2);
        } else {
            w32(nabm, GLOB_CNT, g & !1);
        }
        if !wait(|| r32(nabm, GLOB_STA) & (1 << 8) != 0, 1000) {
            return Err("no codec ready (GLOB_STA)".into());
        }
        nam_w(nam, NAM_RESET, 0);
        crate::arch::sleep_us(10_000);
        // Lautstärken auf 0 dB, nicht stumm
        nam_w(nam, NAM_MASTER, 0x0000);
        nam_w(nam, NAM_HEADPHONE, 0x0000);
        nam_w(nam, NAM_PCM_OUT, 0x0808);
        let kennung = (nam_r(nam, NAM_VENDOR1) as u32) << 16 | nam_r(nam, NAM_VENDOR2) as u32;
        let bdl = dma_alloc(DmaDev::of(d), 1).ok_or("out of memory")?;
        let Some(buf) = dma_alloc(DmaDev::of(d), RING_PAGES) else {
            crate::iommu::dma_free(bdl, 1);
            return Err("out of memory".into());
        };
        if (bdl | (buf + RING as u64)) >> 32 != 0 {
            crate::iommu::dma_free(bdl, 1);
            crate::iommu::dma_free(buf, RING_PAGES);
            return Err("buffers above 4 GiB, the bus master addresses 32 bits only".into());
        }
        for i in 0..ENTRIES {
            // Eintrag: Adresse (32 Bit), Zahl der 16-Bit-Werte, keine Meldung
            let e = bdl + (i * 8) as u64;
            // SAFETY: the buffer list is one DMA page of this driver; ENTRIES · 8 bytes fit in it.
            unsafe {
                core::ptr::write_volatile(e as *mut u32, (buf + (i * PART) as u64) as u32);
                core::ptr::write_volatile((e + 4) as *mut u32, (PART / 2) as u32);
            }
        }
        w8(nabm, PO_CR, 0);
        let name = format!("AC'97 {:04x}:{:04x} Codec {:#010x}", d.vendor, d.device, kennung);
        crate::kprintln!("[ac97] {name}: Ausgabe 48 kHz 16 Bit Stereo (Ring {} ms)", RING as u64 * 1000 / 192_000);
        let mut g = AC97.lock();
        if g.is_some() {
            crate::iommu::dma_free(bdl, 1);
            crate::iommu::dma_free(buf, RING_PAGES);
            return Err("an AC'97 output is already set up".into());
        }
        *g = Some(Ac97 { nabm, bdl, buf, name, offen: Dirs::NONE, last: 0, hw: 0, sw: 0 });
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    fn in_use(&self, d: &PciDev) -> bool {
        let nabm = io_bar(d, 1);
        AC97.lock().as_ref().is_some_and(|a| Some(a.nabm) == nabm && a.offen.any())
    }
    /// Teardown: the card leaves the sound output, its bus master stops and is reset (confirmed), its ring goes back.
    fn remove(&self, d: &PciDev) -> Result<()> {
        let nabm = io_bar(d, 1).ok_or("NABMBAR missing")?;
        let card = {
            let mut g = AC97.lock();
            if g.as_ref().is_some_and(|a| a.nabm == nabm) { g.take() } else { None }
        };
        w8(nabm, PO_CR, 0);
        w8(nabm, PO_CR, CR_RESET);
        if !wait(|| r8(nabm, PO_CR) & CR_RESET == 0 || r8(nabm, PO_CR) == u8::MAX, 100) {
            return Err("bus master does not stop".into());
        }
        if let Some(a) = card {
            crate::iommu::dma_free(a.bdl, 1);
            crate::iommu::dma_free(a.buf, RING_PAGES);
        }
        Ok(())
    }
}

impl Ac97 {
    fn start(&mut self) {
        let b = self.nabm;
        w8(b, PO_CR, 0);
        w8(b, PO_CR, CR_RESET);
        wait(|| r8(b, PO_CR) & CR_RESET == 0, 20);
        // SAFETY: the ring is RING bytes of this driver's own DMA pages.
        unsafe { core::ptr::write_bytes(self.buf as *mut u8, 0, RING) };
        w32(b, PO_BDBAR, self.bdl as u32);
        w8(b, PO_LVI, (ENTRIES - 1) as u8);
        w16(b, PO_SR, SR_CLEAR);
        w8(b, PO_CR, CR_RUN);
        self.last = 0;
    }

    fn stop(&self) {
        w8(self.nabm, PO_CR, 0);
    }

    /// Lage des Controllers im Ring: Eintrag CIV, darin die schon gespielten Bytes (PICB = Rest in Werten).
    /// Beide Register gehören nur zusammen, wenn CIV davor und danach gleich ist: wechselt der Controller dazwischen
    /// den Eintrag, läge die Lage einen Eintrag zurück und `advance` zählte fast einen ganzen Ring als gespielt
    /// (150 ms Ton zu viel angenommen, CI 23.12.2026).
    fn pos(&self) -> usize {
        let mut civ = r8(self.nabm, PO_CIV) as usize % ENTRIES;
        for _ in 0..8 {
            let rest = (r16(self.nabm, PO_PICB) as usize * 2).min(PART);
            let again = r8(self.nabm, PO_CIV) as usize % ENTRIES;
            if again == civ {
                return (civ * PART + PART - rest) % RING;
            }
            civ = again;
        }
        civ * PART
    }

    /// Folgt dem Controller; gibt den seit dem letzten Blick gespielten Bereich zurück und schiebt das
    /// Listenende nach (ein angehaltener Controller – länger als ein Ring niemand gefragt – läuft neu an).
    fn advance(&mut self) -> (usize, usize) {
        let b = self.nabm;
        if r16(b, PO_SR) & SR_DCH != 0 {
            let (from, played) = (self.last, (RING + self.pos() - self.last) % RING);
            self.hw += played as u64;
            self.start();
            return (from, played);
        }
        let now = self.pos();
        let passed = (now + RING - self.last) % RING;
        let from = self.last;
        self.last = now;
        self.hw += passed as u64;
        let civ = r8(b, PO_CIV) as usize % ENTRIES;
        w8(b, PO_LVI, ((civ + ENTRIES - 1) % ENTRIES) as u8);
        w16(b, PO_SR, SR_CLEAR);
        (from, passed)
    }

    fn zero(&self, at: usize, n: usize) {
        let first = n.min(RING - at);
        // SAFETY: both ranges lie inside the ring (`at < RING`, `n <= RING`).
        unsafe {
            core::ptr::write_bytes((self.buf + at as u64) as *mut u8, 0, first);
            core::ptr::write_bytes(self.buf as *mut u8, 0, n - first);
        }
    }

    fn write(&mut self, data: &[u8]) -> usize {
        let (from, passed) = self.advance();
        self.zero(from, passed);
        if self.sw < self.hw {
            self.sw = self.hw + LEAD;
            self.zero((self.hw % RING as u64) as usize, LEAD as usize);
        }
        let queued = self.sw - self.hw;
        let n = (data.len() as u64).min(AHEAD.saturating_sub(queued)) as usize & !3;
        let at = (self.sw % RING as u64) as usize;
        let first = n.min(RING - at);
        // SAFETY: both ranges lie inside the ring; `data` is a separate buffer of at least `n` bytes.
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), (self.buf + at as u64) as *mut u8, first);
            core::ptr::copy_nonoverlapping(data.as_ptr().add(first), self.buf as *mut u8, n - first);
        }
        self.sw += n as u64;
        n
    }

    fn writable(&mut self) -> bool {
        let (from, passed) = self.advance();
        self.zero(from, passed);
        self.sw < self.hw + AHEAD
    }
}

/// Whether an AC'97 output is there.
pub fn pcm_present() -> bool {
    AC97.lock().is_some()
}

/// Opens the output for one program.
pub fn pcm_open(dirs: Dirs) -> core::result::Result<(), PcmError> {
    let mut g = AC97.lock();
    let a = g.as_mut().ok_or(PcmError::Gone)?;
    if !a.offen.take(dirs) {
        return Err(PcmError::Busy);
    }
    // (this driver has no way in: whoever opens it to record hears nothing)
    if dirs.plays() {
        a.hw = 0;
        a.sw = 0;
        a.start();
    }
    Ok(())
}

/// The program let go: the output stops.
pub fn pcm_close(dirs: Dirs) {
    if let Some(a) = AC97.lock().as_mut() {
        if dirs.plays() {
            a.stop();
        }
        a.offen.give(dirs);
    }
}

/// Queues sound (48 kHz, 16 bit, stereo interleaved, little endian); returns the bytes taken.
pub fn pcm_write(data: &[u8]) -> usize {
    AC97.lock().as_mut().filter(|a| a.offen.plays()).map_or(0, |a| a.write(data))
}

/// Whether the output has room.
pub fn pcm_writable() -> bool {
    AC97.lock().as_mut().filter(|a| a.offen.plays()).is_some_and(|a| a.writable())
}

/// Where the output is (`None`: no card, or nobody has it open).
pub fn pcm_position() -> Option<Position> {
    let mut g = AC97.lock();
    let a = g.as_mut().filter(|a| a.offen.plays())?;
    a.writable(); // follows the controller and clears what was played
    Some(Position::of_rings((a.hw, a.sw), (0, 0)))
}

/// Description of the output (device list, `ton`).
pub fn info() -> Option<String> {
    AC97.lock().as_ref().map(|a| format!("{} · 48 kHz 16 Bit Stereo", a.name))
}
