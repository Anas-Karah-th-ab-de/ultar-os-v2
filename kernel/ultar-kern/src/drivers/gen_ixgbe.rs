//! Ultar-Kern – Treiber „gen-ixgbe“ (Treiber-Werkstatt).
//! Gerät: Intel 10-Gigabit-Ethernet 82599 / X540 / X550 / E610 · Norm: öffentliche Intel-Datenblätter
//! („82599 10 GbE Controller Datasheet“, „X550 Datasheet“, „E610 Datasheet“), Empfangs-/Sendering mit
//! Legacy-Deskriptoren, Abfragebetrieb.
//! E610: Verbindung und Status über das Admin Command Interface (ACI).
//! Zielgerät: Beelink GTi15 Ultra (server3) mit E610-XT2 (8086:57b0), 2 × 10GBASE-T.
//! Auftrag: werkstatt/auftraege/ixgbe.md · Status: ausgeschrieben, Prüfung am echten E610 über VFIO (siehe Auftrag).
//!
//! Was der Karte gesagt wird (Rücksetzen, Ringe, Stilllegen, ACI), steht als reine Folge in `ultar_ixgbe` und ist dort gegen
//! eine Karte aus Registern geprüft, auch gegen eine, die hängt oder mittendrin verschwindet; hier sind Speicher,
//! Unterbrechung und Netzschicht.
//!
//! Ohne Kabel prüft der Treiber beim Start Sende- und Empfangsweg über die interne MAC-Schleife (HLREG0.LPBK).

use crate::driver::{Driver, NetDev, Result, NET};
use crate::iommu::{dma_alloc, DmaDev};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use ultar_ixgbe::regs::{EICR, EIMS, FCTRL, FCTRL_ALL, HLREG0, HLREG0_LOOP, MACC, RDT, STATUS, TDH, TDT};
use ultar_ixgbe::{aci, halt, start, Card, Fault};
use ultar_ringe::wache::{fertige, Wache, NETZ_MS};

pub struct Drv;
pub static DRV: Drv = Drv;

/// E610 (ACI): Backplane, SFP, 10GBASE-T, 2,5G, SGMII
const E610: &[u16] = &[0x57ae, 0x57af, 0x57b0, 0x57b1, 0x57b2];
/// 82599, X540, X550/X550EM, X552, X553 (Verbindung über LINKS)
const ALT: &[u16] = &[
    0x10f7, 0x10f8, 0x10f9, 0x10fb, 0x10fc, 0x1507, 0x1514, 0x1517, 0x151c, 0x1528, 0x154a, 0x154d, 0x1557, 0x1558, 0x1560, 0x1563,
    0x15aa, 0x15ab, 0x15ac, 0x15ad, 0x15ae, 0x15c2, 0x15c3, 0x15c4, 0x15c6, 0x15c7, 0x15c8, 0x15ce, 0x15d1, 0x15e4, 0x15e5,
];

// Large descriptor rings absorb 10 Gb/s burst traffic instead of stalling
// the packet path behind a short software ring.
const N: usize = 256;
const BUF: usize = 2048;
/// Shortest frame on the wire without its CRC.
const SHORTEST: usize = 60;

/// BAR 0 of a port, mapped uncached by the PCI scan.
#[derive(Clone, Copy)]
struct Port(u64);

impl Card for Port {
    fn read(&mut self, reg: u32) -> u32 {
        // SAFETY: BAR 0 of the card is mapped for the whole time of the kernel, `reg` one of the datasheet's registers
        // (below 0x85040, 4-aligned; the BAR has at least 512 KiB).
        unsafe { core::ptr::read_volatile((self.0 + reg as u64) as *const u32) }
    }
    fn write(&mut self, reg: u32, v: u32) {
        // SAFETY: as for `read`.
        unsafe { core::ptr::write_volatile((self.0 + reg as u64) as *mut u32, v) }
    }
    fn wait_us(&mut self, us: u32) {
        crate::arch::sleep_us(us as u64);
    }
}

/// The four areas the card reaches.
struct Memory {
    rx_ring: u64,
    rx_bufs: u64,
    tx_ring: u64,
    tx_bufs: u64,
}

