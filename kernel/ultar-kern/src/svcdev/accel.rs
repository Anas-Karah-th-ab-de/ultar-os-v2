//! `/dev/accel/accel0`: the NPU for programs, with the requests of the Linux `ivpu` driver, so
//! that Intel's user-space NPU driver (Level Zero, under OpenVINO) can talk to it unchanged
//! (stage N3 of `docs/archiv/integration/intel-npu.md`). The request logic is `ultar_intel_npu::uapi`;
//! this module is the file: it moves request structures between the program and that logic,
//! gives buffers their memory, and keeps what each open owns (a job context, its buffers) -
//! ended when the last descriptor closes.
//!
//! The NPU is powered with the first job and powered down again when idle; buffers and
//! contexts survive that. A waiting thread sleeps until the NPU's interrupt (or, without one,
//! the next fast timer step) and asks again.
//!
//! Gate: `RAW_DEVICE` or the narrow right `COMPUTE` (mod.rs `opens`), default deny.

use super::dri::RETRY;
use super::{EFAULT, ENODEV, ENOTTY};
use crate::drivers::intel_npu::hw::KMem;
use crate::drivers::intel_npu::run::{self, Npu};
use crate::isolation::rights::Rights;
use crate::memfd::MemObj;
use crate::proc::{self, FdKind};
use crate::syscall::with;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;
use ultar_intel_npu::ctx::Kind;
use ultar_intel_npu::uapi::file::File;
use ultar_intel_npu::uapi::{self, Engine, Errno, Facts};

/// Name of the node below `/dev/`.
pub const NODE: &str = "accel/accel0";
/// The right that opens the node (besides `COMPUTE`).
pub const RIGHT: Rights = Rights::RAW_DEVICE;
/// A wait counts as "now" for this long (keeps the fast timer between two polls).
const WAIT_FRESH_NS: u64 = 20_000_000;

pub(super) static UNIQUE: AtomicU64 = AtomicU64::new(0);
/// The programs' buffers the NPU may reach, per context and NPU address: the runs of memory pages
/// entered into its IOMMU domain (`hw::map_foreign`), taken out again when the NPU lets go of the
/// buffer or the context ends.
/// With a driver process (`svcdev/pci/npu.rs`) the domain is that of the device its handle holds.
pub(super) static FOREIGN: Mutex<alloc::collections::BTreeMap<(u32, u64), Entered>> = Mutex::new(alloc::collections::BTreeMap::new());

/// A buffer's runs in the NPU's domain: of the kernel driver (`None`) or of the process' device.
pub(super) type Entered = (Option<crate::iommu::DmaDev>, Vec<(u64, u64)>);

/// Takes runs entered for the NPU out of its domain again; `false`: not confirmed (DMA off).
pub(super) fn leave(entered: &Entered) -> bool {
    match entered.0 {
        None => crate::drivers::intel_npu::hw::unmap_foreign(&entered.1),
        Some(dev) => crate::iommu::dma_unmap(dev, &entered.1).is_ok(),
    }
}

/// Takes the buffers of context `ssid` (all, or the one at `va`) out of the NPU's domain.
pub(super) fn forget(ssid: u32, va: Option<u64>) {
    let gone: Vec<Entered> = {
        let mut map = FOREIGN.lock();
        let keys: Vec<(u32, u64)> = map.keys().filter(|k| k.0 == ssid && va.is_none_or(|v| k.1 == v)).copied().collect();
        keys.iter().filter_map(|k| map.remove(k)).collect()
    };
    for e in gone {
        if !leave(&e) {
            crate::kprintln!("[intel-npu] buffer of context {ssid} left the IOMMU domain without a confirmed invalidation - NPU DMA off");
        }
    }
}
/// When a thread last had to wait for a job (uptime ns; 0: never).
static LAST_WAIT: AtomicU64 = AtomicU64::new(0);

/// Whether the node exists: the kernel drives an NPU, or a driver process does.
pub fn present() -> bool {
    crate::drivers::intel_npu::bound() || super::pci::npu::present()
}

/// Whether threads wait for a job right now and must be woken by the fast timer (idle cores
/// then wake in fast steps): only while the NPU's interrupt does not arrive.
pub fn waiting() -> bool {
    let t = LAST_WAIT.load(Ordering::Relaxed);
    t != 0 && crate::arch::uptime_ns().saturating_sub(t) < WAIT_FRESH_NS && !crate::drivers::intel_npu::irq::working()
}

/// An open NPU node: what the opener created.
pub struct AccelFd {
    file: Mutex<File<Arc<MemObj>>>,
    facts: Facts,
    /// Served by the driver process (`accel_proc.rs`), not by the kernel driver.
    by_process: bool,
}

