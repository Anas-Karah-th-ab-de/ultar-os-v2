//! Ultar-Kern – Treiber „gen-ahci“ (Treiber-Werkstatt).
//! Gerät: SATA (AHCI) 8086:2922 (Klasse 010601) · Norm: Serial ATA AHCI 1.3.1 (Intel)
//! Auftrag: werkstatt/auftraege/ahci.md · Status: ausgeschrieben aus der Norm (Abschnitte 3, 4, 5, 10.1),
//! ohne Linux-Code. SATA-Festplatten/SSDs an jedem AHCI-Controller (PCs, Laptops, Server).

use crate::driver::{BlockDev, Driver, Result, BLOCK};
use crate::iommu::{dma_alloc, dma_free, DmaDev};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::ptr::{read_volatile, write_volatile};

mod pflege;

pub struct Drv;
pub static DRV: Drv = Drv;

// Register des Controllers (HBA) und je Port (Norm Abschnitt 3.1 / 3.3)
const CAP: u64 = 0x00;
const GHC: u64 = 0x04;
const PI: u64 = 0x0c;
const P_CLB: u64 = 0x00;
const P_FB: u64 = 0x08;
const P_IS: u64 = 0x10;
const P_IE: u64 = 0x14;
const P_CMD: u64 = 0x18;
const P_TFD: u64 = 0x20;
const P_SIG: u64 = 0x24;
const P_SSTS: u64 = 0x28;
const P_SCTL: u64 = 0x2c;
const P_SERR: u64 = 0x30;
const P_CI: u64 = 0x38;

const CMD_ST: u32 = 1 << 0;
const CMD_FRE: u32 = 1 << 4;
const CMD_FR: u32 = 1 << 14;
const CMD_CR: u32 = 1 << 15;
const IS_TFES: u32 = 1 << 30;
/// Task file: busy or data requested.
const TFD_BUSY: u32 = 0x88;

/// Longest wait for one command: a disk that spins up again or rereads a weak sector takes seconds.
const BEFEHL_MS: u64 = 10_000;

/// Befehle: der Befehl im niederen, das Merkmal (Features) im höheren Byte.
const ATA_IDENTIFY: u16 = 0xec;
const ATA_READ_DMA_EXT: u16 = 0x25;
const ATA_WRITE_DMA_EXT: u16 = 0x35;
/// FLUSH CACHE EXT (ACS-4 §7.11), no data
const ATA_FLUSH_CACHE_EXT: u16 = 0xea;
/// pro Befehl höchstens 64 KB (eine PRD-Zeile je 4-KB-Seite, 16 Zeilen)
const MAXB: usize = 64 * 1024;

/// Volatile register access: in this file `a` is always ABAR (BAR5, mapped uncached by the PCI
/// scan) plus a register offset of the HBA or of one port's block, or a word of the port's own
/// DMA pages (command list, command table) – mapped, 4-aligned.
fn r(a: u64) -> u32 {
    // SAFETY: see above.
    unsafe { read_volatile(a as *const u32) }
}
fn w(a: u64, v: u32) {
    // SAFETY: as for `r`.
    unsafe { write_volatile(a as *mut u32, v) }
}

/// Text aus IDENTIFY-Wörtern (Modell: 27–46, Seriennummer: 10–19): je Wort das höhere Byte zuerst
fn ata_text(words: &[u16]) -> String {
    words.iter().flat_map(|wd| [(wd >> 8) as u8 as char, *wd as u8 as char]).collect()
}

fn wait(cond: impl Fn() -> bool, ms: u64) -> bool {
    let end = crate::arch::uptime_ms() + ms;
    while !cond() {
        if crate::arch::uptime_ms() > end {
            return false;
        }
        crate::arch::pause();
    }
    true
}

/// The controllers' interrupt (a command's completion; all AHCI controllers share the counters).
static LINE: crate::irqwait::Line = crate::irqwait::Line::new();

fn on_interrupt(_vector: u8) {
    LINE.fired();
}

/// The interrupt's numbers (for reports).
pub fn irq_stats() -> crate::irqwait::Stats {
    LINE.stats()
}

/// Port interrupts used: a FIS from the device arrived (register, PIO setup, DMA setup, set
/// device bits) or the task file reports an error.
const PORT_IE: u32 = 0b1111 | IS_TFES;
/// Controller register: interrupt status, one bit per port (write 1 to clear).
const HBA_IS: u64 = 0x08;

