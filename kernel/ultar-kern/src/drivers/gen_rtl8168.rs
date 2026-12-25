//! Ultar-Kern – Treiber „gen-rtl8168“ (Treiber-Werkstatt).
//! Gerät: Realtek Gigabit/Fast Ethernet der 8169-Familie – RTL8169 (PCI), RTL8168/8111 (PCIe, auf den
//! meisten Hauptplatinen und Mini-PCs), RTL8101/8102/8103/8105/8106 (PCIe, 10/100) und baugleiche
//! Karten (D-Link DGE-528T, Linksys EG1032, US Robotics 997902). Nicht: RTL8125/8126 (2,5/5 GbE, andere
//! Registerlage). Norm: öffentliches Realtek-Datenblatt „RTL8169S(L) / RTL8110S(L)“ (Register, Deskriptoren
//! „C+ mode“), IEEE 802.3 Klausel 22 (PHY über PHYAR); Ablauf nach dem Redox-Treiber `rtl8168d` (MIT,
//! Hinweis in `drivers/kernel/THIRD-PARTY.md`), hier im Abfragebetrieb wie `gen-intel-eth`.
//! Jeder Empfangsdeskriptor wird vor dem Lesen geprüft (`ultar_ringe::rtl8169`).
//! Belegstufe: gebaut; QEMU hat kein Modell der Karte, Gerät offen (`docs/archiv/TREIBER-STAND.md`).

use crate::driver::{Driver, NetDev, Result, NET};
use crate::iommu::{dma_alloc, DmaDev};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use ultar_ringe::e1000::Empfang;
use ultar_ringe::rtl8169::{einordnen, EOR, FS, LS, OWN};
use ultar_ringe::wache::{fertige, Wache, NETZ_MS};

pub struct Drv;
pub static DRV: Drv = Drv;

/// (Hersteller, Gerät). Realtek 8129-Familie ohne 8125/8126; Nachbauten mit 8169-Chip.
const IDS: &[(u16, u16)] = &[
    (0x10ec, 0x8136), // RTL8101E/8102E/8103E/8105E/8106E/8402 (PCIe, 10/100)
    (0x10ec, 0x8161), // RTL8168 (Variante)
    (0x10ec, 0x8167), // RTL8169SC/8110SC (PCI)
    (0x10ec, 0x8168), // RTL8168/8111 B–H, 8411 (PCIe)
    (0x10ec, 0x8169), // RTL8169/8110 (PCI)
    (0x1186, 0x4300), // D-Link DGE-528T
    (0x1186, 0x4302), // D-Link DGE-528T Rev. C
    (0x1259, 0xc107), // Allied Telesyn AT-2450
    (0x1737, 0x1032), // Linksys EG1032
    (0x16ec, 0x0116), // US Robotics 997902
];
/// PCI-Geräte (nicht PCIe): ohne DAC-Bit sehen sie nur 32-Bit-Adressen.
const PCI_ONLY: &[u16] = &[0x8167, 0x8169, 0x4300, 0x4302, 0xc107, 0x1032, 0x0116];

const IDR0: u64 = 0x00;
const MAR0: u64 = 0x08;
const TNPDS: u64 = 0x20;
const THPDS: u64 = 0x28;
const CHIPCMD: u64 = 0x37;
const TPPOLL: u64 = 0x38;
const IMR: u64 = 0x3c;
const ISR: u64 = 0x3e;
const TCR: u64 = 0x40;
const RCR: u64 = 0x44;
const CR9346: u64 = 0x50;
const PHYAR: u64 = 0x60;
const PHYSTATUS: u64 = 0x6c;
const RMS: u64 = 0xda;
const CPCR: u64 = 0xe0;
const RDSAR: u64 = 0xe4;
const MTPS: u64 = 0xec;

const CMD_RST: u8 = 1 << 4;
const CMD_RE: u8 = 1 << 3;
const CMD_TE: u8 = 1 << 2;
/// TPPoll: Sendering normaler Priorität abfragen.
const NPQ: u8 = 1 << 6;
/// C+ Command: Mehrfach-Lesen (PCI), 64-Bit-Adressen (PCI), Prüfsummen- und VLAN-Abnahme.
const CP_MULRW: u16 = 1 << 3;
const CP_DAC: u16 = 1 << 4;
const CP_RXCHK: u16 = 1 << 5;
const CP_RXVLAN: u16 = 1 << 6;
/// PHYstatus: Verbindung, 10/100/1000 Mbit/s.
const PS_LINK: u8 = 1 << 1;