impl Drop for AccelFd {
    fn drop(&mut self) {
        if self.by_process {
            self.file.lock().close(&mut super::accel_proc::Proc);
            return;
        }
        let mut g = crate::drivers::intel_npu::DEVICE.lock();
        if let Some(npu) = g.as_mut() {
            self.file.lock().close(&mut Live(npu));
            if crate::syscall::TRACE.load(Ordering::Relaxed) {
                crate::kprintln!("[accel] closed; interrupt handler runs, with a source, re-arms: {:?}", crate::drivers::intel_npu::irq::counts());
            }
            if npu.dev.as_ref().is_some_and(|d| !d.powered() && d.contexts() == 0) {
                let _ = run::stop(npu); // no context left: the prepared memory goes too
            }
        }
    }
}

/// The NPU as the request logic needs it.
struct Live<'a>(&'a mut Npu);

impl Live<'_> {
    /// Faults of the NPU's MMU end the running jobs: the firmware is stopped (next job: fresh boot).
    /// `true`: there were faults (and the reset).
    fn check_faults(&mut self) -> bool {
        let npu = &mut *self.0;
        let Some(dev) = npu.dev.as_mut() else { return false };
        let faults = dev.faults(&mut npu.mmio, &mut KMem);
        if faults.is_empty() {
            return false;
        }
        crate::kprintln!("[intel-npu] MMU fault(s) {faults:x?} - jobs aborted, firmware restarts with the next job");
        self.reset();
        true
    }
}

impl Engine<Arc<MemObj>> for Live<'_> {
    fn alloc(&mut self, pages: u64, wc: bool) -> Option<(Arc<MemObj>, Vec<u64>)> {
        let obj = MemObj::new_gpu(wc);
        obj.set_size(pages * 4096).ok()?;
        let frames = obj.frames(0, pages * 4096)?;
        Some((Arc::new(obj), frames))
    }

    fn open(&mut self) -> Result<u32, Errno> {
        let npu = &mut *self.0;
        if npu.dev.is_none() {
            run::power_on(npu).map_err(|_| Errno::NoDev)?;
        }
        let dev = npu.dev.as_mut().ok_or(Errno::NoDev)?;
        dev.context_open(&mut npu.mmio, &mut KMem).map_err(|_| Errno::Busy)
    }

    fn close(&mut self, ssid: u32) {
        let npu = &mut *self.0;
        if let Some(dev) = npu.dev.as_mut() {
            dev.context_close(&mut npu.mmio, &mut KMem, ssid);
        }
        // the buffers go when this returns: out of the NPU's domain first
        forget(ssid, None);
    }

    fn map(&mut self, ssid: u32, kind: Kind, frames: &[u64], read_only: bool, coherent: bool) -> Result<u64, Errno> {
        let dev = self.0.dev.as_mut().ok_or(Errno::NoDev)?;
        // the program's pages into the NPU's IOMMU domain before its own MMU maps them
        let runs = crate::drivers::intel_npu::hw::map_foreign(frames).ok_or(Errno::NoMem)?;
        let mapped = dev.map(&mut KMem, ssid, kind, frames, read_only, coherent).map_err(|e| match e {
            ultar_intel_npu::Error::NoMemory => Errno::NoMem,
            _ => Errno::NoSpc,
        });
        match mapped {
            Ok(va) => {
                // an entry still there for this address (the NPU reused it without an unmap
                // reaching here): its memory must not stay reachable for the NPU
                if let Some(old) = crate::heap::kernel(|| FOREIGN.lock().insert((ssid, va), (None, runs))) {
                    if !leave(&old) {
                        crate::kprintln!("[intel-npu] stale buffer of context {ssid} left the IOMMU domain unconfirmed - NPU DMA off");
                    }
                }
                Ok(va)
            }
            Err(e) => {
                crate::drivers::intel_npu::hw::unmap_foreign(&runs);
                Err(e)
            }
        }
    }

    fn unmap(&mut self, ssid: u32, kind: Kind, va: u64, pages: u64) {
        let npu = &mut *self.0;
        if let Some(dev) = npu.dev.as_mut() {
            let _ = dev.unmap(&mut npu.mmio, &mut KMem, ssid, kind, va, pages);
        }
        forget(ssid, Some(va));
    }

    fn submit(&mut self, ssid: u32, cmd: u64) -> Result<u32, Errno> {
        let npu = &mut *self.0;
        run::power_on(npu).map_err(|_| Errno::NoDev)?;
        let dev = npu.dev.as_mut().ok_or(Errno::NoDev)?;
        dev.submit_at(&mut npu.mmio, &mut KMem, ssid, cmd).map_err(|e| {
            crate::kprintln!("[intel-npu] submit: {e}");
            Errno::Busy
        })
    }

    fn done(&mut self, id: u32) -> Option<u32> {
        let npu = &mut *self.0;
        let dev = npu.dev.as_mut()?;
        if dev.poll(&mut npu.mmio, &mut KMem).is_err() {
            return None;
        }
        crate::drivers::intel_npu::irq::rearm(&mut npu.mmio);
        // a fault first: the firmware reports a job whose access faulted as done all the same
        if self.check_faults() {
            return None; // the caller sees the new generation: aborted
        }
        self.0.dev.as_mut()?.take_done(id)
    }

    fn generation(&mut self) -> u64 {
        self.0.generation
    }

    fn reset(&mut self) {
        if let Err(e) = run::stop(self.0) {
            crate::kprintln!("[intel-npu] reset: {e}");
        }
    }

    fn heartbeat(&mut self) -> Result<u64, Errno> {
        let npu = &mut *self.0;
        run::power_on(npu).map_err(|_| Errno::NoDev)?;
        let dev = npu.dev.as_mut().ok_or(Errno::NoDev)?;
        dev.heartbeat(&mut npu.mmio, &mut KMem).map_err(|_| Errno::NoDev)
    }

    fn now_ns(&mut self) -> u64 {
        crate::arch::uptime_ns()
    }

    fn unique_id(&mut self) -> u64 {
        UNIQUE.fetch_add(1, Ordering::Relaxed) + 1
    }
}