impl Memory {
    fn new(d: &PciDev) -> Option<Memory> {
        let dev = DmaDev::of(d);
        let mut m = Memory { rx_ring: 0, rx_bufs: 0, tx_ring: 0, tx_bufs: 0 };
        // (what was allocated before one fails goes back with `m`)
        m.rx_ring = dma_alloc(dev, 1)?;
        m.rx_bufs = dma_alloc(dev, N * BUF / 4096)?;
        m.tx_ring = dma_alloc(dev, 1)?;
        m.tx_bufs = dma_alloc(dev, N * BUF / 4096)?;
        for i in 0..N as u64 {
            dw(m.rx_ring + i * 16, m.rx_bufs + i * BUF as u64);
            dw::<u64>(m.rx_ring + i * 16 + 8, 0);
        }
        Some(m)
    }
}

/// Out of the card's domain first, then to the allocator (held when the IOMMU does not confirm it). Only dropped after
/// the card was reset (`remove`) or before it knew the memory.
impl Drop for Memory {
    fn drop(&mut self) {
        for (a, pages) in [(self.rx_ring, 1), (self.tx_ring, 1), (self.rx_bufs, N * BUF / 4096), (self.tx_bufs, N * BUF / 4096)] {
            if a != 0 {
                crate::iommu::dma_free(a, pages);
            }
        }
    }
}

struct Nic {
    name: String,
    port: Port,
    mac: [u8; 6],
    mem: Memory,
    rx_next: usize,
    rx_check: ultar_ringe::e1000::Rx, // device-written descriptors: whole frames (EOP), no errors, 1..=BUF
    tx_next: usize,
    e610: bool,
    /// E610: last link answer of the firmware (bit 31 up, low bits Mbit/s) and when it was asked
    link_cache: AtomicU32,
    link_asked: AtomicU64,
    /// Frames handed over and finished, and the watch over them ([`NetDev::stuck`]).
    sent: u64,
    done: u64,
    watch: Wache,
}

/// Angemeldete Unterbrechungsquellen (eine je 10G-Port mit MSI-X): Vektor, BAR0 des Ports, Zähler.
/// Der Handler bekommt nur seinen Vektor und findet hier den Port. Die Sperre wird – wie bei der
/// Grafik – auch im Interrupt kurz genommen (An- und Abmelden mit gesperrten Unterbrechungen).
struct Irq {
    vector: u8,
    port: Port,
    count: AtomicU64,
}
static IRQS: spin::Mutex<alloc::vec::Vec<Irq>> = spin::Mutex::new(alloc::vec::Vec::new());

/// Handler eines MSI-X-Vektors: die Ursache lesen (RxQ0), zählen, Weckruf, dann die Maske wieder
/// freigeben. Die Rate begrenzt der Throttle EITR, ein Sturm ist damit ausgeschlossen.
fn on_irq(vector: u8) {
    let g = IRQS.lock();
    if let Some(irq) = g.iter().find(|q| q.vector == vector) {
        let mut p = irq.port;
        let _ = p.read(EICR); // Ursache lesen/quittieren
        irq.count.fetch_add(1, Ordering::Relaxed);
        p.write(EIMS, 1); // Vektor 0 wieder scharf (Auto-Maske hatte ihn gesperrt)
        crate::apic::wake_waiters();
    }
}

/// Zähler aller 10G-Unterbrechungen (für Selbsttest/Protokoll).
pub fn irq_count() -> u64 {
    crate::apic::without_interrupts(|| IRQS.lock().iter().map(|q| q.count.load(Ordering::Relaxed)).sum())
}

