//! USB4/Thunderbolt host interface driver (NHI) with a software connection manager, e.g. the two
//! integrated host interfaces 8086:7ec2/7ec3 of the Beelink GTi15 Ultra.
//!
//! The logic lives in `drivers/kernel/usb4` (control packets, configuration spaces, rings, the
//! connection manager with USB3, PCIe and DisplayPort tunnels; tested on the host against a
//! simulated fabric). This module adds the PCI binding, DMA memory for ring 0, MMIO, polling,
//! the console command `usb4`, `/proc/ultar/usb4` and the self test (USB4TEST).
//!
//! Start: probing only reads. The rings and the manager start with the console command
//! `usb4 start`, in the self test, or by themselves when the start partition holds the file
//! `ultar/usb4` with the word `on`. PCIe tunnels (DMA access for the device) stay off until
//! `usb4 pcie an`. Plan and state: `docs/integration/usb4.md`.

use crate::driver::{Driver, Result};
use crate::kprintln;
use crate::pci::PciDev;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_usb4::chan::{Chan, Clock};
use ultar_usb4::cm::{Cm, Policy};
use ultar_usb4::ident;
use ultar_usb4::nhi::{self, Dma, Link, Regs};

/// The driver.
pub struct Drv;
/// The driver instance for `drivers::ALL`.
pub static DRV: Drv = Drv;

/// Descriptors per ring.
const RING_SIZE: u16 = 16;
/// Poll at most this often (µs).
const POLL_EVERY_US: u64 = 20_000;
/// Opt-in file on the start partition (FAT path).
const FAT_PATH: &str = "ultar/usb4";
/// Look for the opt-in file this long after start (ms).
const OPTIN_WINDOW_MS: u64 = 60_000;

static DOMAINS: Mutex<Vec<Domain>> = Mutex::new(Vec::new());
static LAST_POLL: AtomicU64 = AtomicU64::new(0);
static OPTIN_DONE: AtomicBool = AtomicBool::new(false);
static PCIE: AtomicBool = AtomicBool::new(false);

/// BAR 0 of a host interface.
#[derive(Clone, Copy)]
pub(super) struct Mmio {
    base: u64,
    size: u64,
}

impl Mmio {
    fn ok(&self, off: u32, n: u64) -> bool {
        (off as u64) % n == 0 && off as u64 + n <= self.size
    }
}

impl Regs for Mmio {
    fn read32(&mut self, off: u32) -> u32 {
        if !self.ok(off, 4) {
            return u32::MAX;
        }
        // SAFETY: aligned offset inside BAR 0 of the host interface, which the PCI scan
        // identity-mapped as device memory; a volatile load is the access the device expects.
        unsafe { core::ptr::read_volatile((self.base + off as u64) as *const u32) }
    }

    fn write32(&mut self, off: u32, v: u32) {
        if self.ok(off, 4) {
            // SAFETY: as in `read32`; a store into the device's own register block.
            unsafe { core::ptr::write_volatile((self.base + off as u64) as *mut u32, v) }
        }
    }
}

/// DMA memory from `mem::alloc_pages` (identity-mapped, physical address = pointer).
pub(super) struct Pages {
    addr: u64,
    len: usize,
}

impl Dma for Pages {
    fn phys(&self) -> u64 {
        self.addr
    }

    fn size(&self) -> usize {
        self.len
    }

    fn read(&mut self, off: usize, out: &mut [u8]) {
        let n = out.len().min(self.len.saturating_sub(off));
        for (i, b) in out.iter_mut().take(n).enumerate() {
            // SAFETY: inside the pages this ring owns; the device writes them, so volatile.
            *b = unsafe { core::ptr::read_volatile((self.addr as usize + off + i) as *const u8) };
        }
    }

    fn write(&mut self, off: usize, data: &[u8]) {
        let n = data.len().min(self.len.saturating_sub(off));
        for (i, b) in data.iter().take(n).enumerate() {
            // SAFETY: inside the pages this ring owns.
            unsafe { core::ptr::write_volatile((self.addr as usize + off + i) as *mut u8, *b) };
        }
    }
}

fn pages(bytes: usize) -> Option<Pages> {
    let n = bytes.div_ceil(4096);
    crate::mem::alloc_pages(n).map(|addr| Pages {
        addr,
        len: n * 4096,
    })
}

/// Kernel time for the control channel.
pub(super) struct KClock;

