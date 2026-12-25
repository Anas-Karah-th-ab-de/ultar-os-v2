//! NVMe: SSDs in Laptops, PCs und Servern (PCI-Klasse 01/08/02). Eigene Umsetzung nach NVM Express Base 2.0:
//! Admin-Warteschlange, Identify, eine E/A-Warteschlange, Lesen über PRP-Listen.

use crate::driver::{BlockDev, Driver, Result, BLOCK};
use crate::iommu::{dma_alloc, dma_free, DmaDev};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicU64, Ordering};
use ultar_ringe::nvme::{cid_of, einordnen, Eintrag};

/// Completions passed over because they answered an earlier command (whose wait ran out).
pub static STALE: AtomicU64 = AtomicU64::new(0);

mod pflege;
mod start;
use start::{Ende, Steuerung};

/// Longest wait for one command: a drive that tidies up may take seconds. After it the controller is restarted.
const BEFEHL_MS: u64 = 8000;

pub struct Drv;
pub static DRV: Drv = Drv;

const QN: u16 = 64;
/// Most write commands given at once (fewer than [`QN`]): many small runs, the block marks of the encrypted data
/// partition, take as long as one or two (`write_parts`).
const MANY: usize = 32;

/// Large reads go out as up to [`SLOTS`] commands at once (the drive works on them together; one
/// command after the other read 256 MB/s on the Beelink, a language model of 36 GB took 139 s;
/// 8 at once 80 s, 32 at once 78 s – the rest is no longer the drive). 8 keeps the buffer at 1 MiB.
const SLOTS: usize = 8;
/// Pages of the PRP lists of all slots (256 bytes per slot).
const PRP_PAGES: usize = (SLOTS * 256).div_ceil(4096);
/// Pages of one slot of the read buffer (128 KiB; smaller when the drive allows less per command).
const SLOT_PAGES: usize = 32;

/// BAR0 of every controller in use (0 = free), for the shutdown notification at power-off and restart.
static IN_USE: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// Tells every controller in use that its power goes (CC.SHN = normal shutdown) and waits for each to
/// finish (CSTS.SHST = complete, at most 3 s): the drive writes back its caches and mapping tables and
/// counts no unsafe shutdown – after an unsafe one a drive may need longer at the next start than a
/// firmware waits. No locks and no interrupts: called at power-off and restart, perhaps from the timer
/// interrupt.
pub fn herunterfahren() {
    let ende = crate::arch::uptime_ms() + 3000;
    for slot in IN_USE.iter() {
        let bar = slot.swap(0, Ordering::Relaxed);
        if bar == 0 {
            continue;
        }
        // BAR0 of a controller this driver enabled (`IN_USE`); CC (0x14) and CSTS (0x1c) are 32-bit
        let cc = r32(bar + 0x14);
        if cc & 1 == 0 || r32(bar + 0x1c) == u32::MAX {
            continue;
        }
        w32(bar + 0x14, (cc & !(3 << 14)) | (1 << 14));
        while (r32(bar + 0x1c) >> 2) & 3 != 2 && crate::arch::uptime_ms() < ende {
            core::hint::spin_loop();
        }
    }
}

struct Q {
    sq: u64,
    cq: u64,
    sq_tail: u16,
    cq_head: u16,
    phase: bool,
    /// Completions of this queue raise the controller's interrupt.
    irq: bool,
    sq_db: u64,
    cq_db: u64,
    /// Queue id (0 = admin): completions must name it (`ultar_ringe::nvme`).
    qid: u16,
    /// The controller's registers (a drive that was pulled out reads all ones there).
    bar: u64,
}

struct Nvme {
    name: String,
    admin: Q,
    io: Q,
    nsid: u32,
    lba_size: usize,
    sectors: u64,
    data: u64,
    prp: u64,
    /// Buffer for several commands at once (`SLOTS * SLOT_PAGES` pages) and the PRP lists of [`SLOTS`] of them
    /// ([`PRP_PAGES`], 256 bytes per slot); 0: not there, everything uses `data`, one command at a time.
    big: u64,
    big_prp: u64,
    /// Bytes per command in `big` (at most `SLOT_PAGES` pages, and no more than the drive's MDTS).
    slot_bytes: usize,
    cid: u16,
    /// Seriennummer aus Identify Controller (Bytes 4–23)
    serial: String,
    steuerung: Steuerung,
}

