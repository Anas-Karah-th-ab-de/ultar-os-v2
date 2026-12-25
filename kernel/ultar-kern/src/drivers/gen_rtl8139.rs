//! Ultar-Kern – Treiber „gen-rtl8139“ (Treiber-Werkstatt).
//! Gerät: Realtek RTL8139/8139C/8139D (10/100 Mbit/s, PCI) und Nachbauten (SMC 1211, D-Link DFE-538) ·
//! Norm: öffentliches Realtek-Datenblatt „RTL8139(A/B/C/D) Single-Chip Fast Ethernet Controller“ und
//! „RTL8139 Programming Guide“; Ablauf nach dem Redox-Treiber `rtl8139d` (MIT, Hinweis in
//! `drivers/kernel/THIRD-PARTY.md`), hier ohne Unterbrechungen (Abfragebetrieb wie `gen-intel-eth`).
//! Empfang: ein Ringpuffer (8 KiB + Überhang), jeder Kopf geprüft (`ultar_ringe::rtl8139`); Senden: die
//! vier festen Sendeplätze (TSD0–3/TSAD0–3). Das Gerät adressiert nur 32 Bit: liegen die Puffer darüber,
//! bindet der Treiber nicht.

use crate::driver::{Driver, NetDev, Result, NET};
use crate::iommu::{dma_alloc, DmaDev};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use ultar_ringe::rtl8139::{einordnen, Kopf};
use ultar_ringe::wache::{fertige, Wache, NETZ_MS};

pub struct Drv;
pub static DRV: Drv = Drv;

/// (Hersteller, Gerät): Realtek 8139/8138, SMC 1211TX, D-Link DFE-538TX/DFE-690TXD, Accton.
const IDS: &[(u16, u16)] = &[(0x10ec, 0x8139), (0x10ec, 0x8138), (0x1113, 0x1211), (0x1186, 0x1300), (0x1186, 0x1340), (0x1259, 0xa117)];

const IDR0: u64 = 0x00;
const MAR0: u64 = 0x08;
const TSD0: u64 = 0x10;
const TSAD0: u64 = 0x20;
const RBSTART: u64 = 0x30;
const CR: u64 = 0x37;
const CAPR: u64 = 0x38;
const IMR: u64 = 0x3c;
const ISR: u64 = 0x3e;
const TCR: u64 = 0x40;
const RCR: u64 = 0x44;
const MPC: u64 = 0x4c;
const CR9346: u64 = 0x50;
const CONFIG1: u64 = 0x52;
const MSR: u64 = 0x58;
const BMCR: u64 = 0x62;
/// MII-Status: Bit 2 Verbindung (MSR.LINKB gibt nicht jeder Nachbau richtig wieder, QEMU nie).
const BMSR: u64 = 0x64;

const CR_RST: u8 = 1 << 4;
const CR_RE: u8 = 1 << 3;
const CR_TE: u8 = 1 << 2;
const CR_BUFE: u8 = 1 << 0;
/// TSD: Daten aus dem Speicher geholt (OWN), gesendet (TOK), abgebrochen (TABT), Unterlauf (TUN).
const TSD_OWN: u32 = 1 << 13;
const TSD_TOK: u32 = 1 << 15;
const TSD_TABT: u32 = 1 << 30;
const TSD_TUN: u32 = 1 << 14;

/// Ringpuffer 8 KiB (RBLEN = 0); mit WRAP schreibt das Gerät einen Rahmen am Ende über den Ring
/// hinaus weiter – dafür der Überhang.
const RING: usize = 8192;
const RX_PAGES: usize = 3; // 8 KiB + 16 + 1536 passen in 12 KiB
const TX_SLOTS: usize = 4;
const TX_BUF: usize = 2048;
const MAX_TX: usize = 1518;

struct Nic {
    name: String,
    mmio: u64,
    mac: [u8; 6],
    rx: u64,
    tx: u64,
    /// Lesestelle im Ring (Kopf des nächsten Rahmens).
    cur: usize,
    tx_next: usize,
    /// Sendeplatz belegt, Gerät noch nicht fertig.
    tx_busy: [bool; TX_SLOTS],
    restarts: u64,
    /// Rahmen übergeben und fertig, und die Wache darüber ([`NetDev::stuck`]).
    sent: u64,
    done: u64,
    watch: Wache,
}