impl Clock for KClock {
    fn now_us(&mut self) -> u64 {
        crate::arch::uptime_ns() / 1000
    }

    fn delay_us(&mut self, us: u32) {
        crate::arch::sleep_us(us as u64);
    }
}

pub(super) type KChan = Chan<Link<Mmio, Pages>, KClock>;

/// One host interface (one USB4 domain).
pub(super) struct Domain {
    pub(super) pci: PciDev,
    pub(super) model: &'static str,
    integrated: bool,
    mmio: Mmio,
    pub(super) rings: u16,
    pub(super) run: Option<(KChan, Cm)>,
    pub(super) error: Option<String>,
}

/// Runs `f` with the domains (locked).
pub(super) fn with_domains<R>(f: impl FnOnce(&mut Vec<Domain>) -> R) -> R {
    f(&mut DOMAINS.lock())
}

/// PCIe tunnels on or off (also for domains that run already).
pub fn set_pcie(on: bool) {
    PCIE.store(on, Ordering::Relaxed);
    for dom in DOMAINS.lock().iter_mut() {
        if let Some((chan, cm)) = dom.run.as_mut() {
            cm.set_pcie(chan, on);
        }
    }
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "usb4"
    }

    fn matches(&self, d: &PciDev) -> bool {
        let class = (d.class as u32) << 16 | (d.subclass as u32) << 8 | d.prog_if as u32;
        ident::matches(d.vendor, d.device, class)
    }

    fn probe(&self, d: &PciDev) -> Result<()> {
        let bar = d.bars[0]
            .filter(|b| !b.io && b.addr != 0 && b.size >= 0x4_0000)
            .ok_or("BAR0 (256 KiB) missing")?;
        let (model, integrated) = match ident::lookup(d.vendor, d.device) {
            Some(m) => (m.name, m.integrated),
            None => ("USB4 host interface", false),
        };
        let mut mmio = Mmio {
            base: bar.addr,
            size: bar.size,
        };
        let memory_on = d.r32(0x04) & 0x2 != 0;
        let rings = if memory_on {
            nhi::ring_count(mmio.read32(nhi::CAPS))
        } else {
            0
        };
        let fw = if integrated {
            d.r32x(ident::FW_READY_REG).map_or(0, |v| v >> 31)
        } else {
            1
        };
        kprintln!(
            "[usb4] {} {model}: {rings} rings, firmware ready {fw}",
            d.id()
        );
        DOMAINS.lock().push(Domain {
            pci: d.clone(),
            model,
            integrated,
            mmio,
            rings,
            run: None,
            error: None,
        });
        Ok(())
    }
}

/// Integrated host interfaces: power on until the firmware reports ready (at most 350 ms).
fn firmware_ready(d: &PciDev) -> core::result::Result<(), &'static str> {
    let ready = || {
        d.r32x(ident::FW_READY_REG)
            .is_some_and(|v| v & ident::FW_READY != 0)
    };
    if ready() {
        return Ok(());
    }
    let v = d
        .r32x(ident::FORCE_POWER_REG)
        .ok_or("no extended configuration space")?;
    d.w32x(
        ident::FORCE_POWER_REG,
        (v & 0x00ff_ffff) | ident::FORCE_POWER | ident::DMA_DELAY,
    );
    for _ in 0..35 {
        crate::arch::sleep_us(10_000);
        if ready() {
            return Ok(());
        }
    }
    Err("firmware not ready after force power")
}

/// A short sequence of reads before the manager starts, each with its result (diagnosis of the
/// control channel on new hardware).
fn probe_reads(id: &str, chan: &mut KChan) {
    use ultar_usb4::chan::Cfg;
    use ultar_usb4::ctl::Space;
    chan.set_timeout(100_000);
    let reads: [(Space, u8, u16, usize); 7] = [
        (Space::Router, 0, 0, 1),
        (Space::Router, 0, 1, 1),
        (Space::Router, 0, 0, 5),
        (Space::Adapter, 7, 0, 1),
        (Space::Adapter, 1, 0, 1),
        (Space::Adapter, 1, 0, 6),
        (Space::Path, 1, 2, 2),
    ];
    for (sp, port, off, n) in reads {
        let r = chan.read(ultar_usb4::Route::HOST, sp, port, off, n);
        let tx = chan.t.regs.read32(nhi::TX_RING_BASE + 8);
        let rx = chan.t.regs.read32(nhi::RX_RING_BASE + 8);
        kprintln!(
            "[usb4] {id}: read {sp:?} {port}:{off}+{n} -> {r:x?} (tx {tx:#010x} rx {rx:#010x})"
        );
    }
    chan.set_timeout(ultar_usb4::chan::TIMEOUT_US);
}