fn facts(npu: &mut Npu) -> Option<Facts> {
    if npu.dev.is_none() {
        run::power_on(npu).ok()?;
    }
    let dev = npu.dev.as_ref()?;
    Some(Facts {
        device_id: npu.silicon.device_id as u32,
        revision: npu.silicon.revision,
        clock_hz: ultar_intel_npu::pll::ratio_to_mhz(npu.ratios.max) as u64 * 1_000_000,
        tile_config: npu.silicon.tile_fuse,
        sku: npu.silicon.sku,
        fw_api: dev.image().api_table.to_vec(),
        user_base: npu.model.user.start,
        dma_range: true,
    })
}

/// Opens the node (the firmware is read and started with the first open).
pub fn open() -> Result<FdKind, i64> {
    if super::pci::npu::present() {
        let facts = super::accel_proc::facts().ok_or(-ENODEV)?;
        return Ok(FdKind::Accel(Arc::new(AccelFd { file: Mutex::new(File::default()), facts, by_process: true })));
    }
    let mut g = crate::drivers::intel_npu::DEVICE.lock();
    let npu = g.as_mut().ok_or(-ENODEV)?;
    let facts = facts(npu).ok_or(-ENODEV)?;
    Ok(FdKind::Accel(Arc::new(AccelFd { file: Mutex::new(File::default()), facts, by_process: false })))
}

/// The calling process' memory.
struct Caller;

impl uapi::User for Caller {
    fn write(&mut self, addr: u64, data: &[u8]) -> bool {
        with(|p| proc::write_user(p.space(), addr, data)).unwrap_or(false)
    }
    fn read(&mut self, addr: u64, len: usize) -> Option<Vec<u8>> {
        with(|p| proc::read_user(p.space(), addr, len)).flatten()
    }
}

fn handle(fd: u64) -> Option<Arc<AccelFd>> {
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Accel(d)) => Some(d.clone()),
        _ => None,
    })
    .flatten()
}

/// `ioctl` on the node; `None` if `fd` is not one. [`RETRY`]: the thread sleeps a moment and
/// the call repeats (a wait that is not over).
pub fn sys_ioctl(fd: u64, req: u64, arg: u64) -> Option<i64> {
    let node = handle(fd)?;
    let Some(r) = u32::try_from(req).ok().and_then(uapi::Request::decode) else {
        return Some(-ENOTTY);
    };
    let mut user = Caller;
    let mut buf = match r.size {
        0 => Vec::new(),
        n => match uapi::User::read(&mut user, arg, n as usize) {
            Some(b) => b,
            None => return Some(-EFAULT),
        },
    };
    super::dri::begin_request();
    let ret = if node.by_process {
        let mut file = node.file.lock();
        uapi::ioctl(&node.facts, &mut file, &mut super::accel_proc::Proc, req as u32, &mut buf, &mut user)
    } else {
        let mut g = crate::drivers::intel_npu::DEVICE.lock();
        let Some(npu) = g.as_mut() else { return Some(-ENODEV) };
        npu.last_use = crate::arch::uptime_ns();
        let mut file = node.file.lock();
        uapi::ioctl(&node.facts, &mut file, &mut Live(npu), req as u32, &mut buf, &mut user)
    };
    match ret {
        Err(Errno::Again) => {
            LAST_WAIT.store(crate::arch::uptime_ns(), Ordering::Relaxed);
            return Some(RETRY);
        }
        Err(e) => {
            super::dri::wait_over();
            if crate::syscall::TRACE.load(Ordering::Relaxed) && e != Errno::Time {
                crate::kprintln!("[accel] request {req:#x} refused ({e:?})");
            }
            return Some(-(e as i64));
        }
        Ok(()) => super::dri::wait_over(),
    }
    if r.read && !buf.is_empty() && !uapi::User::write(&mut user, arg, &buf) {
        return Some(-EFAULT);
    }
    Some(0)
}

/// The buffer a program maps with `mmap(fd, offset)`: the offset comes from the buffer-info
/// request. `None`: no such buffer, not mappable, or `len` reaches beyond it.
pub fn mmap_object(fd: &AccelFd, offset: u64, len: u64) -> Option<Arc<MemObj>> {
    let file = fd.file.lock();
    let (buffer, size) = file.buffer_at(offset)?;
    (len <= size).then(|| buffer.clone())
}
