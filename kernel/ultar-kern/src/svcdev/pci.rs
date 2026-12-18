//! `/dev/ultar/pci`: the device handle – one PCI device driven from a process instead of from
//! ring 0 (SECURITY-AUDIT V-07, ADR `docs/architecture/adr-treiber-benutzermodus.md`).
//!
//! The kernel keeps what a driver process must not do itself: enumeration, the IOMMU domain of the
//! device, the interrupt vectors and their remapping entries, the configuration space and the
//! teardown. A driver process gets exactly one device and through it only:
//!
//! * **register pages** – `mmap` of a memory BAR (offset `index << 40`), uncached, never executable;
//!   never an I/O window, never a BAR that is not page-aligned or smaller than a page (its page
//!   would hold another device's registers), never the pages of the MSI-X table or the pending bits
//!   (whoever writes them chooses where the device's messages go);
//! * **DMA buffers** – `UPCI_DMA_ALLOC` takes zeroed pages and enters them into the device's own
//!   IOMMU domain (`iommu::dma_alloc`); the call returns the device address, `mmap` at
//!   `DMA_TAG | address` maps them. The device reaches these buffers and nothing else;
//! * **interrupts** – `UPCI_IRQ` points MSI-X entries `0..n` (or the single MSI) at kernel vectors,
//!   or (`IRQ_LINE`, devices without MSI) watches the device's line interrupt (`pci/leitung.rs`);
//!   `read` returns the mask of entries that fired since the last `read` (8 bytes) and waits
//!   while there is none; `poll` reports `POLLIN`;
//! * **configuration space** – read freely (`UPCI_CFG_READ`); the only write is the command
//!   register's memory decode, bus mastering and INTx-off bits (`UPCI_CFG_WRITE`). BARs, MSI,
//!   MSI-X, power management and vendor fields stay the kernel's.
//!
//! Who may: the right `DEVICE_HANDLE` **and** the device's `vendor:device` in the caller's device
//! window (`prctl(PR_ULTAR_DEVICE_WINDOW)`, set once by `ultar-init` from the service file's key
//! `geraete`, then only narrowed). Which devices: only those the kernel leaves to user mode
//! (`drivers::USER_MODE`) – never one a kernel driver owns. Only with the device's DMA **and**
//! its interrupts isolated (VT-d domain and interrupt remapping on, fail-closed): without them a
//! DMA descriptor could reach any memory or any interrupt vector.
//!
//! One holder per device (`EBUSY`). The handle lives as long as the descriptor or any mapping of
//! it; when the last one goes (the process closed it, ended or crashed) the kernel switches the
//! device's bus mastering and messages off, frees its vectors, takes the DMA buffers out of the
//! domain (IOTLB flushed, fail-closed quarantine as `iommu::dma_free`) and lets the next driver
//! process (`ultar-init` restarts it) bind the device again.

use super::{EAGAIN, EBUSY, EFAULT, EINVAL, ENODEV, ENOMEM};
use crate::iommu::DmaDev;
use crate::isolation::rights::Rights;
use crate::pci::PciDev;
use crate::proc::{self, FdKind};
use crate::syscall::with;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use spin::Mutex;

/// Name below `/dev/`.
pub const NODE: &str = "ultar/pci";
/// The right that opens the node.
pub const RIGHT: Rights = Rights::DEVICE_HANDLE;

