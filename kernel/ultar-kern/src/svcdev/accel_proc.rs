//! `/dev/accel/accel0` served by the NPU's driver process (OFFEN-PLAN 7.24 e): the request logic
//! (`ultar_intel_npu::uapi`) and the programs' buffers stay with the kernel as in `accel.rs`; what
//! the NPU itself must do goes over the NPU bridge (`pci/npu.rs`). A program's pages enter the
//! domain of the device the process holds before the process may map them in the NPU's MMU, and
//! leave it when the buffer or the context ends - also when the process is gone by then.

use super::accel::{forget, leave, FOREIGN, UNIQUE};
use super::pci::npu;
use crate::memfd::MemObj;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use ultar_intel_npu::ctx::Kind;
use ultar_intel_npu::uapi::{Engine, Errno, Facts};
use ultar_intel_npu::wire::{Answer, Request, MAX_RUNS};

/// Generations counted by the kernel while the driver does not answer: every job of before is
/// lost then (added to the driver's own count, so the number only grows).
static LOST: AtomicU64 = AtomicU64::new(0);

/// The facts for the version and parameter requests (starts the NPU in the process).
pub fn facts() -> Option<Facts> {
    match npu::call(&Request::Facts)? {
        Answer::Facts(f) => Some(f),
        _ => None,
    }
}

fn errno(a: Option<Answer>) -> Errno {
    match a {
        Some(Answer::Err(e)) => e,
        // no driver, no answer in time, or an answer that does not fit the request
        _ => Errno::NoDev,
    }
}

/// The NPU in the driver process, as the request logic needs it.
pub struct Proc;

impl Engine<Arc<MemObj>> for Proc {
    fn alloc(&mut self, pages: u64, wc: bool) -> Option<(Arc<MemObj>, Vec<u64>)> {
        let obj = MemObj::new_gpu(wc);
        obj.set_size(pages * 4096).ok()?;
        let frames = obj.frames(0, pages * 4096)?;
        Some((Arc::new(obj), frames))
    }

    fn open(&mut self) -> Result<u32, Errno> {
        match npu::call(&Request::Open) {
            Some(Answer::U32(ssid)) => Ok(ssid),
            a => Err(errno(a)),
        }
    }

    fn close(&mut self, ssid: u32) {
        let _ = npu::call(&Request::Close(ssid));
        // the buffers go when this returns: out of the NPU's domain first
        forget(ssid, None);
    }

    fn map(&mut self, ssid: u32, kind: Kind, frames: &[u64], read_only: bool, coherent: bool) -> Result<u64, Errno> {
        let dev = npu::dma().ok_or(Errno::NoDev)?;
        let runs = ultar_iommu::space::runs_of(frames);
        if runs.is_empty() || runs.len() > MAX_RUNS {
            return Err(Errno::NoMem);
        }
        // the program's pages into the NPU's IOMMU domain before its own MMU maps them
        if !crate::iommu::dma_map(dev, &runs) {
            return Err(Errno::NoMem);
        }
        let entered = (Some(dev), runs.clone());
        // the IOMMU's runs are page numbers `(first, last)`; the bridge carries `(address, pages)`
        let runs = runs.iter().map(|&(first, last)| (first << 12, last - first + 1)).collect();
        match npu::call(&Request::Map { ssid, kind, read_only, coherent, runs }) {
            Some(Answer::U64(va)) => {
                if let Some(old) = crate::heap::kernel(|| FOREIGN.lock().insert((ssid, va), entered)) {
                    if !leave(&old) {
                        crate::kprintln!("[intel-npu] stale buffer of context {ssid} left the IOMMU domain unconfirmed - NPU DMA off");
                    }
                }
                Ok(va)
            }
            a => {
                leave(&entered);
                Err(errno(a))
            }
        }
    }

    fn unmap(&mut self, ssid: u32, kind: Kind, va: u64, pages: u64) {
        let _ = npu::call(&Request::Unmap { ssid, kind, va, pages });
        forget(ssid, Some(va));
    }

    fn submit(&mut self, ssid: u32, cmd: u64) -> Result<u32, Errno> {
        match npu::call(&Request::Submit { ssid, cmd }) {
            Some(Answer::U32(id)) => Ok(id),
            a => Err(errno(a)),
        }
    }

    fn done(&mut self, id: u32) -> Option<u32> {
        match npu::call(&Request::Done(id)) {
            Some(Answer::Done(s)) => s,
            _ => None,
        }
    }

    fn generation(&mut self) -> u64 {
        match npu::call(&Request::Generation) {
            Some(Answer::U64(g)) => g + LOST.load(Ordering::Relaxed),
            _ => LOST.fetch_add(1, Ordering::Relaxed) + 1 + (1 << 40),
        }
    }

    fn reset(&mut self) {
        let _ = npu::call(&Request::Reset);
    }

    fn heartbeat(&mut self) -> Result<u64, Errno> {
        match npu::call(&Request::Heartbeat) {
            Some(Answer::U64(h)) => Ok(h),
            a => Err(errno(a)),
        }
    }

    fn now_ns(&mut self) -> u64 {
        crate::arch::uptime_ns()
    }

    fn unique_id(&mut self) -> u64 {
        UNIQUE.fetch_add(1, Ordering::Relaxed) + 1
    }
}