/// Register `o` des Geräts: `b` ist sein Speicher-BAR (vom PCI-Scan ungepuffert abgebildet, 256 Byte),
/// `o` eine der Konstanten oben, natürlich ausgerichtet und innerhalb des BARs.
fn r8(b: u64, o: u64) -> u8 {
    // SAFETY: see above.
    unsafe { core::ptr::read_volatile((b + o) as *const u8) }
}
fn r16(b: u64, o: u64) -> u16 {
    // SAFETY: as for `r8`.
    unsafe { core::ptr::read_volatile((b + o) as *const u16) }
}
fn r32(b: u64, o: u64) -> u32 {
    // SAFETY: as for `r8`.
    unsafe { core::ptr::read_volatile((b + o) as *const u32) }
}
fn w8(b: u64, o: u64, v: u8) {
    // SAFETY: as for `r8`.
    unsafe { core::ptr::write_volatile((b + o) as *mut u8, v) }
}
fn w16(b: u64, o: u64, v: u16) {
    // SAFETY: as for `r8`.
    unsafe { core::ptr::write_volatile((b + o) as *mut u16, v) }
}
fn w32(b: u64, o: u64, v: u32) {
    // SAFETY: as for `r8`.
    unsafe { core::ptr::write_volatile((b + o) as *mut u32, v) }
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

/// Empfang einschalten: Ringpuffer, Annahme (eigene Adresse, Rundsendung, Gruppen über MAR), WRAP,
/// unbegrenzter DMA-Burst, keine FIFO-Schwelle.
fn rx_on(m: u64, rx: u64) {
    w32(m, RBSTART, rx as u32);
    w32(m, RCR, (1 << 1) | (1 << 2) | (1 << 3) | (1 << 7) | (7 << 8) | (7 << 13));
    w16(m, CAPR, 0xfff0);
    w32(m, MPC, 0);
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-rtl8139"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.class == 0x02 && IDS.contains(&(d.vendor, d.device))
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let bar = d.bars.iter().flatten().find(|b| !b.io && b.size >= 0x100).ok_or("no memory BAR")?;
        d.enable();
        let m = bar.addr;
        w8(m, CONFIG1, 0); // aus dem Stromsparzustand (LWAKE/LWPTN aus)
        w8(m, CR, CR_RST);
        if !wait(|| r8(m, CR) & CR_RST == 0, 500) {
            return Err("reset did not finish".into());
        }
        let (lo, hi) = (r32(m, IDR0), r32(m, IDR0 + 4));
        let mac = [lo as u8, (lo >> 8) as u8, (lo >> 16) as u8, (lo >> 24) as u8, hi as u8, (hi >> 8) as u8];
        if mac[0] & 1 != 0 || mac == [0; 6] {
            return Err(format!("no usable MAC ({mac:02x?})"));
        }
        let rx = dma_alloc(DmaDev::of(d), RX_PAGES).ok_or("out of memory")?;
        let tx = match dma_alloc(DmaDev::of(d), TX_SLOTS * TX_BUF / 4096) {
            Some(t) => t,
            None => {
                crate::iommu::dma_free(rx, RX_PAGES);
                return Err("out of memory".into());
            }
        };
        if rx + (RX_PAGES * 4096) as u64 > 1 << 32 || tx + (TX_SLOTS * TX_BUF) as u64 > 1 << 32 {
            crate::iommu::dma_free(rx, RX_PAGES);
            crate::iommu::dma_free(tx, TX_SLOTS * TX_BUF / 4096);
            return Err("buffers above 4 GiB, the device addresses 32 bits only".into());
        }
        w8(m, CR9346, 0xc0);
        w16(m, IMR, 0);
        w16(m, ISR, 0xffff);
        w32(m, MAR0, u32::MAX);
        w32(m, MAR0 + 4, u32::MAX);
        for i in 0..TX_SLOTS as u64 {
            w32(m, TSAD0 + i * 4, (tx + i * TX_BUF as u64) as u32);
        }
        w8(m, CR, CR_RE | CR_TE);
        rx_on(m, rx);
        // Senden: Standardabstand (IFG 96 Bit), DMA-Burst 1024 Byte, CRC anhängen
        w32(m, TCR, (3 << 24) | (6 << 8));
        w8(m, CR9346, 0);
        // Autonegotiation (neu) starten
        w16(m, BMCR, (1 << 12) | (1 << 9));
        let link = wait(|| r16(m, BMSR) & (1 << 2) != 0, 1500);
        let mut nl = NET.lock();
        let name = crate::driver::net_name(&nl);
        crate::kprintln!(
            "[rtl8139] {name}: {:04x}:{:04x} MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x} Verbindung {}",
            d.vendor, d.device, mac[0], mac[1], mac[2], mac[3], mac[4], mac[5],
            if link { if r8(m, MSR) & (1 << 3) != 0 { "steht 10 Mbit/s" } else { "steht 100 Mbit/s" } } else { "fehlt" }
        );
        nl.push(Box::new(Nic { name, mmio: m, mac, rx, tx, cur: 0, tx_next: 0, tx_busy: [false; TX_SLOTS], restarts: 0, sent: 0, done: 0, watch: Wache::default() }));
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// Empfang und Senden aus, Unterbrechungen maskiert, Gerät zurückgesetzt (beendet jede DMA).
    fn remove(&self, d: &PciDev) -> Result<()> {
        let m = d.bars.iter().flatten().find(|b| !b.io && b.size >= 0x100).ok_or("no memory BAR")?.addr;
        w16(m, IMR, 0);
        w8(m, CR, 0);
        w8(m, CR, CR_RST);
        if !wait(|| r8(m, CR) & CR_RST == 0 || r8(m, CR) == u8::MAX, 500) {
            return Err(String::from("reset did not finish"));
        }
        Ok(())
    }
}

/// Puffer zurück über die IOMMU (erst nach `remove`, das die DMA beendet hat).
impl Drop for Nic {
    fn drop(&mut self) {
        crate::iommu::dma_free(self.rx, RX_PAGES);
        crate::iommu::dma_free(self.tx, TX_SLOTS * TX_BUF / 4096);
    }
}

impl Nic {
    /// Empfang neu beginnen: nach einem unbrauchbaren Kopf ist die Lage des nächsten Rahmens unbekannt.
    fn rx_restart(&mut self) {
        let m = self.mmio;
        w8(m, CR, CR_TE);
        w8(m, CR, CR_RE | CR_TE);
        rx_on(m, self.rx);
        self.cur = 0;
        self.restarts += 1;
        if self.restarts.is_power_of_two() {
            crate::kprintln!("[rtl8139] {}: Empfang neu gestartet ({}×, unbrauchbarer Kopf)", self.name, self.restarts);
        }
    }
}

impl NetDev for Nic {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn link(&self) -> Option<bool> {
        Some(r16(self.mmio, BMSR) & (1 << 2) != 0)
    }
    fn speed_mbit(&self) -> Option<u32> {
        let up = r16(self.mmio, BMSR) & (1 << 2) != 0;
        up.then_some(if r8(self.mmio, MSR) & (1 << 3) != 0 { 10 } else { 100 })
    }
    fn driver(&self) -> &'static str {
        "gen-rtl8139"
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn send(&mut self, frame: &[u8]) -> Result<()> {
        let n = frame.len().min(MAX_TX);
        let i = self.tx_next;
        let m = self.mmio;
        let tsd = TSD0 + i as u64 * 4;
        if self.tx_busy[i] && !wait(|| r32(m, tsd) & (TSD_OWN | TSD_TOK | TSD_TABT | TSD_TUN) != 0, 100) {
            return Err("send stalled".into());
        }
        let buf = self.tx + (i * TX_BUF) as u64;
        // SAFETY: `buf` is slot `i` (TX_BUF bytes) of this NIC's transmit pages (`probe`), the device is
        // done with it (checked above), `n <= MAX_TX < TX_BUF`; short frames are padded with zeros to 60.
        unsafe {
            core::ptr::copy_nonoverlapping(frame.as_ptr(), buf as *mut u8, n);
            if n < 60 {
                core::ptr::write_bytes((buf + n as u64) as *mut u8, 0, 60 - n);
            }
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        // Länge, Frühsendeschwelle 0 (ganzer Rahmen); das Schreiben löscht OWN und startet
        w32(m, tsd, n.max(60) as u32);
        self.tx_busy[i] = true;
        self.tx_next = (i + 1) % TX_SLOTS;
        self.sent += 1;
        Ok(())
    }
    fn stuck(&mut self, now: u64) -> bool {
        let m = self.mmio;
        let link = r16(m, BMSR);
        self.done = fertige(self.done, self.sent, TX_SLOTS, |i| r32(m, TSD0 + i as u64 * 4) & (TSD_OWN | TSD_TOK | TSD_TABT | TSD_TUN) != 0);
        link == u16::MAX || self.watch.blick(now, link & (1 << 2) != 0 && self.done < self.sent, self.done, NETZ_MS)
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        let m = self.mmio;
        if r8(m, CR) & CR_BUFE != 0 {
            return None;
        }
        let at = self.rx + self.cur as u64;
        // SAFETY: `cur < RING` (only ever set modulo RING), the 4-byte head lies inside the receive pages
        // (RING + 16 + 1536 bytes <= RX_PAGES * 4096); the device wrote it before clearing BUFE.
        let (status, len) = unsafe { (core::ptr::read_volatile(at as *const u16), core::ptr::read_volatile((at + 2) as *const u16)) };
        match einordnen(status, len) {
            Kopf::Warten => None,
            Kopf::Neustart => {
                self.rx_restart();
                Some(0)
            }
            Kopf::Rahmen { len, schritt } => {
                let n = len.min(buf.len());
                // SAFETY: the frame starts 4 bytes after the head; with WRAP it continues linearly past the
                // ring's end into the overhang: `cur + 4 + len <= RING + 4 + 1518 < RX_PAGES * 4096`.
                unsafe { core::ptr::copy_nonoverlapping((at + 4) as *const u8, buf.as_mut_ptr(), n) };
                self.cur = (self.cur + schritt) % RING;
                // CAPR liegt 16 Byte hinter der Lesestelle (Eigenheit des Chips)
                w16(m, CAPR, (self.cur as u16).wrapping_sub(16));
                Some(n)
            }
        }
    }
}