/// `ioctl`: bind the descriptor to the device `bus << 8 | dev << 3 | func` (segment 0).
pub const UPCI_BIND: u64 = 0x5550_4301;
/// `ioctl`: facts of the bound device into a 112-byte buffer (layout: [`info`]).
pub const UPCI_INFO: u64 = 0x5550_4302;
/// `ioctl`: read configuration space; argument `offset | width << 16` (width 1, 2 or 4, offset
/// aligned to it, below 4096 with ECAM and below 256 without); returns the value.
pub const UPCI_CFG_READ: u64 = 0x5550_4303;
/// `ioctl`: write the command register; argument `4 | 2 << 16 | value << 32`. Only bits 0 (port
/// decode, for a device with ports; the ports themselves only through `port.rs`), 1 (memory decode), 2 (bus mastering) and
/// 10 (INTx off) may differ from the current value.
pub const UPCI_CFG_WRITE: u64 = 0x5550_4304;
/// `ioctl`: `n` (1..=[`MAX_BUF_PAGES`]) zeroed pages of DMA memory; returns their device address.
pub const UPCI_DMA_ALLOC: u64 = 0x5550_4305;
/// `ioctl`: give a buffer back (argument: its device address); `EBUSY` while it is mapped.
pub const UPCI_DMA_FREE: u64 = 0x5550_4306;
/// `ioctl`: `n` (1..=[`MAX_VECTORS`]) message interrupts: MSI-X entries `0..n`, or MSI for `n = 1`.
/// With [`IRQ_MSI`] set (and `n = 1`) the single MSI even where the device has MSI-X: a driver that
/// serves a family with and without MSI-X runs one interrupt scheme on all of it.
pub const UPCI_IRQ: u64 = 0x5550_4307;
/// Flag in the argument of [`UPCI_IRQ`]: plain MSI.
pub const IRQ_MSI: u64 = 1 << 8;
/// Flag in the argument of [`UPCI_IRQ`] (with `n = 1`): the device's line interrupt (INTx), for a
/// device without MSI – entry 0 of the `read` mask. The line stays off at the device (command bit 10,
/// `UPCI_CFG_WRITE` cannot switch it on); the kernel watches its pending bit (`pci/leitung.rs`).
/// `EINVAL` for a device without a line or one that ignores bit 10 (before PCI 2.3).
pub const IRQ_LINE: u64 = 1 << 9;

/// `prctl` option: set or narrow the device window; argument `id0 | id1 << 32`, each id
/// `vendor << 16 | device`, 0 = empty slot.
pub const PR_ULTAR_DEVICE_WINDOW: u64 = 0x554c_520a;
/// `prctl` option: the window as `id0 | id1 << 32`; `ENODATA` without one.
pub const PR_ULTAR_DEVICE_WINDOW_GET: u64 = 0x554c_520b;

/// `mmap` offset bit of a DMA buffer (below it: BAR index `<< 40` and the offset in the BAR).
pub const DMA_TAG: u64 = 1 << 46;
/// Largest single buffer (1 MiB) and the most pages one handle holds (16 MiB).
pub const MAX_BUF_PAGES: u64 = 256;
const MAX_HANDLE_PAGES: u64 = 4096;
/// Most message vectors of one handle (bits of the `read` mask).
pub const MAX_VECTORS: usize = 8;
/// Most handles bound at the same time.
const SLOTS: usize = 16;

const EPERM: i64 = 1;
const EACCES: i64 = 13;

mod bar;
mod leitung;
mod port;
pub mod block;
mod text;
pub use block::probe as block_probe;
pub use text::text;
mod netz;
use bar::{bar_mappable, clear_of_msix, info, msix_layout};
mod reset;
pub mod anzeige;
pub mod hci;
pub mod kamera;
pub mod ton;
pub use leitung::poll as poll_lines;
mod window;
pub use window::{get_window, set_window, DeviceWindow};

// ------------------------------------------------------------------ interrupts

/// Per pool vector (index = vector − first pool vector): `0` or `(slot + 1) << 8 | entry`.
static VECTOR_OWNER: [AtomicU16; crate::msi::POOL_LEN] = [const { AtomicU16::new(0) }; crate::msi::POOL_LEN];
/// Per slot: the entries that fired since the holder's last `read`.
static PENDING: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
/// Interrupts delivered per slot since the bind (`/proc/ultar/pci-griffe`).
static FIRED: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
/// Slots in use.
static SLOT_USED: Mutex<[bool; SLOTS]> = Mutex::new([false; SLOTS]);

/// The wait key of slot `slot`.
fn key(slot: usize) -> crate::waitkey::Key {
    crate::waitkey::Key::of_id(0x5043_4900 + slot as u64)
}

/// Interrupt handler of every vector given to a handle: note the entry, wake the reader. Only
/// atomics – no lock, no allocation.
fn fired(vector: u8) {
    let Some(i) = crate::msi::pool_index(vector) else { return };
    let owner = VECTOR_OWNER[i].load(Ordering::Acquire);
    if owner == 0 {
        return;
    }
    report(((owner >> 8) as usize) - 1, owner & 0xff);
}

/// Entry `entry` of slot `slot` fired: note it, wake the reader. Only atomics.
fn report(slot: usize, entry: u16) {
    PENDING[slot].fetch_or(1 << entry, Ordering::AcqRel);
    FIRED[slot].fetch_add(1, Ordering::Relaxed);
    key(slot).changed(crate::kernspeed::Src::Geraet);
}

// ------------------------------------------------------------------ the handle

/// A DMA buffer of a handle; dropping it takes it out of the device's domain (`iommu::dma_free`).
pub struct DmaBuf {
    addr: u64,
    pages: u64,
}