/// The interrupt of the I/O completion queues (all NVMe controllers share the line's counters).
static LINE: crate::irqwait::Line = crate::irqwait::Line::new();

fn on_interrupt(_vector: u8) {
    LINE.fired();
}

/// The interrupt's numbers (for reports).
pub fn irq_stats() -> crate::irqwait::Stats {
    LINE.stats()
}

/// Gives the controller its interrupt (MSI-X entry 0, else MSI) unless the switch
/// (`disk_irq`) says no; `false`: completions are polled.
fn bind_irq(d: &PciDev) -> bool {
    if let Err(why) = super::disk_irq::allowed(super::disk_irq::Disk::Nvme) {
        crate::kprintln!("[nvme] interrupt not used ({why}), completions are polled");
        return false;
    }
    match LINE.bind(d, on_interrupt) {
        Ok((v, kind)) => {
            crate::kprintln!("[nvme] {} vector {v:#x} for the admin and the I/O completion queue", kind.name());
            true
        }
        Err(e) => {
            crate::kprintln!("[nvme] no interrupt ({e}), completions are polled");
            false
        }
    }
}

fn poll(end_ms: u64, mut there: impl FnMut() -> bool) -> bool {
    loop {
        if there() {
            return true;
        }
        if crate::arch::uptime_ms() > end_ms {
            return false;
        }
        crate::arch::pause();
    }
}

/// Volatile access of width `T` at `a`: in this file `a` is always built from the controller's BAR0
/// (registers and doorbells, mapped uncached by the PCI scan) or from one of its DMA buffers
/// (`dma_alloc`: queues, data, PRP list – identity-mapped), at an offset inside it and aligned.
fn rd<T: Copy>(a: u64) -> T {
    // SAFETY: see above – a mapped, aligned register or DMA field of this controller.
    unsafe { read_volatile(a as *const T) }
}
fn r32(a: u64) -> u32 {
    rd(a)
}
fn w32(a: u64, v: u32) {
    // SAFETY: as for `rd`.
    unsafe { write_volatile(a as *mut u32, v) }
}
fn r64(a: u64) -> u64 {
    r32(a) as u64 | (r32(a + 4) as u64) << 32
}
fn w64(a: u64, v: u64) {
    w32(a, v as u32);
    w32(a + 4, (v >> 32) as u32);
}

impl Q {
    /// Puts command `cmd` into the submission queue without ringing the doorbell.
    fn put(&mut self, cmd: &[u32; 16]) {
        let e = self.sq + self.sq_tail as u64 * 64;
        for (i, v) in cmd.iter().enumerate() {
            w32(e + i as u64 * 4, *v);
        }
        self.sq_tail = (self.sq_tail + 1) % QN;
    }

    /// The entry at the head of the completion queue was read: its place is the controller's again.
    fn weiter(&mut self) {
        self.cq_head = (self.cq_head + 1) % QN;
        if self.cq_head == 0 {
            self.phase = !self.phase;
        }
        w32(self.cq_db, self.cq_head as u32);
    }