/// Deskriptoren je Ring (16 Byte, ein Ring in einer DMA-Seite) und Bytes je Puffer.
const N: usize = 128;
const BUF: usize = 2048;
/// Lage des Sendering hoher Priorität in der Seite des Sendering (256 Byte ausgerichtet).
const HIGH: u64 = (N * 16) as u64;
const MAX_TX: usize = 1518;

struct Nic {
    name: String,
    mmio: u64,
    mac: [u8; 6],
    rx_ring: u64,
    rx_bufs: u64,
    tx_ring: u64,
    tx_bufs: u64,
    rx_next: usize,
    tx_next: usize,
    /// Rahmen übergeben und fertig, und die Wache darüber ([`NetDev::stuck`]).
    sent: u64,
    done: u64,
    watch: Wache,
}

/// Register `o`: `b` ist der Speicher-BAR (vom PCI-Scan ungepuffert abgebildet, ≥ 256 Byte), `o` eine
/// der Konstanten oben, natürlich ausgerichtet und innerhalb des BARs.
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
/// Ein 32-Bit-Wort eines Deskriptors: `a` ist `ring + i * 16 + feld` mit `i < N` (bzw. der eine
/// Deskriptor des Rings hoher Priorität) in einer DMA-Seite dieser Karte, 4 Byte ausgerichtet.
fn dr(a: u64) -> u32 {
    // SAFETY: see above.
    unsafe { core::ptr::read_volatile(a as *const u32) }
}
fn dw(a: u64, v: u32) {
    // SAFETY: as for `dr`.
    unsafe { core::ptr::write_volatile(a as *mut u32, v) }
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

/// Schreibt das PHY-Register `reg` über PHYAR (Bit 31: schreiben; fertig, wenn es wieder 0 ist).
fn phy_write(m: u64, reg: u32, v: u16) -> bool {
    w32(m, PHYAR, 0x8000_0000 | (reg & 0x1f) << 16 | v as u32);
    wait(|| r32(m, PHYAR) & 0x8000_0000 == 0, 20)
}

fn speed(ps: u8) -> u32 {
    if ps & (1 << 4) != 0 {
        1000
    } else if ps & (1 << 3) != 0 {
        100
    } else {
        10
    }
}

fn mem_bar(d: &PciDev) -> Option<u64> {
    d.bars.iter().flatten().find(|b| !b.io && b.size >= 0x100).map(|b| b.addr)
}

/// Erstes Wort eines Empfangsdeskriptors, das ihn dem Gerät gibt.
fn rx_opts(i: usize) -> u32 {
    OWN | if i == N - 1 { EOR } else { 0 } | BUF as u32
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-rtl8168"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.class == 0x02 && IDS.contains(&(d.vendor, d.device))
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let m = mem_bar(d).ok_or("no memory BAR")?;
        d.enable();
        w16(m, IMR, 0);
        w16(m, ISR, 0xffff);
        w8(m, CHIPCMD, CMD_RST);
        if !wait(|| r8(m, CHIPCMD) & CMD_RST == 0, 1000) {
            return Err("reset did not finish".into());
        }
        let (lo, hi) = (r32(m, IDR0), r32(m, IDR0 + 4));
        let mac = [lo as u8, (lo >> 8) as u8, (lo >> 16) as u8, (lo >> 24) as u8, hi as u8, (hi >> 8) as u8];
        if mac[0] & 1 != 0 || mac == [0; 6] {
            return Err(format!("no usable MAC ({mac:02x?})"));
        }
        let dev = DmaDev::of(d);
        let rx_ring = dma_alloc(dev, 1).ok_or("out of memory")?;
        let rx_bufs = dma_alloc(dev, N * BUF / 4096);
        let tx_ring = dma_alloc(dev, 1);
        let tx_bufs = dma_alloc(dev, N * BUF / 4096);
        let (Some(rx_bufs), Some(tx_ring), Some(tx_bufs)) = (rx_bufs, tx_ring, tx_bufs) else {
            for (a, n) in [(Some(rx_ring), 1), (rx_bufs, N * BUF / 4096), (tx_ring, 1), (tx_bufs, N * BUF / 4096)] {
                if let Some(a) = a {
                    crate::iommu::dma_free(a, n);
                }
            }
            return Err("out of memory".into());
        };
        let mut nic = Nic { name: String::new(), mmio: m, mac, rx_ring, rx_bufs, tx_ring, tx_bufs, rx_next: 0, tx_next: 0, sent: 0, done: 0, watch: Wache::default() };
        let hoch = [rx_ring, rx_bufs, tx_ring, tx_bufs].iter().any(|a| a + (N * BUF) as u64 > 1 << 32);
        if hoch && d.vendor == 0x10ec && d.device == 0x8136 {
            // die Fast-Ethernet-Chips der 8101-Reihe kennen nur 32-Bit-Adressen
            return Err("buffers above 4 GiB, the RTL8101 series addresses 32 bits only".into());
        }
        nic.rings();
        let tcr = nic.program(PCI_ONLY.contains(&d.device), hoch);
        let mut link = r8(m, PHYSTATUS) & PS_LINK != 0;
        if !link {
            // PHY einschalten und Autonegotiation neu starten (BMCR: AN an, neu starten)
            phy_write(m, 0, (1 << 12) | (1 << 9));
            link = wait(|| r8(m, PHYSTATUS) & PS_LINK != 0, 1500);
        }
        let ps = r8(m, PHYSTATUS);
        let mut nl = NET.lock();
        let name = crate::driver::net_name(&nl);
        crate::kprintln!(
            "[rtl8168] {name}: {:04x}:{:04x} Chip {:#010x} MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x} Verbindung {}",
            d.vendor, d.device, tcr & 0x7cf0_0000, mac[0], mac[1], mac[2], mac[3], mac[4], mac[5],
            if link { format!("steht {} Mbit/s", speed(ps)) } else { String::from("fehlt") }
        );
        nic.name = name;
        nl.push(Box::new(nic));
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// Empfang und Senden aus, Unterbrechungen maskiert, Gerät zurückgesetzt (beendet jede DMA).
    fn remove(&self, d: &PciDev) -> Result<()> {
        let m = mem_bar(d).ok_or("no memory BAR")?;
        w16(m, IMR, 0);
        w8(m, CHIPCMD, 0);
        w8(m, CHIPCMD, CMD_RST);
        if !wait(|| r8(m, CHIPCMD) & CMD_RST == 0 || r8(m, CHIPCMD) == u8::MAX, 1000) {
            return Err(String::from("reset did not finish"));
        }
        Ok(())
    }
}

impl Nic {
    /// Füllt beide Ringe: Empfang mit allen Puffern beim Gerät, Senden leer; der Ring hoher Priorität
    /// (ein leerer Deskriptor mit EOR) wird nie benutzt.
    fn rings(&self) {
        let (rx_ring, rx_bufs, tx_ring) = (self.rx_ring, self.rx_bufs, self.tx_ring);
        for i in 0..N {
            let a = rx_ring + i as u64 * 16;
            let buf = rx_bufs + (i * BUF) as u64;
            dw(a + 4, 0);
            dw(a + 8, buf as u32);
            dw(a + 12, (buf >> 32) as u32);
            dw(a, rx_opts(i));
            let t = tx_ring + i as u64 * 16;
            dw(t, if i == N - 1 { EOR } else { 0 });
            dw(t + 4, 0);
            dw(t + 8, 0);
            dw(t + 12, 0);
        }
        dw(tx_ring + HIGH, EOR);
    }

    /// Schreibt die Register (C+ Command, Ringe, Größen, Senden/Empfang); `pci`: PCI-Chip (Mehrfach-Lesen,
    /// DAC bei Puffern über 4 GiB). Gibt das alte TxConfig zurück (enthält die Kennung des Chips).
    fn program(&self, pci: bool, hoch: bool) -> u32 {
        let (m, rx_ring, tx_ring) = (self.mmio, self.rx_ring, self.tx_ring);
        w8(m, CR9346, 0xc0);
        let mut cp = r16(m, CPCR) & !(CP_RXCHK | CP_RXVLAN);
        if pci {
            cp |= CP_MULRW | if hoch { CP_DAC } else { 0 };
        }
        w16(m, CPCR, cp);
        let _ = r16(m, CPCR);
        w8(m, CHIPCMD, CMD_RE | CMD_TE);
        w16(m, RMS, BUF as u16);
        w8(m, MTPS, 0x3b);
        w32(m, TNPDS, tx_ring as u32);
        w32(m, TNPDS + 4, (tx_ring >> 32) as u32);
        w32(m, THPDS, (tx_ring + HIGH) as u32);
        w32(m, THPDS + 4, ((tx_ring + HIGH) >> 32) as u32);
        w32(m, RDSAR, rx_ring as u32);
        w32(m, RDSAR + 4, (rx_ring >> 32) as u32);
        // Senden: Standardabstand, unbegrenzter DMA-Burst; die Kennung des Chips steht im selben Register
        let tcr = r32(m, TCR);
        w32(m, TCR, (3 << 24) | (7 << 8));
        // Empfang: eigene Adresse, alle Gruppen (MAR: mDNS, IPv6-Nachbarsuche), Rundsendung; keine FIFO-Schwelle, DMA unbegrenzt
        w32(m, RCR, (1 << 1) | (1 << 2) | (1 << 3) | (7 << 8) | (7 << 13));
        w32(m, MAR0, u32::MAX);
        w32(m, MAR0 + 4, u32::MAX);
        w8(m, CR9346, 0);
        tcr
    }
}

/// Ringe und Puffer zurück über die IOMMU (erst nach `remove`, das die DMA beendet hat).
impl Drop for Nic {
    fn drop(&mut self) {
        crate::iommu::dma_free(self.rx_ring, 1);
        crate::iommu::dma_free(self.tx_ring, 1);
        crate::iommu::dma_free(self.rx_bufs, N * BUF / 4096);
        crate::iommu::dma_free(self.tx_bufs, N * BUF / 4096);
    }
}

impl NetDev for Nic {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn link(&self) -> Option<bool> {
        Some(r8(self.mmio, PHYSTATUS) & PS_LINK != 0)
    }
    fn speed_mbit(&self) -> Option<u32> {
        let ps = r8(self.mmio, PHYSTATUS);
        (ps & PS_LINK != 0).then(|| speed(ps))
    }
    fn driver(&self) -> &'static str {
        "gen-rtl8168"
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn send(&mut self, frame: &[u8]) -> Result<()> {
        let n = frame.len().min(MAX_TX);
        let i = self.tx_next;
        let d = self.tx_ring + i as u64 * 16;
        if dr(d) & OWN != 0 && !wait(|| dr(d) & OWN == 0, 100) {
            return Err("send stalled".into());
        }
        let buf = self.tx_bufs + (i * BUF) as u64;
        // SAFETY: `buf` is slot `i` (BUF bytes) of this NIC's transmit pages (`probe`), the device gave the
        // descriptor back (OWN clear, checked above), `n <= MAX_TX < BUF`; short frames padded to 60.
        unsafe {
            core::ptr::copy_nonoverlapping(frame.as_ptr(), buf as *mut u8, n);
            if n < 60 {
                core::ptr::write_bytes((buf + n as u64) as *mut u8, 0, 60 - n);
            }
        }
        dw(d + 4, 0);
        dw(d + 8, buf as u32);
        dw(d + 12, (buf >> 32) as u32);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        dw(d, OWN | if i == N - 1 { EOR } else { 0 } | FS | LS | n.max(60) as u32);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        w8(self.mmio, TPPOLL, NPQ);
        self.tx_next = (i + 1) % N;
        self.sent += 1;
        Ok(())
    }
    fn stuck(&mut self, now: u64) -> bool {
        let ps = r8(self.mmio, PHYSTATUS);
        self.done = fertige(self.done, self.sent, N, |i| dr(self.tx_ring + i as u64 * 16) & OWN == 0);
        ps == u8::MAX || self.watch.blick(now, ps & PS_LINK != 0 && self.done < self.sent, self.done, NETZ_MS)
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        let i = self.rx_next;
        let d = self.rx_ring + i as u64 * 16;
        let n = match einordnen(dr(d), BUF) {
            Empfang::Leer => {
                // ein voller Ring oder FIFO-Überlauf hält manche Chips an, bis die Meldung quittiert ist
                let isr = r16(self.mmio, ISR);
                if isr != 0 {
                    w16(self.mmio, ISR, isr);
                }
                return None;
            }
            Empfang::Rahmen(len) => len.min(buf.len()),
            Empfang::Verwerfen => 0,
        };
        // SAFETY: slot `i` of the receive buffers (BUF bytes, DMA pages of this NIC), given back by the
        // device (OWN clear); `n <= BUF - CRC` (`ultar_ringe::rtl8169`).
        unsafe { core::ptr::copy_nonoverlapping((self.rx_bufs + (i * BUF) as u64) as *const u8, buf.as_mut_ptr(), n) };
        dw(d + 4, 0);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        dw(d, rx_opts(i));
        self.rx_next = (i + 1) % N;
        // ein verworfener Deskriptor gibt einen leeren Rahmen (0 Byte), den der Netzstapel übergeht
        Some(n)
    }
}