/// A field of descriptor `i < N` in one of the rings (one DMA page each: `N * 16 <= 4096`).
fn dr<T: Copy>(a: u64) -> T {
    // SAFETY: see above – mapped DMA memory of this NIC, naturally aligned.
    unsafe { core::ptr::read_volatile(a as *const T) }
}
fn dw<T: Copy>(a: u64, v: T) {
    // SAFETY: as for `dr`.
    unsafe { core::ptr::write_volatile(a as *mut T, v) }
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

/// MSI-X für RxQ0 einrichten: einen Kern-Vektor holen, die Tabellenzeile 0 auf ihn zeigen lassen und die Karte
/// darauf einstellen (`ultar_ixgbe::start::interrupts`). Rückgabe: der Vektor, oder
/// `None`, wenn das Gerät kein MSI-X hat oder die Tabelle nicht programmiert werden konnte. Der
/// Datenpfad pollt weiter; die Unterbrechung beweist die Zustellung und weckt künftig wartende Leser.
fn setup_msix(d: &PciDev, mut port: Port) -> Option<u8> {
    if !crate::msi::has_msix(d) {
        return None;
    }
    let vector = crate::msi::alloc(on_irq)?;
    let apic = crate::apic::id();
    if crate::msi::program_msix(d, &[crate::msi::MsixEntry { index: 0, vector }], apic).is_err() {
        crate::msi::free(vector);
        return None;
    }
    crate::apic::without_interrupts(|| IRQS.lock().push(Irq { vector, port, count: AtomicU64::new(0) }));
    start::interrupts(&mut port);
    Some(vector)
}

/// Die Unterbrechung des Ports `m` geht zurück (die Karte meldet nichts mehr).
fn drop_msix(d: &PciDev, m: u64) {
    crate::msi::off(d);
    let vector = crate::apic::without_interrupts(|| {
        let mut l = IRQS.lock();
        let i = l.iter().position(|q| q.port.0 == m)?;
        Some(l.swap_remove(i).vector)
    });
    if let Some(v) = vector {
        crate::msi::free(v);
    }
}

/// E610: the link, set up again when the firmware has none yet; what to say about it.
fn e610_start(port: &mut Port, info: &mut String) -> (bool, u32) {
    match aci::command(port, aci::GET_VER, [0; 4], aci::Data::None) {
        Ok(a) => {
            let (fw, api) = (a[6].to_le_bytes(), a[7].to_le_bytes());
            *info += &format!(" · Firmware {}.{}.{} API {}.{}", fw[1], fw[2], fw[3], api[1], api[2]);
        }
        Err(e) => *info += &format!(" · {}", e.text()),
    }
    // steht die Verbindung schon (von der Firmware), nicht neu aushandeln: das trennt kurz, und der Switch
    // lässt danach einige Sekunden nichts durch (DHCP beim Start bliebe ohne Antwort)
    let now = |p: &mut Port| aci::ask_link(p).map(|b| aci::link(&b)).unwrap_or((false, 0));
    let mut st = now(port);
    if !st.0 {
        if let Err(e) = aci::restart_link(port) {
            *info += &format!(" · {}", e.text());
        }
        // nur kurz: 10GBASE-T braucht für die Aushandlung Sekunden, die der Start nicht warten soll;
        // kommt die Verbindung später, holt `dhcp::tick` die Adresse
        wait(
            || {
                st = now(port);
                st.0
            },
            300,
        );
    }
    if !st.0 {
        // Grund melden: Kabel/Gegenstelle (MEDIA_AVAILABLE, Byte 2 Bit 6) und größte Rahmenlänge als Lebenszeichen der Firmware
        *info += &match aci::ask_link(port) {
            Ok(b) => {
                let cable = if b[2] & (1 << 6) != 0 { "Kabel steckt" } else { "kein Kabel/keine Gegenstelle" };
                format!(" · {cable} (Rahmen bis {} Byte)", u16::from_le_bytes([b[6], b[7]]))
            }
            Err(e) => format!(" · {}", e.text()),
        };
    }
    st
}

/// BAR 0 of the card.
fn bar0(d: &PciDev) -> core::result::Result<u64, &'static str> {
    Ok(d.bars[0].filter(|b| !b.io && b.size >= 0x8_6000).ok_or("BAR0 fehlt")?.addr)
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-ixgbe"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.vendor == 0x8086 && d.class == 0x02 && (E610.contains(&d.device) || ALT.contains(&d.device))
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let mut port = Port(bar0(d)?);
        d.enable();
        let e610 = E610.contains(&d.device);
        let mac = start::prepare(&mut port).map_err(Fault::text)?;
        let mem = Memory::new(d).ok_or("kein Speicher")?;
        if let Err(f) = start::rings(&mut port, &start::Rings::at(mem.rx_ring, mem.tx_ring, N as u32, BUF as u32)) {
            if halt::stop(&mut port).is_err() {
                // not confirmed: the card may still know the memory, so nobody else gets it
                core::mem::forget(mem);
            }
            return Err(f.text().into());
        }
        // MSI-X für RxQ0 (Unterbrechung statt reinem Abfragen; Datenpfad pollt weiter)
        let msix = setup_msix(d, port);
        let mut info = match msix {
            Some(v) => format!(" · MSI-X Vektor {v:#x}"),
            None => String::from(" · ohne MSI-X (abfragend)"),
        };
        let (link, mbit) = if e610 {
            e610_start(&mut port, &mut info)
        } else {
            wait(|| start::link(&mut port).0, 3000);
            start::link(&mut port)
        };
        let mut nl = NET.lock();
        let name = crate::driver::net_name(&nl);
        let mut nic = Nic {
            name: name.clone(),
            port,
            mac,
            mem,
            rx_next: 0,
            rx_check: Default::default(),
            tx_next: 0,
            e610,
            link_cache: AtomicU32::new(0),
            link_asked: AtomicU64::new(0),
            sent: 0,
            done: 0,
            watch: Wache::default(),
        };
        let verb = if link { format!("steht ({mbit} Mbit/s)") } else { format!("fehlt – Schleifentest: {}", nic.schleifentest()) };
        // Bei MSI-X: hat die Schleife/der Verkehr Unterbrechungen ausgelöst? (Beleg der Zustellung)
        if msix.is_some() {
            info += &format!(" · {} MSI-X-Unterbrechungen", irq_count());
        }
        crate::kprintln!(
            "[ixgbe] {name}: {:04x} {} MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}{info} · Verbindung {verb}",
            d.device,
            if e610 { "E610" } else { "82599/X5xx" },
            mac[0],
            mac[1],
            mac[2],
            mac[3],
            mac[4],
            mac[5]
        );
        nl.push(Box::new(nic));
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// Teardown (`ultar_ixgbe::halt::stop`): rings off, the requests under way ended, reset, the card's firmware has it
    /// back; then its interrupt goes.
    fn remove(&self, d: &PciDev) -> Result<()> {
        let m = bar0(d)?;
        let r = halt::stop(&mut Port(m));
        drop_msix(d, m);
        r.map_err(|f| f.text().into())
    }
}