    /// Rings the doorbell for the commands put so far and waits for the completions of the `n`
    /// commands with ids `first, first + 1, …` (wrapping), in any order. A completion of an earlier
    /// command whose wait ran out is passed over as in [`Q::run`].
    fn run_many(&mut self, first: u16, n: u16) -> core::result::Result<(), Ende> {
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        w32(self.sq_db, self.sq_tail as u32);
        let end = crate::arch::uptime_ms() + BEFEHL_MS;
        let (mut left, mut failed) = (n, None);
        for _ in 0..2 * QN {
            if left == 0 {
                break;
            }
            let c = self.cq + self.cq_head as u64 * 16;
            let (phase, irq) = (self.phase, self.irq);
            let there = || (rd::<u16>(c + 14) & 1 == 1) == phase;
            let over = start::vorbei(self.bar, there);
            let done = if irq { LINE.wait(end, over) } else { poll(end, over) };
            if !done || !there() {
                break;
            }
            let dw3 = r32(c + 12);
            // one of ours: ask for exactly its id (only the queue checks can refuse it); else for an id
            // it does not carry, so that it counts as earlier
            let id = dw3 as u16;
            let want = if id.wrapping_sub(first) < n { id } else { id.wrapping_add(1) };
            let entry = einordnen(r32(c), r32(c + 8), dw3, want, self.qid, QN);
            self.weiter();
            match entry {
                Eintrag::Meiner(a) => {
                    left -= 1;
                    if a.status != 0 {
                        failed = Some(a.status);
                    }
                }
                Eintrag::Veraltet => {
                    STALE.fetch_add(1, Ordering::Relaxed);
                }
                Eintrag::Falsch => return Err(Ende::Still("impossible completion (faulty device)")),
            }
        }
        match (left, failed) {
            (0, None) => Ok(()),
            (0, Some(st)) => Err(Ende::Fehler(st)),
            _ => Err(Ende::Still("no answer in time")),
        }
    }