impl Drop for DmaBuf {
    fn drop(&mut self) {
        crate::iommu::dma_free(self.addr, self.pages as usize);
    }
}

/// Mutable state of a bound device.
#[derive(Default)]
struct Inner {
    bufs: Vec<Arc<DmaBuf>>,
    pages: u64,
    vectors: Vec<u8>,
    /// The line interrupt is in use (`IRQ_LINE`).
    line: bool,
}

impl Inner {
    /// Whether `UPCI_IRQ` set up interrupts of either kind.
    fn interrupts(&self) -> bool {
        self.line || !self.vectors.is_empty()
    }
}

/// A bound device. Lives while the descriptor or a mapping of it lives; its `Drop` is the
/// teardown.
pub struct Bound {
    dev: PciDev,
    slot: usize,
    inner: Mutex<Inner>,
}

impl Bound {
    fn dma(&self) -> DmaDev {
        DmaDev::of(&self.dev)
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        let d = &self.dev;
        // 1. the device stops: no DMA, no messages (before any buffer leaves the domain)
        let cmd = d.r32(0x04) & 0xffff;
        d.w32(0x04, cmd & !(1 << 2));
        reset::messages_off(d);
        // 1b. SA-3 N-05: a function-level reset where the device offers it – nothing the process left in
        // the device (queues, firmware state, half-done DMA) survives into the next binding or a kernel
        // driver; then bus master stays off as reset leaves it
        let flr = reset::function_level_reset(d);
        // 2. its vectors
        let inner = core::mem::take(&mut *self.inner.lock());
        for &v in &inner.vectors {
            if let Some(i) = crate::msi::pool_index(v) {
                VECTOR_OWNER[i].store(0, Ordering::Release);
            }
            release_vector(v);
        }
        leitung::off(self.slot);
        netz::detach(self.slot);
        ton::detach(self.slot);
        kamera::detach(self.slot);
        hci::detach(self.slot);
        anzeige::detach(self.slot);
        block::detach(self.slot);
        PENDING[self.slot].store(0, Ordering::Release);
        // 3. the buffers leave the domain (no mapping holds them any more: each holds this handle)
        let pages = inner.pages;
        drop(inner);
        SLOT_USED.lock()[self.slot] = false;
        HELD.lock().retain(|b| *b != (d.bus, d.dev, d.func));
        crate::kprintln!("[pci-griff] {} freigegeben: bus-master aus, meldungen aus, {}, {} dma-seiten zurueck", d.id(), if flr { "flr" } else { "ohne flr (geraet kann es nicht)" }, pages);
        key(self.slot).changed(crate::kernspeed::Src::Geraet);
    }
}

/// Devices bound to a handle now (bus, device, function).
static HELD: Mutex<Vec<(u8, u8, u8)>> = Mutex::new(Vec::new());

/// An open node: unbound until `UPCI_BIND`.
pub struct PciFd {
    bound: Mutex<Option<Arc<Bound>>>,
}

/// What a mapping of a handle shows.
pub enum Region {
    /// Register pages of a BAR (uncached): physical start, pages.
    Bar(u64, u64),
    /// A DMA buffer (write-back): the buffer, first page index in it.
    Dma(Arc<DmaBuf>, u64),
}

/// One mapping of a handle: keeps the device bound until it goes.
pub struct Mapping {
    _holder: Arc<Bound>,
    region: Region,
}

impl Mapping {
    /// Physical pages of the first `len` bytes.
    pub fn frames(&self, len: u64) -> Option<Vec<u64>> {
        let (base, pages) = match &self.region {
            Region::Bar(base, pages) => (*base, *pages),
            Region::Dma(b, first) => (b.addr + first * 4096, b.pages - first),
        };
        let n = (len / 4096).min(pages);
        let mut out = Vec::new();
        if !crate::mem::try_reserve(&mut out, n as usize) {
            return None;
        }
        out.extend((0..n).map(|i| base + i * 4096));
        Some(out)
    }

    /// Whether the pages are device registers (mapped uncached).
    pub fn uncached(&self) -> bool {
        matches!(self.region, Region::Bar(..))
    }
}

/// Open the node (the caller holds the right).
pub fn open() -> Result<FdKind, i64> {
    Ok(FdKind::Pci(Arc::new(PciFd { bound: Mutex::new(None) })))
}

/// The node behind descriptor `fd` and whether it is non-blocking.
/// Gives a vector of a handle back to the pool; the next owner's handler is not known to be safe
/// during a wait.
fn release_vector(v: u8) {
    crate::irqwait::unmark_safe(v);
    crate::msi::free(v);
}