impl Nic {
    /// Sende-/Empfangsweg ohne Kabel prüfen: interne MAC-Schleife (HLREG0.LPBK, MACC.FLU), Rahmen an sich selbst
    fn schleifentest(&mut self) -> String {
        let mut p = self.port;
        let (h0, macc, fctrl) = (p.read(HLREG0), p.read(MACC), p.read(FCTRL));
        p.write(HLREG0, h0 | HLREG0_LOOP);
        p.write(MACC, macc | 1);
        p.write(FCTRL, fctrl | FCTRL_ALL);
        crate::arch::sleep_us(20_000);
        let mut f = [0u8; 128];
        f[0..6].copy_from_slice(&self.mac);
        f[6..12].copy_from_slice(&self.mac);
        f[12] = 0x88;
        f[13] = 0xb5; // lokaler Versuchs-Ethertyp
        for (i, b) in f[14..].iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(7) ^ 0x5a;
        }
        let mut ergebnis = String::from("kein Rahmen zurück");
        'v: for _ in 0..3 {
            if let Err(e) = self.send(&f) {
                ergebnis = e;
                break;
            }
            let end = crate::arch::uptime_ms() + 200;
            let mut buf = [0u8; 2048];
            while crate::arch::uptime_ms() < end {
                if let Some(n) = self.recv(&mut buf) {
                    if n >= f.len() && buf[..f.len()] == f[..] {
                        ergebnis = String::from("ok (Senden und Empfangen geprüft)");
                        break 'v;
                    }
                    ergebnis = format!("falscher Rahmen ({n} Byte)");
                }
                crate::arch::pause();
            }
        }
        p.write(HLREG0, h0);
        p.write(MACC, macc);
        p.write(FCTRL, fctrl);
        ergebnis
    }
}