/// Gives the controller at `abar` its interrupt (MSI-X, else MSI) unless the switch
/// (`disk_irq`) says no; `false`: completions are polled.
fn bind_irq(d: &PciDev, abar: u64) -> bool {
    if let Err(why) = super::disk_irq::allowed(super::disk_irq::Disk::Ahci) {
        crate::kprintln!("[ahci] interrupt not used ({why}), completions are polled");
        return false;
    }
    match LINE.bind(d, on_interrupt) {
        Ok((v, kind)) => {
            // GHC.IE on
            w(abar + GHC, r(abar + GHC) | (1 << 1));
            crate::kprintln!("[ahci] {} vector {v:#x} for command completions", kind.name());
            true
        }
        Err(e) => {
            crate::kprintln!("[ahci] no interrupt ({e}), completions are polled");
            false
        }
    }
}

struct Disk {
    name: String,
    port: u64,
    /// With an interrupt: the controller's interrupt status register and this port's bit in it.
    irq: Option<(u64, u32)>,
    /// Befehlsliste (1 KB), FIS-Empfang (256 B), Befehlstabelle (Slot 0), Datenpuffer
    clb: u64,
    ctba: u64,
    data: u64,
    sectors: u64,
    /// Seriennummer aus IDENTIFY (Wörter 10–19)
    serial: String,
    /// The port did not stop: the drive may still use the buffers, nothing is sent any more.
    tot: bool,
    /// The drive erases itself (`pflege.rs`): no command before it has answered.
    loescht: bool,
    versuche: ultar_ringe::neustart::Versuche,
}

/// How a command ended without success.
enum Ende {
    /// The drive reports an error (task file).
    Fehler(u32),
    /// No answer in time, or the drive stayed busy before it.
    Still(&'static str),
}

impl Disk {
    /// Waits for the command in slot 0 (with the interrupt when the controller has one).
    fn finished(&self) -> bool {
        let p = self.port;
        let over = || r(p + P_CI) & 1 == 0 || r(p + P_IS) & IS_TFES != 0;
        let Some((hba_is, bit)) = self.irq else {
            return wait(over, BEFEHL_MS);
        };
        let done = LINE.wait(crate::arch::uptime_ms() + BEFEHL_MS, over);
        // acknowledged here, not in the handler: port first, then the controller's bit, so
        // that the next completion raises the interrupt again
        w(p + P_IS, r(p + P_IS));
        w(hba_is, bit);
        done
    }

    /// ATA-Befehl ausführen; `bytes` Daten vom Gerät nach `self.data`. Nach jedem Fehlschlag wird der Port neu
    /// gestartet, bevor irgendetwas anderes geschieht (OFFEN-PLAN 7.18): der Controller hält nach einem Fehler die
    /// Befehlsliste an – ohne Neustart war die Platte nach dem ersten unlesbaren Sektor bis zum nächsten Einschalten
    /// verloren –, und ein Befehl ohne Antwort läuft weiter und griffe in den Puffer des nächsten. Ein Befehl ohne
    /// Antwort wird einmal wiederholt.
    fn ata(&mut self, cmd: u16, lba: u64, count: u16, bytes: usize) -> Result<()> {
        if self.tot {
            return Err("SATA: Port steht nicht still, Laufwerk abgeschaltet".into());
        }
        if self.loescht {
            return Err("SATA: das Laufwerk löscht sich gerade".into());
        }
        let mut what = "";
        for _ in 0..2 {
            match self.versuch(cmd, lba, count, bytes) {
                Ok(()) => return Ok(()),
                Err(Ende::Fehler(tfd)) => {
                    self.port_neu("ATA-Fehler")?;
                    return Err(format!("ATA-Fehler (TFD {tfd:#x})"));
                }
                Err(Ende::Still(w)) => {
                    what = w;
                    self.port_neu(w)?;
                    if !self.versuche.noch_einmal(crate::arch::uptime_ms()) {
                        break;
                    }
                }
            }
        }
        Err(what.into())
    }