/// Whether `fd` of the running process is a device handle.
pub fn is_handle(fd: u64) -> bool {
    handle(fd).is_some()
}

fn handle(fd: u64) -> Option<(Arc<PciFd>, bool)> {
    with(|p| match p.fd(fd) {
        Some(d) => match &d.kind {
            FdKind::Pci(h) => Some((h.clone(), d.flags & 0x800 != 0)),
            _ => None,
        },
        None => None,
    })
    .flatten()
}

fn bound(h: &PciFd) -> Result<Arc<Bound>, i64> {
    h.bound.lock().clone().ok_or(-EINVAL)
}

/// Whether `d` is left to a driver process (the kernel binds no driver to it).
fn user_mode(d: &PciDev) -> bool {
    crate::driver::DEVICES.lock().iter().any(|b| b.dev.bus == d.bus && b.dev.dev == d.dev && b.dev.func == d.func && b.driver == Some(crate::drivers::USER_MODE_NAME) && !b.disabled)
}

fn bind(h: &PciFd, bdf: u64) -> i64 {
    if bdf > 0xffff {
        return -EINVAL;
    }
    let (bus, dev, func) = ((bdf >> 8) as u8, (bdf >> 3 & 0x1f) as u8, (bdf & 7) as u8);
    let Some(d) = crate::driver::DEVICES.lock().iter().find(|b| b.dev.bus == bus && b.dev.dev == dev && b.dev.func == func).map(|b| b.dev.clone()) else {
        return -ENODEV;
    };
    if !with(|p| p.g.iso.devices.is_some_and(|w| w.allows(&d))).unwrap_or(false) {
        return -EACCES;
    }
    if !user_mode(&d) {
        // a kernel driver owns it (or nobody may): never handed out
        return -EPERM;
    }
    // fail-closed: DMA in its own domain and interrupts through the remapping table, or nothing
    if !crate::iommu::isolates(DmaDev::of(&d)) || !crate::iommu::ir::active() {
        crate::kprintln!("[pci-griff] {} abgelehnt: dma oder unterbrechungen nicht abgeschottet", d.id());
        return -EPERM;
    }
    // (before any lock of this module: a teardown may run under the process table's lock)
    let tgid = with(|p| p.tgid).unwrap_or(0);
    let mut slot_lock = h.bound.lock();
    if slot_lock.is_some() {
        return -EBUSY;
    }
    {
        let mut held = HELD.lock();
        if held.contains(&(bus, dev, func)) {
            return -EBUSY;
        }
        let Some(slot) = ({
            let mut used = SLOT_USED.lock();
            let s = used.iter().position(|u| !u);
            if let Some(s) = s {
                used[s] = true;
            }
            s
        }) else {
            return -EBUSY;
        };
        held.push((bus, dev, func));
        PENDING[slot].store(0, Ordering::Release);
        FIRED[slot].store(0, Ordering::Relaxed);
        // bus mastering stays off until the driver asks for it
        let cmd = d.r32(0x04) & 0xffff;
        d.w32(0x04, cmd & !(1 << 2));
        crate::kprintln!("[pci-griff] {} -> prozess {tgid} (slot {slot})", d.id());
        *slot_lock = Some(Arc::new(Bound { dev: d, slot, inner: Mutex::new(Inner::default()) }));
    }
    0
}

/// `mmap` of a handle at offset `off`, `len` bytes.
pub fn mmap_region(h: &PciFd, off: u64, len: u64) -> Result<Mapping, i64> {
    let b = bound(h)?;
    let pages = len.div_ceil(4096).max(1);
    if off & DMA_TAG != 0 {
        let addr = off & !DMA_TAG;
        let inner = b.inner.lock();
        let buf = inner.bufs.iter().find(|x| x.addr <= addr && addr < x.addr + x.pages * 4096).ok_or(-EINVAL)?.clone();
        let first = (addr - buf.addr) / 4096;
        if first + pages > buf.pages {
            return Err(-EINVAL);
        }
        drop(inner);
        return Ok(Mapping { _holder: b, region: Region::Dma(buf, first) });
    }
    let i = (off >> 40) as usize;
    let (base, n) = bar_mappable(&b.dev, i)?;
    let first = (off & ((1 << 40) - 1)) / 4096;
    if first + pages > n {
        return Err(-EINVAL);
    }
    if !clear_of_msix(&b.dev, i, first, pages) {
        return Err(-EACCES);
    }
    Ok(Mapping { _holder: b, region: Region::Bar(base + first * 4096, pages) })
}