    /// Befehl (16 Doppelwörter) einstellen und auf die Erledigung warten. Liefert (Status, DW0).
    fn run(&mut self, cmd: &[u32; 16]) -> core::result::Result<u32, Ende> {
        let e = self.sq + self.sq_tail as u64 * 64;
        for (i, v) in cmd.iter().enumerate() {
            w32(e + i as u64 * 4, *v);
        }
        self.sq_tail = (self.sq_tail + 1) % QN;
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        w32(self.sq_db, self.sq_tail as u32);
        let end = crate::arch::uptime_ms() + BEFEHL_MS;
        let cid = cid_of(cmd[0]);
        // a completion for an earlier command (its wait ran out) is taken off the queue and passed
        // over, at most one queue's worth; the time limit holds throughout (PRE-PRODUCTION 4.4)
        for _ in 0..QN {
            let c = self.cq + self.cq_head as u64 * 16;
            let (phase, irq) = (self.phase, self.irq);
            let there = || (rd::<u16>(c + 14) & 1 == 1) == phase;
            // with the interrupt: once it proved itself the core halts between looks, never
            // longer than to its next timer tick, and reads the queue itself after every wake-up
            // (a lost interrupt costs time, the time limit below still ends the wait); the
            // completion is acknowledged by the head doorbell below, MSI/MSI-X need no more
            let over = start::vorbei(self.bar, there);
            let done = if irq { LINE.wait(end, over) } else { poll(end, over) };
            if !done || !there() {
                break;
            }
            let entry = einordnen(r32(c), r32(c + 8), r32(c + 12), cid, self.qid, QN);
            self.weiter();
            match entry {
                Eintrag::Meiner(a) if a.status == 0 => return Ok(a.dw0),
                Eintrag::Meiner(a) => return Err(Ende::Fehler(a.status)),
                Eintrag::Veraltet => STALE.fetch_add(1, Ordering::Relaxed),
                Eintrag::Falsch => return Err(Ende::Still("impossible completion (faulty device)")),
            };
        }
        Err(Ende::Still("no answer in time"))
    }
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "nvme"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.class == 0x01 && d.subclass == 0x08 && d.prog_if == 0x02
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        d.enable();
        let dma = DmaDev::of(d);
        let bar = d.bars[0].filter(|b| !b.io).ok_or("BAR0 fehlt")?.addr;
        let cap = r64(bar);
        let stride = 4u64 << ((cap >> 32) & 0xf);
        if !start::aus(bar) {
            return Err("Controller lässt sich nicht abschalten".into());
        }
        let mut admin = Q::new(dma, bar, 0, stride).ok_or("kein Speicher")?;
        start::an(bar, &admin)?;
        let data = dma_alloc(dma, 17).ok_or("kein Speicher")?; // 64 KB Daten + 4 KB Identify
        let ident = data + 16 * 4096;
        // Identify Controller (CNS 1): Seriennummer und Modell
        let mut c = [0u32; 16];
        c[0] = 0x06 | (1 << 16);
        c[6] = ident as u32;
        c[7] = (ident >> 32) as u32;
        c[10] = 1;
        admin.run(&c)?;
        // SAFETY: `ident` is the 17th page of this controller's DMA buffer; Identify Controller
        // completed (`run` waited), bytes 4..24 (SN) and 24..64 (MN) lie inside it.
        let (serial_raw, model_raw) = unsafe { (core::slice::from_raw_parts((ident + 4) as *const u8, 20), core::slice::from_raw_parts((ident + 24) as *const u8, 40)) };
        let model = alloc::string::ToString::to_string(String::from_utf8_lossy(model_raw).trim());
        // MDTS (byte 77): most a command may move, in units of the smallest page (CAP.MPSMIN); 0 = no limit
        let mdts = rd::<u8>(ident + 77) as u32;
        let min_page = 4096usize << ((cap >> 48) & 0xf);
        let max_bytes = if mdts == 0 || mdts > 20 { usize::MAX } else { min_page << mdts };
        let slot_bytes = (SLOT_PAGES * 4096).min(max_bytes);
        let serial = alloc::string::ToString::to_string(String::from_utf8_lossy(serial_raw).trim());
        // Namensraum 1 (CNS 0): Größe und Blockgröße
        c = [0u32; 16];
        c[0] = 0x06 | (2 << 16);
        c[1] = 1;
        c[6] = ident as u32;
        c[7] = (ident >> 32) as u32;
        c[10] = 0;
        admin.run(&c)?;
        let nsze = r64(ident);
        let flbas = rd::<u8>(ident + 26) & 0xf;
        let lbaf = r32(ident + 128 + flbas as u64 * 4);
        // the block size comes from the device: one block must fit the 64-KiB data buffer (a
        // larger one would be written past it); 512 B to 4 KiB is what disks use
        let lbads = (lbaf >> 16) & 0xff;
        if !(9..=12).contains(&lbads) {
            return Err(format!("NVMe: block size 2^{lbads} not supported"));
        }
        let lba_size = 1usize << lbads;
        // E/A-Warteschlange 1: erst Abschluss-, dann Übergabe-Schlange
        let mut io = Q::new(dma, bar, 1, stride).ok_or("kein Speicher")?;
        io.irq = bind_irq(d);
        // the admin completion queue always uses vector 0 (NVMe 2.0 §3.1.3.7), the one the
        // I/O completion queue is given below; the commands before this were polled
        admin.irq = io.irq;
        start::ea_schlangen(&mut admin, &io)?;
        let prp = dma_alloc(dma, 1).ok_or("kein Speicher")?;
        // without it every read is one command after the other (works, only slower)
        let (big, big_prp) = match (slot_bytes >= 8192).then(|| (dma_alloc(dma, SLOTS * SLOT_PAGES), dma_alloc(dma, PRP_PAGES))) {
            Some((Some(b), Some(l))) => (b, l),
            _ => (0, 0),
        };
        if let Some(slot) = IN_USE.iter().find(|s| s.load(Ordering::Relaxed) == 0) {
            slot.store(bar, Ordering::Relaxed);
        }
        let mut bl = BLOCK.lock();
        let name = crate::driver::disk_name(format!("nvme{}n1", bl.iter().filter(|b| b.name().starts_with("nvme")).count()));
        crate::kprintln!("[nvme] {name}: {model}, {} MB, Block {lba_size} B", nsze * lba_size as u64 / (1 << 20));
        bl.push(Box::new(Nvme { name, admin, io, nsid: 1, lba_size, sectors: nsze, data, prp, big, big_prp, slot_bytes, cid: 10, serial, steuerung: Steuerung::new(bar) }));
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// Teardown: normal shutdown (the drive writes back its cache, NVMe 2.0 §3.6), then the controller off
    /// (CC.EN = 0, confirmed by CSTS.RDY = 0: no more access to queues or buffers).
    fn remove(&self, d: &PciDev) -> Result<()> {
        let bar = d.bars[0].filter(|b| !b.io).ok_or("BAR0 missing")?.addr;
        if let Some(slot) = IN_USE.iter().find(|s| s.load(Ordering::Relaxed) == bar) {
            slot.store(0, Ordering::Relaxed);
        }
        w32(bar + 0x14, (r32(bar + 0x14) & !(3 << 14)) | (1 << 14));
        poll(crate::arch::uptime_ms() + 3000, || (r32(bar + 0x1c) >> 2) & 3 == 2 || start::weg(bar));
        if start::aus(bar) {
            Ok(())
        } else {
            Err("controller does not switch off".into())
        }
    }
}