    /// Port anhalten und wieder starten (AHCI 1.3.1, 6.2.2): danach läuft kein Befehl mehr. Hält er nicht an oder bleibt
    /// das Laufwerk beschäftigt, wird die Verbindung neu aufgebaut (COMRESET, 10.4.2).
    fn port_neu(&mut self, why: &str) -> Result<()> {
        let p = self.port;
        crate::kprintln!("[ahci] {}: {why} (TFD {:#x}, SERR {:#x}), Port neu gestartet", self.name, r(p + P_TFD), r(p + P_SERR));
        w(p + P_CMD, r(p + P_CMD) & !CMD_ST);
        let mut still = wait(|| r(p + P_CMD) & CMD_CR == 0, 500);
        if !still || r(p + P_TFD) & TFD_BUSY != 0 {
            w(p + P_SCTL, (r(p + P_SCTL) & !0xf) | 1);
            crate::arch::sleep_us(2000);
            w(p + P_SCTL, r(p + P_SCTL) & !0xf);
            wait(|| r(p + P_SSTS) & 0xf == 3, 1000);
            still = wait(|| r(p + P_CMD) & CMD_CR == 0, 500);
        }
        if !still {
            self.tot = true;
            return Err("SATA: Port hält nicht an, Laufwerk abgeschaltet".into());
        }
        w(p + P_SERR, 0xffff_ffff);
        w(p + P_IS, 0xffff_ffff);
        if let Some((hba_is, bit)) = self.irq {
            w(hba_is, bit);
        }
        wait(|| r(p + P_TFD) & TFD_BUSY == 0, 5000);
        w(p + P_CMD, r(p + P_CMD) | CMD_ST);
        Ok(())
    }

    /// Ein Versuch über Slot 0.
    fn versuch(&mut self, cmd: u16, lba: u64, count: u16, bytes: usize) -> core::result::Result<(), Ende> {
        let p = self.port;
        if !wait(|| r(p + P_TFD) & TFD_BUSY == 0, 1000) {
            return Err(Ende::Still("Laufwerk beschäftigt"));
        }
        self.absenden(cmd, lba, count, bytes);
        let done = self.finished();
        let tfd = r(p + P_TFD);
        if !done {
            return Err(Ende::Still("Zeitüberschreitung"));
        }
        // (with the interrupt `finished` has acknowledged the port's status already: the task file says it, too)
        if r(p + P_IS) & IS_TFES != 0 || tfd & 1 != 0 {
            return Err(Ende::Fehler(tfd));
        }
        Ok(())
    }