fn cfg_read(b: &Bound, arg: u64) -> i64 {
    let (off, width) = ((arg & 0xffff) as u16, (arg >> 16 & 0xff) as u16);
    let limit = if crate::pci::ecam_available() { 4096 } else { 256 };
    if !matches!(width, 1 | 2 | 4) || off % width != 0 || off + width > limit {
        return -EINVAL;
    }
    let word = if off < 256 { Some(b.dev.r32(off as u8 & 0xfc)) } else { b.dev.r32x(off & !3) };
    let Some(word) = word else { return -EINVAL };
    let shift = (off & 3) * 8;
    let mask = if width == 4 { u32::MAX } else { (1u32 << (width * 8)) - 1 };
    ((word >> shift) & mask) as i64
}

/// Bits of the command register a driver process may change.
const CMD_ALLOWED: u32 = 1 << 0 | 1 << 1 | 1 << 2 | 1 << 10;

fn cfg_write(b: &Bound, arg: u64) -> i64 {
    if arg & 0xffff_ffff != (4 | 2 << 16) {
        return -EPERM;
    }
    let want = (arg >> 32) as u32 & 0xffff;
    let cmd = b.dev.r32(0x04) & 0xffff;
    if (want ^ cmd) & !CMD_ALLOWED != 0 {
        return -EPERM;
    }
    // port decoding only for a device with ports (they stay reachable only through `port.rs`)
    if (want ^ cmd) & 1 != 0 && !port::any(b) {
        return -EPERM;
    }
    // a line the kernel watches stays off at the device: switched on it would assert an IOAPIC pin
    if leitung::used(b.slot) && want & leitung::INTX_OFF == 0 {
        return -EPERM;
    }
    // the upper half is the status register (write 1 to clear): zeroes there
    b.dev.w32(0x04, want);
    0
}

fn dma_alloc(b: &Bound, n: u64) -> i64 {
    if n == 0 || n > MAX_BUF_PAGES {
        return -EINVAL;
    }
    let mut inner = b.inner.lock();
    if inner.pages + n > MAX_HANDLE_PAGES || !crate::mem::try_reserve(&mut inner.bufs, 1) {
        return -ENOMEM;
    }
    let Some(addr) = crate::iommu::dma_alloc(b.dma(), n as usize) else { return -ENOMEM };
    inner.bufs.push(Arc::new(DmaBuf { addr, pages: n }));
    inner.pages += n;
    addr as i64
}

fn dma_free(b: &Bound, addr: u64) -> i64 {
    let mut inner = b.inner.lock();
    let Some(i) = inner.bufs.iter().position(|x| x.addr == addr) else { return -EINVAL };
    // a mapping still holds it: the process could still reach pages the device keeps using
    if Arc::strong_count(&inner.bufs[i]) > 1 {
        return -EBUSY;
    }
    let buf = inner.bufs.swap_remove(i);
    inner.pages -= buf.pages;
    drop(inner);
    drop(buf);
    0
}

/// `UPCI_IRQ` with [`IRQ_LINE`]: the line interrupt of a device without MSI.
fn irq_line(b: &Bound) -> i64 {
    let mut inner = b.inner.lock();
    if inner.interrupts() {
        return -EBUSY;
    }
    if !leitung::usable(&b.dev) {
        return -EINVAL;
    }
    inner.line = true;
    leitung::on(b.slot, &b.dev);
    1
}