impl Nic {
    /// Link and speed; the E610 firmware is asked at most every two seconds.
    fn link_state(&self) -> (bool, u32) {
        let mut p = self.port;
        if !self.e610 {
            return start::link(&mut p);
        }
        let now = crate::arch::uptime_ms();
        let asked = self.link_asked.load(Ordering::Relaxed);
        if asked == 0 || now.saturating_sub(asked) >= 2000 {
            // keine Antwort der Firmware (belegt, zu spät) ist kein gezogenes Kabel: die letzte bleibt (4.3m)
            if let Ok(b) = aci::ask_link(&mut p) {
                let (up, mbit) = aci::link(&b);
                self.link_cache.store(u32::from(up) << 31 | mbit, Ordering::Relaxed);
            }
            self.link_asked.store(now.max(1), Ordering::Relaxed);
        }
        let v = self.link_cache.load(Ordering::Relaxed);
        (v >> 31 != 0, v & 0x7fff_ffff)
    }
}

impl NetDev for Nic {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn link(&self) -> Option<bool> {
        Some(self.link_state().0)
    }
    fn speed_mbit(&self) -> Option<u32> {
        let (up, mbit) = self.link_state();
        (up && mbit > 0).then_some(mbit)
    }
    fn driver(&self) -> &'static str {
        "gen-ixgbe"
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn send(&mut self, frame: &[u8]) -> Result<()> {
        let n = frame.len().min(BUF);
        let i = self.tx_next;
        let d = self.mem.tx_ring + i as u64 * 16;
        let buf = self.mem.tx_bufs + (i * BUF) as u64;
        // vorheriger Auftrag in diesem Platz fertig? (Status DD in Byte 12)
        if dr::<u64>(d + 8) != 0 && dr::<u8>(d + 12) & 1 == 0 && !wait(|| dr::<u8>(d + 12) & 1 != 0, 100) {
            let _ = self.port.read(TDH);
            return Err("Senden hängt".into());
        }
        let whole = n.max(SHORTEST);
        // SAFETY: slot `i` (BUF bytes) of this NIC's transmit buffers, `n <= whole <= BUF`, DD checked above. A short frame
        // is filled up with zeros: what an earlier, longer one left in the slot must not go out behind it.
        unsafe {
            core::ptr::copy_nonoverlapping(frame.as_ptr(), buf as *mut u8, n);
            core::ptr::write_bytes((buf + n as u64) as *mut u8, 0, whole - n);
        }
        dw(d, buf);
        dw::<u8>(d + 12, 0);
        // Legacy: Länge, CMD = EOP | IFCS | RS (DEXT = 0), Status löschen
        dw(d + 8, whole as u64 | ((1u64 | 2 | 8) << 24));
        self.tx_next = (i + 1) % N;
        self.sent += 1;
        core::sync::atomic::fence(Ordering::SeqCst);
        self.port.write(TDT, self.tx_next as u32);
        Ok(())
    }
    fn stuck(&mut self, now: u64) -> bool {
        let gone = self.port.read(STATUS) == u32::MAX;
        self.done = fertige(self.done, self.sent, N, |i| dr::<u8>(self.mem.tx_ring + i as u64 * 16 + 12) & 1 != 0);
        let open = self.done < self.sent;
        gone || self.watch.blick(now, open && self.link_state().0, self.done, NETZ_MS)
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        let i = self.rx_next;
        let d = self.mem.rx_ring + i as u64 * 16;
        let status = dr::<u8>(d + 12);
        let n = match self.rx_check.einordnen(status, dr::<u8>(d + 13), dr::<u16>(d + 8), BUF) {
            ultar_ringe::e1000::Empfang::Leer => return None,
            ultar_ringe::e1000::Empfang::Rahmen(len) => len.min(buf.len()),
            ultar_ringe::e1000::Empfang::Verwerfen => 0,
        };
        // SAFETY: slot `i` (BUF bytes) of this NIC's receive buffers, handed back (DD), `n <= BUF`.
        unsafe { core::ptr::copy_nonoverlapping((self.mem.rx_bufs + (i * BUF) as u64) as *const u8, buf.as_mut_ptr(), n) };
        dw(d, self.mem.rx_bufs + (i * BUF) as u64);
        dw::<u64>(d + 8, 0);
        dw::<u8>(d + 12, 0);
        self.rx_next = (i + 1) % N;
        self.port.write(RDT, i as u32);
        Some(n)
    }
}