    /// Stellt den Befehl in Slot 0 und gibt ihn dem Laufwerk; vorher war es frei (`P_TFD`).
    fn absenden(&mut self, cmd: u16, lba: u64, count: u16, bytes: usize) {
        let p = self.port;
        // Befehlstabelle: H2D-Register-FIS (Norm Abschnitt 4.2.3, SATA 10.5.6)
        let mut fis = [0u8; 16];
        fis[0] = 0x27;
        fis[1] = 0x80;
        fis[2] = cmd as u8;
        fis[3] = (cmd >> 8) as u8;
        fis[4] = lba as u8;
        fis[5] = (lba >> 8) as u8;
        fis[6] = (lba >> 16) as u8;
        fis[7] = 1 << 6;
        fis[8] = (lba >> 24) as u8;
        fis[9] = (lba >> 32) as u8;
        fis[10] = (lba >> 40) as u8;
        fis[12] = count as u8;
        fis[13] = (count >> 8) as u8;
        // SAFETY: `ctba` is this port's own command table page (DMA, 4096 bytes): the FIS and 16 PRD
        // entries (0x80 + 256 bytes) lie in it, and no command runs (TFD was idle above).
        unsafe {
            core::ptr::write_bytes(self.ctba as *mut u8, 0, 0x80 + 16 * 16);
            core::ptr::copy_nonoverlapping(fis.as_ptr(), self.ctba as *mut u8, fis.len());
        }
        // PRD-Tabelle: eine Zeile je 4-KB-Seite
        let pages = bytes.div_ceil(4096).max(1);
        for i in 0..pages {
            let e = self.ctba + 0x80 + i as u64 * 16;
            let a = self.data + i as u64 * 4096;
            let n = (bytes - i * 4096).min(4096);
            w(e, a as u32);
            w(e + 4, (a >> 32) as u32);
            w(e + 12, (n as u32 - 1) & 0x3f_ffff);
        }
        // Kopf in der Befehlsliste: FIS 5 Doppelwörter, W-Bit beim Schreiben, PRDTL
        w(self.clb, 5 | if pflege::schreibt(cmd) { 1 << 6 } else { 0 } | ((pages as u32) << 16));
        w(self.clb + 4, 0);
        w(self.clb + 8, self.ctba as u32);
        w(self.clb + 12, (self.ctba >> 32) as u32);
        w(p + P_IS, 0xffff_ffff);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        w(p + P_CI, 1);
    }
}

/// Port anhalten, Speicher zuweisen, wieder starten (Norm Abschnitt 10.1.2 / 10.3)
fn port_init(dma: DmaDev, p: u64) -> Option<(u64, u64, u64)> {
    w(p + P_CMD, r(p + P_CMD) & !CMD_ST);
    if !wait(|| r(p + P_CMD) & CMD_CR == 0, 500) {
        return None;
    }
    w(p + P_CMD, r(p + P_CMD) & !CMD_FRE);
    if !wait(|| r(p + P_CMD) & CMD_FR == 0, 500) {
        return None;
    }
    let mem = dma_alloc(dma, 1)?; // 0x000 Befehlsliste (1 KB), 0x400 FIS-Empfang (256 B)
    let ctba = dma_alloc(dma, 1)?;
    let data = dma_alloc(dma, MAXB / 4096)?;
    w(p + P_CLB, mem as u32);
    w(p + P_CLB + 4, (mem >> 32) as u32);
    w(p + P_FB, (mem + 0x400) as u32);
    w(p + P_FB + 4, ((mem + 0x400) >> 32) as u32);
    w(p + P_SERR, 0xffff_ffff);
    w(p + P_IS, 0xffff_ffff);
    w(p + P_IE, 0); // Abfragebetrieb
    w(p + P_CMD, r(p + P_CMD) | CMD_FRE);
    wait(|| r(p + P_TFD) & 0x88 == 0, 1000);
    w(p + P_CMD, r(p + P_CMD) | CMD_ST);
    Some((mem, ctba, data))
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-ahci"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.class == 0x01 && d.subclass == 0x06 && d.prog_if == 0x01
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        d.enable();
        let abar = d.bars[5].filter(|b| !b.io).ok_or("ABAR (BAR5) fehlt")?.addr;
        // Controller zurücksetzen (GHC.HR), dann AHCI-Modus (Norm 10.4.3)
        w(abar + GHC, r(abar + GHC) | (1 << 31));
        w(abar + GHC, r(abar + GHC) | 1);
        if !wait(|| r(abar + GHC) & 1 == 0, 1000) {
            return Err("Controller-Reset hängt".into());
        }
        w(abar + GHC, r(abar + GHC) | (1 << 31));
        let irq = bind_irq(d, abar);
        let pi = r(abar + PI);
        let nports = (r(abar + CAP) & 0x1f) + 1;
        let mut found = 0;
        for i in 0..32u64 {
            if pi & (1 << i) == 0 {
                continue;
            }
            let p = abar + 0x100 + i * 0x80;
            // Laufwerk hochfahren (SUD) und auf die Verbindung warten (DET = 3)
            w(p + P_CMD, r(p + P_CMD) | (1 << 1) | (1 << 2));
            // leere Ports schnell überspringen: ohne Gerät bleibt DET 0
            if !wait(|| r(p + P_SSTS) & 0xf != 0, 15) || !wait(|| r(p + P_SSTS) & 0xf == 3, 200) {
                continue;
            }
            let Some((clb, ctba, data)) = port_init(DmaDev::of(d), p) else {
                crate::kprintln!("[ahci] Port {i}: bleibt nicht stehen");
                continue;
            };
            // Signatur kommt mit dem ersten FIS vom Gerät (erst nach FRE gültig)
            wait(|| r(p + P_SIG) != 0xffff_ffff, 500);
            if r(p + P_SIG) != 0x0000_0101 {
                let sig = r(p + P_SIG);
                let what = if sig == 0xeb14_0101 { "CD/DVD-Laufwerk (ATAPI) – Treiber folgt" } else { "unbekanntes Gerät" };
                crate::kprintln!("[ahci] Port {i}: {what} (Signatur {sig:#x})");
                continue;
            }
            let irq = irq.then(|| {
                w(p + P_IE, PORT_IE);
                (abar + HBA_IS, 1u32 << i)
            });
            let mut disk = Disk { name: String::new(), port: p, irq, clb, ctba, data, sectors: 0, serial: String::new(), tot: false, loescht: false, versuche: Default::default() };
            if let Err(e) = disk.ata(ATA_IDENTIFY, 0, 0, 512) {
                crate::kprintln!("[ahci] Port {i}: IDENTIFY {e}");
                continue;
            }
            // SAFETY: IDENTIFY completed into the first page of this port's DMA buffer `data`
            // (512 bytes, page-aligned); the slice is read before the next command uses it.
            let id = unsafe { core::slice::from_raw_parts(data as *const u16, 256) };
            disk.sectors = id[100] as u64 | (id[101] as u64) << 16 | (id[102] as u64) << 32 | (id[103] as u64) << 48;
            if disk.sectors == 0 {
                disk.sectors = id[60] as u64 | (id[61] as u64) << 16;
            }
            let model = ata_text(&id[27..47]);
            disk.serial = String::from(ata_text(&id[10..20]).trim());
            let mut bl = BLOCK.lock();
            disk.name = crate::driver::disk_name(format!("sata{}", bl.iter().filter(|b| b.name().starts_with("sata")).count()));
            crate::kprintln!("[ahci] {}: {}, {} MB (Port {i} von {nports})", disk.name, model.trim(), disk.sectors / 2048);
            bl.push(Box::new(disk));
            found += 1;
        }
        if found == 0 {
            crate::kprintln!("[ahci] Controller {}: keine SATA-Laufwerke angeschlossen", d.id());
        }
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// Teardown: interrupts off, every port stopped (no command list, no received FIS: the port's DMA is
    /// over, AHCI 1.3.1 section 10.1.2), then the controller reset.
    fn remove(&self, d: &PciDev) -> Result<()> {
        let abar = d.bars[5].filter(|b| !b.io).ok_or("ABAR (BAR5) missing")?.addr;
        if r(abar + GHC) == u32::MAX {
            return Ok(()); // pulled out
        }
        w(abar + GHC, r(abar + GHC) & !(1 << 1));
        let ports = r(abar + PI);
        let mut stopped = true;
        for p in (0..32u64).filter(|i| ports & 1 << i != 0).map(|i| abar + 0x100 + i * 0x80) {
            w(p + P_IE, 0);
            w(p + P_CMD, r(p + P_CMD) & !CMD_ST);
            stopped &= wait(|| r(p + P_CMD) & CMD_CR == 0, 500);
            w(p + P_CMD, r(p + P_CMD) & !CMD_FRE);
            stopped &= wait(|| r(p + P_CMD) & CMD_FR == 0, 500);
        }
        w(abar + GHC, r(abar + GHC) | 1);
        if wait(|| r(abar + GHC) & 1 == 0, 1000) && stopped {
            Ok(())
        } else {
            Err("a port or the controller does not stop".into())
        }
    }
}

/// Command list, table and buffer go back (only after `remove` stopped the ports).
impl Drop for Disk {
    fn drop(&mut self) {
        dma_free(self.clb, 1);
        dma_free(self.ctba, 1);
        dma_free(self.data, MAXB / 4096);
    }
}

impl BlockDev for Disk {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn serial(&self) -> Option<String> {
        (!self.serial.is_empty()).then(|| self.serial.clone())
    }
    fn sectors(&self) -> u64 {
        self.sectors
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        for (i, chunk) in buf.chunks_mut(MAXB).enumerate() {
            let start = lba + (i * MAXB / 512) as u64;
            self.ata(ATA_READ_DMA_EXT, start, (chunk.len() / 512) as u16, chunk.len())?;
            // SAFETY: a chunk is at most MAXB = the 16 DMA pages of `data`; the command completed.
            unsafe { core::ptr::copy_nonoverlapping(self.data as *const u8, chunk.as_mut_ptr(), chunk.len()) };
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<()> {
        for (i, chunk) in buf.chunks(MAXB).enumerate() {
            let start = lba + (i * MAXB / 512) as u64;
            if self.tot {
                return Err("SATA: Laufwerk abgeschaltet".into());
            }
            // SAFETY: at most MAXB bytes into `data`; no command runs between two `ata` calls.
            unsafe { core::ptr::copy_nonoverlapping(chunk.as_ptr(), self.data as *mut u8, chunk.len()) };
            self.ata(ATA_WRITE_DMA_EXT, start, (chunk.len() / 512) as u16, chunk.len())?;
        }
        Ok(())
    }
    fn pflege(&mut self, what: crate::rawpart::platte::Pflege, data: &mut [u8]) -> Option<Result<usize>> {
        Disk::pflege(self, what, data)
    }
    fn flush(&mut self) -> Result<()> {
        // a non-data command: the one PRD entry `ata` always fills is not used by the device
        self.ata(ATA_FLUSH_CACHE_EXT, 0, 0, 512)
    }
}