fn irq(b: &Bound, arg: u64) -> i64 {
    if arg == 1 | IRQ_LINE {
        return irq_line(b);
    }
    let (n, msi) = ((arg & !IRQ_MSI) as usize, arg & IRQ_MSI != 0);
    if n == 0 || n > MAX_VECTORS || msi && n != 1 {
        return -EINVAL;
    }
    let mut inner = b.inner.lock();
    if inner.interrupts() {
        return -EBUSY;
    }
    let msix = msix_layout(&b.dev).filter(|m| m.entries as usize >= n && !msi);
    if msix.is_none() && (n != 1 || !b.dev.caps().iter().any(|c| c.1 == 0x05)) {
        return -EINVAL;
    }
    let mut vectors = Vec::new();
    for _ in 0..n {
        match crate::msi::alloc(fired) {
            Some(v) => {
                // only atomics (`fired`): may run while a core waits in the kernel, also for this
                // very driver (`proc::lend`)
                crate::irqwait::mark_safe(v);
                vectors.push(v)
            }
            None => {
                vectors.iter().for_each(|&v| release_vector(v));
                return -EBUSY;
            }
        }
    }
    for (entry, &v) in vectors.iter().enumerate() {
        if let Some(i) = crate::msi::pool_index(v) {
            VECTOR_OWNER[i].store(((b.slot as u16 + 1) << 8) | entry as u16, Ordering::Release);
        }
    }
    let apic = crate::apic::id();
    let r = if msix.is_some() {
        let entries: Vec<crate::msi::MsixEntry> = vectors.iter().enumerate().map(|(i, &vector)| crate::msi::MsixEntry { index: i as u16, vector }).collect();
        crate::msi::program_msix(&b.dev, &entries, apic)
    } else {
        crate::msi::program_msi(&b.dev, vectors[0], apic)
    };
    if let Err(e) = r {
        crate::kprintln!("[pci-griff] {}: unterbrechungen nicht eingerichtet: {e}", b.dev.id());
        for &v in &vectors {
            if let Some(i) = crate::msi::pool_index(v) {
                VECTOR_OWNER[i].store(0, Ordering::Release);
            }
            release_vector(v);
        }
        return -EINVAL;
    }
    inner.vectors = vectors;
    n as i64
}

/// `ioctl` on a node; `None` if `fd` is not one.
pub fn sys_ioctl(fd: u64, req: u64, arg: u64) -> Option<i64> {
    let (h, _) = handle(fd)?;
    if req == UPCI_BIND {
        return Some(bind(&h, arg));
    }
    let b = match bound(&h) {
        Ok(b) => b,
        Err(e) => return Some(e),
    };
    Some(match req {
        UPCI_INFO => {
            let v = info(&b);
            if with(|p| proc::write_user(p.space(), arg, &v)).unwrap_or(false) {
                0
            } else {
                -EFAULT
            }
        }
        UPCI_CFG_READ => cfg_read(&b, arg),
        UPCI_CFG_WRITE => cfg_write(&b, arg),
        UPCI_DMA_ALLOC => dma_alloc(&b, arg),
        UPCI_DMA_FREE => dma_free(&b, arg),
        UPCI_IRQ => irq(&b, arg),
        _ => ton::ioctl(&b, req, arg).or_else(|| kamera::ioctl(&b, req, arg)).or_else(|| hci::ioctl(&b, req, arg)).or_else(|| anzeige::ioctl(&b, req, arg)).or_else(|| block::ioctl(&b, req, arg)).or_else(|| port::ioctl(&b, req, arg)).unwrap_or_else(|| netz::ioctl(&b, req, arg)),
    })
}

/// What a `read` on the node needs from the system call.
pub enum Io {
    /// Done: the result.
    Val(i64),
    /// Nothing fired yet: wait for the key seen before looking.
    Block(crate::waitkey::Seen),
}

/// `read` on a node (8 bytes: the mask of entries that fired); `None` if `fd` is not one.
pub fn sys_read(fd: u64, buf: u64, n: u64) -> Option<Io> {
    let (h, nonblock) = handle(fd)?;
    let b = match bound(&h) {
        Ok(b) => b,
        Err(e) => return Some(Io::Val(e)),
    };
    if n < 8 || !b.inner.lock().interrupts() && !block::holds(&b) {
        return Some(Io::Val(-EINVAL));
    }
    // the holder looks again: its line too (it took the last cause from its device)
    leitung::rearm(b.slot);
    // the key before the look: an interrupt between the look and the wait moves it
    let seen = key(b.slot).seen();
    let mask = PENDING[b.slot].swap(0, Ordering::AcqRel);
    if mask == 0 {
        return Some(if nonblock { Io::Val(-EAGAIN) } else { Io::Block(seen) });
    }
    if !with(|p| proc::write_user(p.space(), buf, &mask.to_le_bytes())).unwrap_or(false) {
        PENDING[b.slot].fetch_or(mask, Ordering::AcqRel);
        return Some(Io::Val(-EFAULT));
    }
    Some(Io::Val(8))
}

/// Whether a `read` would not wait (`poll`).
pub fn ready(h: &PciFd) -> bool {
    h.bound.lock().as_ref().is_some_and(|b| PENDING[b.slot].load(Ordering::Acquire) != 0)
}

/// The wait key of an open node (unbound: none).
pub fn wait_key(h: &PciFd) -> Option<crate::waitkey::Key> {
    h.bound.lock().as_ref().map(|b| key(b.slot))
}
