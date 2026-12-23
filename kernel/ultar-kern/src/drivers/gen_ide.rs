//! Ultar-Kern – Treiber „gen-ide“ (Treiber-Werkstatt).
//! Gerät: IDE/PATA-Controller (PCI-Klasse 01:01) – Intel PIIX/ICH, VIA, AMD, SATA-Controller im
//! IDE-Modus („Legacy“/„Compatibility“ im BIOS), QEMU-Maschine `pc`, VirtualBox und VMware (PIIX4) ·
//! Norm: ATA/ATAPI-6 und ACS (Befehle IDENTIFY DEVICE, READ/WRITE SECTORS (EXT), FLUSH CACHE (EXT)),
//! „PCI IDE Controller Specification“ 1.0 (Kompatibilitäts- und PCI-eigene Anschlüsse); Ablauf wie der
//! Redox-Treiber `ided` (MIT, Hinweis in `drivers/kernel/THIRD-PARTY.md`).
//! Betrieb: PIO ohne Unterbrechungen (nIEN), LBA48 wo das Laufwerk es kann, sonst LBA28; der
//! Controller macht keine DMA – es gibt keinen Speicher, den das Gerät erreichen könnte. ATAPI-Laufwerke
//! (CD/DVD) werden erkannt und übergangen.

use crate::arch::{inb, inw, outb, outw};
use crate::driver::{BlockDev, Driver, Result, BLOCK};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub struct Drv;
pub static DRV: Drv = Drv;

const ST_ERR: u8 = 1 << 0;
const ST_DRQ: u8 = 1 << 3;
const ST_DF: u8 = 1 << 5;
const ST_BSY: u8 = 1 << 7;

const CMD_READ: u8 = 0x20;
const CMD_READ_EXT: u8 = 0x24;
const CMD_WRITE: u8 = 0x30;
const CMD_WRITE_EXT: u8 = 0x34;
const CMD_FLUSH: u8 = 0xe7;
const CMD_FLUSH_EXT: u8 = 0xea;
const CMD_IDENTIFY: u8 = 0xec;

/// Sektoren je Befehl (LBA28: Zähler 0 = 256).
const CHUNK: usize = 256;
/// Wartezeit eines Befehls (ein Laufwerk, das erst anläuft, braucht einige Sekunden).
const TIMEOUT_MS: u64 = 10_000;

/// Ein Kanal: Befehlsblock (8 Ports) und Steuerport (Alternativer Status / Gerätesteuerung).
#[derive(Clone, Copy)]
struct Kanal {
    cmd: u16,
    ctrl: u16,
}

// Ports eines Kanals, den `probe` dem Controller zugeordnet hat (Kompatibilitäts-Ports oder seine
// I/O-BARs): sie gehören diesem Treiber; Lesen und Schreiben dort betrifft nur diesen Kanal.
fn rd(p: u16) -> u8 {
    // SAFETY: see above.
    unsafe { inb(p) }
}
fn wr(p: u16, v: u8) {
    // SAFETY: as for `rd`.
    unsafe { outb(p, v) }
}
fn rd16(p: u16) -> u16 {
    // SAFETY: as for `rd` (the data register of the channel).
    unsafe { inw(p) }
}
fn wr16(p: u16, v: u16) {
    // SAFETY: as for `rd`.
    unsafe { outw(p, v) }
}

