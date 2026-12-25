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
//! `ultar/usb4` with the word `on`. A PCIe tunnel (DMA access for the device) is built only for a device a person
//! said yes to (`usb4_consent.rs`). Plan and state: `docs/archiv/integration/usb4.md`.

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
use ultar_usb4::consent::Access;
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
/// Look for the opt-in file at most this often (ms), and for this long after the start.
const OPTIN_EVERY_MS: u64 = 500;
const OPTIN_WINDOW_MS: u64 = 60_000;

static DOMAINS: Mutex<Vec<Domain>> = Mutex::new(Vec::new());
static LAST_POLL: AtomicU64 = AtomicU64::new(0);
static OPTIN_DONE: AtomicBool = AtomicBool::new(false);
static NEXT_OPTIN: AtomicU64 = AtomicU64::new(0);
/// Domains are to run ([`start`], [`stop`]): one that is bound later starts at once.
static WANTED: AtomicBool = AtomicBool::new(false);

/// BAR 0 of a host interface.
#[derive(Clone, Copy)]
pub(super) struct Mmio {
    base: u64,
    size: u64,
}

impl Mmio {
    fn ok(&self, off: u32, n: u64) -> bool {
        (off as u64).is_multiple_of(n) && off as u64 + n <= self.size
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

/// DMA memory of one host interface from `iommu::dma_alloc` (identity-mapped, physical address =
/// pointer): only in the domain of that host interface. Given back when the ring goes (after
/// `stop`), out of the domain first.
pub(super) struct Pages {
    addr: u64,
    len: usize,
}

impl Drop for Pages {
    fn drop(&mut self) {
        crate::iommu::dma_free(self.addr, self.len / 4096);
    }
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

fn pages(dev: crate::iommu::DmaDev, bytes: usize) -> Option<Pages> {
    let n = bytes.div_ceil(4096).max(1);
    crate::iommu::dma_alloc(dev, n).map(|addr| Pages {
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
    /// Which of the processor's host interfaces it is (`None`: one that is not in the processor).
    pub(super) number: Option<u8>,
    mmio: Mmio,
    pub(super) rings: u16,
    pub(super) run: Option<(KChan, Cm)>,
    pub(super) error: Option<String>,
}

/// Runs `f` with the domains (locked).
pub(super) fn with_domains<R>(f: impl FnOnce(&mut Vec<Domain>) -> R) -> R {
    f(&mut DOMAINS.lock())
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "usb4"
    }

    fn matches(&self, d: &PciDev) -> bool {
        let class = (d.class as u32) << 16 | (d.subclass as u32) << 8 | d.prog_if as u32;
        ident::matches(d.vendor, d.device, class)
    }

    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }

    /// Teardown: the tunnels go (what hangs behind a PCIe tunnel leaves like something pulled out), then the rings.
    fn remove(&self, d: &PciDev) -> Result<()> {
        let mut doms = DOMAINS.lock();
        let Some(i) = doms.iter().position(|x| x.pci.id() == d.id()) else {
            return Ok(());
        };
        let dom = doms.remove(i);
        drop(doms);
        if dom.run.is_some_and(|r| !end(r)) {
            return Err(String::from("the rings of the host interface stay on"));
        }
        Ok(())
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
        let mut dom = Domain {
            pci: d.clone(),
            model,
            integrated,
            number: ident::lookup(d.vendor, d.device).map(|m| m.number),
            mmio,
            rings,
            run: None,
            error: None,
        };
        if WANTED.load(Ordering::Relaxed) {
            dom.error = start_domain(&mut dom).err();
        }
        DOMAINS.lock().push(dom);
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
    let dma = crate::iommu::DmaDev::of(&dom.pci);
    let (tx, rx) = (
        pages(dma, bytes).ok_or("no DMA memory")?,
        pages(dma, bytes).ok_or("no DMA memory")?,
    );
    let mut link = Link::new(dom.mmio, RING_SIZE, tx, rx).map_err(|e| format!("{e}"))?;
    link.start();
    let mut chan = Chan::new(link, KClock);
    let policy = Policy {
        usb3: true,
        pcie: Access::Asked,
        dp: true,
    };
    let mut cm = Cm::new(policy);
    super::usb4_consent::give(&mut cm);
    if let Err(e) = cm.start(&mut chan) {
        let diag = diagnosis(&mut chan);
        end((chan, cm));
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
    WANTED.store(true, Ordering::Relaxed);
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
    WANTED.store(false, Ordering::Relaxed);
    for dom in DOMAINS.lock().iter_mut() {
        if dom.run.take().is_some_and(|r| !end(r)) {
            kprintln!("[usb4] {}: rings not confirmed off, their memory stays", dom.pci.id());
        }
    }
}

/// Takes a running domain down. `true`: its interface confirmed that the rings are off, their memory went back; else the
/// memory stays where the interface may still reach it.
fn end((mut chan, mut cm): (KChan, Cm)) -> bool {
    let off = cm.shut_down(&mut chan);
    if !off {
        core::mem::forget(chan);
    }
    off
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
    super::usb4_consent::poll(&mut doms);
}

/// Starts the domains when the start partition says so. The look reads two folders from the disk, and it runs in the
/// timer interrupt of the first processor and in every call on a socket: only now and then, and never behind somebody
/// who has a file or a disk. Until 25.12.2026 it came every 20 ms for the first minute, on every machine: keys, pointer
/// and network stood still for each piece of a large file that was loaded meanwhile.
fn optin() {
    let now = crate::arch::uptime_ms();
    if OPTIN_DONE.load(Ordering::Relaxed) || now < NEXT_OPTIN.load(Ordering::Relaxed) {
        return;
    }
    NEXT_OPTIN.store(now + OPTIN_EVERY_MS, Ordering::Relaxed);
    if !crate::fs::at_rest() {
        return;
    }
    let found = crate::fs::fat_read_any(FAT_PATH);
    if found.is_none() && now <= OPTIN_WINDOW_MS {
        return;
    }
    OPTIN_DONE.store(true, Ordering::Relaxed);
    if found.unwrap_or_default().split(|c| c.is_ascii_whitespace()).find(|w| !w.is_empty()) == Some(b"on") {
        for l in start() {
            kprintln!("[usb4] start (opt-in): {l}");
        }
    }
}