/// Queues and buffers go back (only after `remove` switched the controller off).
impl Drop for Nvme {
    fn drop(&mut self) {
        for q in [&self.admin, &self.io] {
            dma_free(q.sq, 1);
            dma_free(q.cq, 1);
        }
        dma_free(self.data, 17);
        dma_free(self.prp, 1);
        if self.big != 0 {
            dma_free(self.big, SLOTS * SLOT_PAGES);
            dma_free(self.big_prp, PRP_PAGES);
        }
    }
}

impl BlockDev for Nvme {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn serial(&self) -> Option<String> {
        (!self.serial.is_empty()).then(|| self.serial.clone())
    }
    fn sectors(&self) -> u64 {
        self.sectors
    }
    fn sector_size(&self) -> usize {
        self.lba_size
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        if self.big != 0 && buf.len() > 64 * 1024 {
            return self.read_many(lba, buf);
        }
        let per = 64 * 1024 / self.lba_size;
        for (i, chunk) in buf.chunks_mut(64 * 1024).enumerate() {
            self.rw(0x02, lba + (i * per) as u64, chunk.len())?;
            // SAFETY: a chunk is at most 64 KiB = the first 16 pages of the DMA buffer `data`; done.
            unsafe { core::ptr::copy_nonoverlapping(self.data as *const u8, chunk.as_mut_ptr(), chunk.len()) };
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<()> {
        if self.big != 0 && buf.len() > 64 * 1024 {
            return self.write_parts(0, &[(lba, buf)]);
        }
        let per = 64 * 1024 / self.lba_size;
        for (i, chunk) in buf.chunks(64 * 1024).enumerate() {
            if self.steuerung.haengt {
                // an earlier command may still use `data`: restarted first (a flush, or this fails)
                self.flush()?;
            }
            // SAFETY: as in `read`; no command uses `data` between two `rw` calls.
            unsafe { core::ptr::copy_nonoverlapping(chunk.as_ptr(), self.data as *mut u8, chunk.len()) };
            self.rw(0x01, lba + (i * per) as u64, chunk.len())?;
        }
        Ok(())
    }
    fn pflege(&mut self, what: crate::rawpart::platte::Pflege, data: &mut [u8]) -> Option<Result<usize>> {
        Nvme::pflege(self, what, data)
    }
    fn write_many(&mut self, base: u64, parts: &[(u64, &[u8])]) -> Result<()> {
        if self.big == 0 {
            return parts.iter().try_for_each(|(at, data)| self.write(base + at, data));
        }
        self.write_parts(base, parts)
    }
    /// NVM command Flush (opcode 0x00, NVMe 2.0 §7.1): volatile write cache to media.
    fn flush(&mut self) -> Result<()> {
        self.sicher(|n| {
            n.cid = n.cid.wrapping_add(1);
            let mut c = [0u32; 16];
            c[0] = (n.cid as u32) << 16;
            c[1] = n.nsid;
            n.io.run(&c).map(|_| ())
        })
    }
}

impl Nvme {
    /// Reads `buf` from `lba` on with up to [`SLOTS`] commands at a time (each `slot_bytes`, its own
    /// part of `big` and its own PRP list), then copies each part out.
    fn read_many(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        let sb = self.slot_bytes;
        let per = (sb / self.lba_size) as u64;
        let mut at = lba;
        for batch in buf.chunks_mut(SLOTS * sb) {
            let parts = batch.len().div_ceil(sb);
            self.sicher(|n| {
                let first = n.cid.wrapping_add(1);
                for k in 0..parts {
                    let len = sb.min(batch.len() - k * sb);
                    let data = n.big + (k * SLOT_PAGES * 4096) as u64;
                    let list = n.big_prp + k as u64 * 256;
                    n.cid = n.cid.wrapping_add(1);
                    let c = n.command(0x02, at + k as u64 * per, len, data, list);
                    n.io.put(&c);
                }
                n.io.run_many(first, parts as u16)
            })?;
            for (k, part) in batch.chunks_mut(sb).enumerate() {
                let data = self.big + (k * SLOT_PAGES * 4096) as u64;
                // SAFETY: slot `k` of the DMA buffer `big` (`SLOT_PAGES` pages, `part.len()` <= `sb`
                // <= that); its read completed (`run_many` waited for all).
                unsafe { core::ptr::copy_nonoverlapping(data as *const u8, part.as_mut_ptr(), part.len()) };
            }
            at += parts as u64 * per;
        }
        Ok(())
    }

    /// Writes the runs `parts` (first sector counted from `base`), as many commands at a time as [`MANY`] and `big`
    /// allow: each has pages of its own there, one of more than two pages also a PRP list.
    fn write_parts(&mut self, base: u64, parts: &[(u64, &[u8])]) -> Result<()> {
        let (sb, per) = (self.slot_bytes, (self.slot_bytes / self.lba_size) as u64);
        let mut cut = parts.iter().flat_map(|(at, d)| d.chunks(sb).zip(0u64..).map(move |(c, k)| (base + at + k * per, c))).peekable();
        while cut.peek().is_some() {
            if self.steuerung.haengt {
                // an earlier command may still use `big`: restarted first (a flush, or this fails)
                self.flush()?;
            }
            // of each command: sector, bytes, its first page in `big`, its PRP list
            let mut batch = [(0u64, 0usize, 0usize, 0usize); MANY];
            let (mut n, mut pages, mut lists) = (0, 0, 0);
            while let Some((at, c)) = cut.next_if(|(_, c)| {
                let p = c.len().div_ceil(4096);
                n < MANY && pages + p <= SLOTS * SLOT_PAGES && lists + (p > 2) as usize <= SLOTS
            }) {
                // SAFETY: pages `pages..` of the DMA buffer `big` are inside it (checked above) and no command uses
                // `big` between two batches (`run_many` waited for all, a restart ended the others).
                unsafe { core::ptr::copy_nonoverlapping(c.as_ptr(), (self.big + pages as u64 * 4096) as *mut u8, c.len()) };
                batch[n] = (at, c.len(), pages, lists.min(SLOTS - 1));
                let p = c.len().div_ceil(4096);
                (n, pages, lists) = (n + 1, pages + p, lists + (p > 2) as usize);
            }
            self.sicher(|q| {
                let first = q.cid.wrapping_add(1);
                for &(at, len, page, list) in &batch[..n] {
                    q.cid = q.cid.wrapping_add(1);
                    let c = q.command(0x01, at, len, q.big + page as u64 * 4096, q.big_prp + list as u64 * 256);
                    q.io.put(&c);
                }
                q.io.run_many(first, n as u16)
            })?;
        }
        Ok(())
    }

    /// Command `op` (0x02 read, 0x01 write) of `len` bytes at `start` with the data at `data`;
    /// pages after the second are named in the PRP list at `list`.
    fn command(&self, op: u32, start: u64, len: usize, data: u64, list: u64) -> [u32; 16] {
        let blocks = len.div_ceil(self.lba_size);
        let pages = len.div_ceil(4096);
        let mut c = [0u32; 16];
        c[0] = op | ((self.cid as u32) << 16);
        c[1] = self.nsid;
        c[6] = data as u32;
        c[7] = (data >> 32) as u32;
        let prp2 = match pages {
            0 | 1 => 0,
            2 => data + 4096,
            _ => {
                for p in 1..pages {
                    w64(list + (p as u64 - 1) * 8, data + p as u64 * 4096);
                }
                list
            }
        };
        c[8] = prp2 as u32;
        c[9] = (prp2 >> 32) as u32;
        c[10] = start as u32;
        c[11] = (start >> 32) as u32;
        c[12] = (blocks - 1) as u32;
        c
    }

    /// Lese-/Schreibbefehl (0x02/0x01) über den DMA-Puffer
    fn rw(&mut self, op: u32, start: u64, len: usize) -> Result<()> {
        self.sicher(|n| {
            n.cid = n.cid.wrapping_add(1);
            let c = n.command(op, start, len, n.data, n.prp);
            n.io.run(&c).map(|_| ())
        })
    }
}