impl Kanal {
    /// 400 ns nach der Auswahl eines Laufwerks: viermal den alternativen Status lesen.
    fn pause(&self) {
        for _ in 0..4 {
            rd(self.ctrl);
        }
    }
    /// Wartet, bis das Laufwerk nicht mehr beschäftigt ist; dann sein Status.
    fn not_busy(&self, ms: u64) -> Result<u8> {
        let end = crate::arch::uptime_ms() + ms;
        loop {
            let s = rd(self.cmd + 7);
            if s == 0xff {
                return Err("no drive (floating bus)".into());
            }
            if s & ST_BSY == 0 {
                return Ok(s);
            }
            if crate::arch::uptime_ms() > end {
                return Err("drive stays busy".into());
            }
            crate::arch::pause();
        }
    }
    /// Wartet auf Datenbereitschaft (DRQ) eines Sektors.
    fn data_ready(&self) -> Result<()> {
        let s = self.not_busy(TIMEOUT_MS)?;
        if s & (ST_ERR | ST_DF) != 0 {
            return Err(format!("drive reports error {:#04x} (status {s:#04x})", rd(self.cmd + 1)));
        }
        if s & ST_DRQ == 0 {
            return Err(format!("no data ready (status {s:#04x})"));
        }
        Ok(())
    }
    fn select(&self, slave: bool, high: u8) {
        wr(self.cmd + 6, high | if slave { 0x10 } else { 0 });
        self.pause();
    }
    /// Schreibt Befehl `c` für `count` Sektoren ab `lba` (LBA48 oder LBA28).
    fn command(&self, slave: bool, lba48: bool, c: u8, lba: u64, count: usize) -> Result<()> {
        self.not_busy(TIMEOUT_MS)?;
        if lba48 {
            self.select(slave, 0x40);
            let n = count as u16;
            wr(self.cmd + 2, (n >> 8) as u8);
            wr(self.cmd + 3, (lba >> 24) as u8);
            wr(self.cmd + 4, (lba >> 32) as u8);
            wr(self.cmd + 5, (lba >> 40) as u8);
            wr(self.cmd + 2, n as u8);
        } else {
            self.select(slave, 0xe0 | ((lba >> 24) & 0x0f) as u8);
            wr(self.cmd + 2, count as u8); // 256 → 0
        }
        wr(self.cmd + 3, lba as u8);
        wr(self.cmd + 4, (lba >> 8) as u8);
        wr(self.cmd + 5, (lba >> 16) as u8);
        wr(self.cmd + 7, c);
        self.pause();
        Ok(())
    }
}

struct Disk {
    name: String,
    kanal: Kanal,
    slave: bool,
    lba48: bool,
    sectors: u64,
    serial: String,
}

/// Text aus IDENTIFY-Wörtern: je Wort das höhere Byte zuerst.
fn ata_text(words: &[u16]) -> String {
    words.iter().flat_map(|wd| [(wd >> 8) as u8 as char, *wd as u8 as char]).collect()
}

/// IDENTIFY DEVICE an `slave`/Master von `k`: die 256 Wörter, oder `None` (kein ATA-Laufwerk).
fn identify(k: Kanal, slave: bool) -> Option<[u16; 256]> {
    k.select(slave, 0xa0);
    if rd(k.cmd + 7) == 0xff {
        return None;
    }
    for r in 2..=5 {
        wr(k.cmd + r, 0);
    }
    wr(k.cmd + 7, CMD_IDENTIFY);
    k.pause();
    if rd(k.cmd + 7) == 0 {
        return None; // kein Laufwerk
    }
    k.not_busy(TIMEOUT_MS).ok()?;
    // ATAPI und SATA-Brücken melden sich über LBA mid/high und brechen IDENTIFY ab
    if rd(k.cmd + 4) != 0 || rd(k.cmd + 5) != 0 {
        return None;
    }
    k.data_ready().ok()?;
    let mut id = [0u16; 256];
    for w in id.iter_mut() {
        *w = rd16(k.cmd);
    }
    Some(id)
}