/// Ring indices as the hardware sees them, the last receive descriptor and the last frame.
fn diagnosis(chan: &mut KChan) -> String {
    let tx = chan.t.regs.read32(nhi::TX_RING_BASE + 8);
    let rx = chan.t.regs.read32(nhi::RX_RING_BASE + 8);
    let d = chan.t.last_rx();
    let mut s = format!(
        "tx {tx:#010x} rx {rx:#010x}; last rx desc len {} sof {} eof {} flags {:#x}; broken {}",
        d.len, d.sof, d.eof, d.flags, chan.broken
    );
    if let Some((f, r)) = &chan.last {
        s += &format!("; last frame pdf {:?} {:?}:", f.pdf, r);
        for b in f.bytes.iter().take(32) {
            s += &format!(" {b:02x}");
        }
    }
    s
}

fn start_domain(dom: &mut Domain) -> core::result::Result<(), String> {
    if dom.run.is_some() {
        return Ok(());
    }
    dom.pci.enable();
    if dom.integrated {
        firmware_ready(&dom.pci)?;
    }
    let bytes = nhi::ring_bytes(RING_SIZE);
    let (tx, rx) = (
        pages(bytes).ok_or("no DMA memory")?,
        pages(bytes).ok_or("no DMA memory")?,
    );
    let mut link = Link::new(dom.mmio, RING_SIZE, tx, rx).map_err(|e| format!("{e}"))?;
    link.start();
    let mut chan = Chan::new(link, KClock);
    probe_reads(&dom.pci.id(), &mut chan);
    let policy = Policy {
        usb3: true,
        pcie: PCIE.load(Ordering::Relaxed),
        dp: true,
    };
    let mut cm = Cm::new(policy);
    if let Err(e) = cm.start(&mut chan) {
        let diag = diagnosis(&mut chan);
        chan.t.stop();
        return Err(format!("host router: {e} ({diag})"));
    }
    for l in &cm.log {
        kprintln!("[usb4] {}: {l}", dom.pci.id());
    }
    dom.run = Some((chan, cm));
    Ok(())
}

/// Starts every domain; returns one line per domain.
pub fn start() -> Vec<String> {
    let mut out = Vec::new();
    for dom in DOMAINS.lock().iter_mut() {
        let r = start_domain(dom);
        dom.error = r.as_ref().err().cloned();
        out.push(match r {
            Ok(()) => format!("{}: running", dom.pci.id()),
            Err(e) => format!("{}: {e}", dom.pci.id()),
        });
    }
    out
}

/// Stops every domain (tunnels down, rings off).
pub fn stop() {
    for dom in DOMAINS.lock().iter_mut() {
        if let Some((mut chan, mut cm)) = dom.run.take() {
            cm.stop(&mut chan);
            chan.t.stop();
        }
    }
}

/// Called from `devices::poll`: hot plug and the opt-in file.
pub fn poll() {
    let now = crate::arch::uptime_ns() / 1000;
    if now.saturating_sub(LAST_POLL.load(Ordering::Relaxed)) < POLL_EVERY_US {
        return;
    }
    LAST_POLL.store(now, Ordering::Relaxed);
    optin();
    let Some(mut doms) = DOMAINS.try_lock() else {
        return;
    };
    for dom in doms.iter_mut() {
        if let Some((chan, cm)) = dom.run.as_mut() {
            let seen = cm.log.len();
            cm.poll(chan);
            for l in cm.log.iter().skip(seen.min(cm.log.len())) {
                kprintln!("[usb4] {}: {l}", dom.pci.id());
            }
        }
    }
}

fn optin() {
    if OPTIN_DONE.load(Ordering::Relaxed) {
        return;
    }
    if crate::arch::uptime_ms() > OPTIN_WINDOW_MS {
        OPTIN_DONE.store(true, Ordering::Relaxed);
        return;
    }
    let Some(b) = crate::fs::fat_read_any(FAT_PATH) else {
        return;
    };
    OPTIN_DONE.store(true, Ordering::Relaxed);
    if b.split(|c| c.is_ascii_whitespace()).find(|w| !w.is_empty()) == Some(b"on") {
        for l in start() {
            kprintln!("[usb4] start (opt-in): {l}");
        }
    }
}