/// Die Kanäle des Controllers: PCI-eigene Anschlüsse (I/O-BARs) oder die festen Kompatibilitäts-Ports.
fn kanaele(d: &PciDev) -> Vec<Kanal> {
    let io = |i: usize| d.bars[i].filter(|b| b.io && b.addr != 0 && b.addr < 0x10000).map(|b| b.addr as u16);
    let mut v = Vec::new();
    for (ch, (cmd, ctrl)) in [(0x1f0u16, 0x3f6u16), (0x170, 0x376)].into_iter().enumerate() {
        let native = d.prog_if & (1 << (ch * 2)) != 0;
        if native {
            if let (Some(c), Some(s)) = (io(ch * 2), io(ch * 2 + 1)) {
                v.push(Kanal { cmd: c, ctrl: s + 2 });
            }
        } else {
            v.push(Kanal { cmd, ctrl });
        }
    }
    v
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-ide"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.class == 0x01 && d.subclass == 0x01
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        d.enable_io();
        let mut found = 0;
        for k in kanaele(d) {
            wr(k.ctrl, 0x02); // nIEN: keine Unterbrechungen
            for slave in [false, true] {
                let Some(id) = identify(k, slave) else { continue };
                let lba48 = id[83] & (1 << 10) != 0;
                let mut sectors = if lba48 { id[100] as u64 | (id[101] as u64) << 16 | (id[102] as u64) << 32 | (id[103] as u64) << 48 } else { 0 };
                if sectors == 0 {
                    sectors = id[60] as u64 | (id[61] as u64) << 16;
                }
                if sectors == 0 {
                    continue;
                }
                let model = ata_text(&id[27..47]);
                let mut bl = BLOCK.lock();
                let name = crate::driver::disk_name(format!("ide{}", bl.iter().filter(|b| b.name().starts_with("ide")).count()));
                crate::kprintln!(
                    "[ide] {name}: {}, {} MB, {} ({:#06x} {})",
                    model.trim(), sectors / 2048, if lba48 { "LBA48" } else { "LBA28" }, k.cmd, if slave { "Slave" } else { "Master" }
                );
                let serial = String::from(ata_text(&id[10..20]).trim());
                bl.push(Box::new(Disk { name, kanal: k, slave, lba48, sectors, serial }));
                found += 1;
            }
        }
        if found == 0 {
            crate::kprintln!("[ide] Controller {}: keine ATA-Laufwerke angeschlossen", d.id());
        }
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// Teardown: nothing runs between two calls (every byte goes through the data port, no DMA, interrupts are off).
    fn remove(&self, _d: &PciDev) -> Result<()> {
        Ok(())
    }
}

impl Disk {
    fn check(&self, lba: u64, len: usize) -> Result<()> {
        if !len.is_multiple_of(512) || lba.saturating_add((len / 512) as u64) > self.sectors {
            return Err("outside the drive".into());
        }
        if !self.lba48 && lba + (len / 512) as u64 > 1 << 28 {
            return Err("beyond LBA28".into());
        }
        Ok(())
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
        self.check(lba, buf.len())?;
        let k = self.kanal;
        for (i, chunk) in buf.chunks_mut(CHUNK * 512).enumerate() {
            let n = chunk.len() / 512;
            let c = if self.lba48 { CMD_READ_EXT } else { CMD_READ };
            k.command(self.slave, self.lba48, c, lba + (i * CHUNK) as u64, n)?;
            for sector in chunk.chunks_mut(512) {
                k.data_ready()?;
                for pair in sector.chunks_mut(2) {
                    pair.copy_from_slice(&rd16(k.cmd).to_le_bytes());
                }
            }
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<()> {
        self.check(lba, buf.len())?;
        let k = self.kanal;
        for (i, chunk) in buf.chunks(CHUNK * 512).enumerate() {
            let n = chunk.len() / 512;
            let c = if self.lba48 { CMD_WRITE_EXT } else { CMD_WRITE };
            k.command(self.slave, self.lba48, c, lba + (i * CHUNK) as u64, n)?;
            for sector in chunk.chunks(512) {
                k.data_ready()?;
                for pair in sector.chunks(2) {
                    wr16(k.cmd, u16::from_le_bytes([pair[0], pair[1]]));
                }
            }
            let s = k.not_busy(TIMEOUT_MS)?;
            if s & (ST_ERR | ST_DF) != 0 {
                return Err(format!("write: drive reports error {:#04x}", rd(k.cmd + 1)));
            }
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<()> {
        let k = self.kanal;
        k.command(self.slave, self.lba48, if self.lba48 { CMD_FLUSH_EXT } else { CMD_FLUSH }, 0, 0)?;
        // ein voller Schreibcache braucht länger als ein Lesebefehl
        let s = k.not_busy(3 * TIMEOUT_MS)?;
        if s & (ST_ERR | ST_DF) != 0 {
            return Err(format!("cache flush: drive reports error {:#04x}", rd(k.cmd + 1)));
        }
        Ok(())
    }
}
