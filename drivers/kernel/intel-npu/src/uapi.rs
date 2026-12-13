//! `/dev/accel/accel0` for programs: the requests of the Linux `ivpu` driver, so that Intel's
//! user-space NPU driver (Level Zero, under OpenVINO) from ordinary packages talks to this kernel
//! unchanged (stage N3). Layouts and numbers: `include/uapi/drm/ivpu_accel.h` and
//! `include/uapi/drm/drm.h` (both usable from programs under their MIT-style terms).
//!
//! The kernel moves request structures between the program and [`ioctl`]; what an open file owns
//! is a [`file::File`]. Everything the NPU itself does goes through [`Engine`], which the kernel
//! implements over the running device (and the tests over a fake).

pub mod file;
#[cfg(test)]
mod tests;

use crate::ctx::Kind;
use alloc::vec::Vec;
use file::File;

/// Error numbers a request can end with (Linux values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum Errno {
    /// No such handle.
    NoEnt = 2,
    /// Let the program sleep and ask again (never seen by a program).
    Again = 11,
    /// No memory.
    NoMem = 12,
    /// The program's address is not its memory.
    Fault = 14,
    /// The buffer or the queue is busy.
    Busy = 16,
    /// The NPU does not run.
    NoDev = 19,
    /// A value the interface does not allow.
    Inval = 22,
    /// Not a request of this file.
    NoTty = 25,
    /// The NPU address range is used up.
    NoSpc = 28,
    /// The wait ran out of time.
    Time = 110,
}

/// First driver request within DRM.
pub const DRM_COMMAND_BASE: u32 = 0x40;
/// DRM: driver name and version.
pub const DRM_VERSION: u32 = 0x00;
/// DRM: give up a buffer handle.
pub const DRM_GEM_CLOSE: u32 = 0x09;
/// DRM: one capability.
pub const DRM_GET_CAP: u32 = 0x0c;
/// Name programs recognise the driver by.
pub const DRIVER_NAME: &str = "intel_vpu";
/// Description of the driver.
pub const DRIVER_DESC: &str = "Intel NPU (Ultar kernel)";
/// Version of the interface this kernel follows.
pub const DRIVER_VERSION: (i32, i32, i32) = (1, 0, 0);

/// Driver requests (number after [`DRM_COMMAND_BASE`]).
pub mod nr {
    /// Read a parameter.
    pub const GET_PARAM: u32 = 0x00;
    /// Set a parameter.
    pub const SET_PARAM: u32 = 0x01;
    /// Create a buffer.
    pub const BO_CREATE: u32 = 0x02;
    /// Facts about a buffer.
    pub const BO_INFO: u32 = 0x03;
    /// Submit a job.
    pub const SUBMIT: u32 = 0x05;
    /// Wait for the job of a command buffer.
    pub const BO_WAIT: u32 = 0x06;
}

/// Parameters of `GET_PARAM` / `SET_PARAM`.
pub mod param {
    #![allow(missing_docs)]
    pub const DEVICE_ID: u32 = 0;
    pub const DEVICE_REVISION: u32 = 1;
    pub const PLATFORM_TYPE: u32 = 2;
    pub const CORE_CLOCK_RATE: u32 = 3;
    pub const NUM_CONTEXTS: u32 = 4;
    pub const CONTEXT_BASE_ADDRESS: u32 = 5;
    pub const CONTEXT_PRIORITY: u32 = 6;
    pub const CONTEXT_ID: u32 = 7;
    pub const FW_API_VERSION: u32 = 8;
    pub const ENGINE_HEARTBEAT: u32 = 9;
    pub const UNIQUE_INFERENCE_ID: u32 = 10;
    pub const TILE_CONFIG: u32 = 11;
    pub const SKU: u32 = 12;
    pub const CAPABILITIES: u32 = 13;
    pub const PREEMPT_BUFFER_SIZE: u32 = 14;
}

/// Capability (index of [`param::CAPABILITIES`]): buffers in the DMA range.
pub const CAP_DMA_MEMORY_RANGE: u32 = 2;

/// Buffer flags.
pub mod bo {
    /// Memory of the SHAVE processors.
    pub const SHAVE_MEM: u32 = 0x1;
    /// The program may map the buffer.
    pub const MAPPABLE: u32 = 0x2;
    /// In the DMA range.
    pub const DMA_MEM: u32 = 0x4;
    /// The NPU may only read it.
    pub const READ_ONLY: u32 = 0x8;
    /// Cache mode: write-combining (the NPU does not look into the caches).
    pub const WC: u32 = 0x2_0000;
    /// The cache mode field.
    pub const CACHE_MASK: u32 = 0x3_0000;
    /// Every flag there is.
    pub const ALL: u32 = SHAVE_MEM | MAPPABLE | DMA_MEM | READ_ONLY | CACHE_MASK;
}

/// Job status: done.
pub const JOB_SUCCESS: u32 = 0;
/// Job status: given up (context fault, reset, closed).
pub const JOB_ABORTED: u32 = 256;
/// Highest job priority value.
pub const PRIORITY_MAX: u32 = 4;
/// Most buffers one job may name.
pub const MAX_JOB_BUFFERS: u32 = 65535;
/// A job without completion for this long ends with a reset of the NPU.
pub const JOB_TIMEOUT_NS: u64 = 60_000_000_000;

/// A decoded request number of `ioctl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// Number within DRM.
    pub nr: u32,
    /// Size of the argument structure.
    pub size: u32,
    /// The kernel reads the structure.
    pub write: bool,
    /// The kernel writes the structure back.
    pub read: bool,
}

impl Request {
    /// Decodes a request number; `None` when it is not a DRM request (type `'d'`).
    pub fn decode(req: u32) -> Option<Request> {
        if (req >> 8) & 0xff != b'd' as u32 {
            return None;
        }
        Some(Request {
            nr: req & 0xff,
            size: (req >> 16) & 0x3fff,
            write: req & (1 << 30) != 0,
            read: req & (1 << 31) != 0,
        })
    }
}

/// Memory of the calling program.
pub trait User {
    /// Copies `data` to the program's address `addr`; `false` if that is not its memory.
    fn write(&mut self, addr: u64, data: &[u8]) -> bool;
    /// Reads `len` bytes at the program's address `addr`.
    fn read(&mut self, addr: u64, len: usize) -> Option<Vec<u8>>;
}

/// What the requests answer from without touching the NPU.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// PCI device id.
    pub device_id: u32,
    /// PCI revision.
    pub revision: u32,
    /// Clock of the NPU's processor in Hz.
    pub clock_hz: u64,
    /// Tile fuse.
    pub tile_config: u32,
    /// SKU.
    pub sku: u32,
    /// The firmware's interface versions by index (`major << 16 | minor`).
    pub fw_api: Vec<u32>,
    /// First address of a context's ordinary buffers.
    pub user_base: u64,
    /// Whether buffers in the DMA range work.
    pub dma_range: bool,
}

/// The NPU and the kernel's memory, as the requests need them. `T` is the kernel's handle of a
/// buffer's memory (kept while the buffer lives; dropping it frees the pages).
pub trait Engine<T> {
    /// Memory for a buffer of `pages` pages (`wc`: mapped past the caches): the handle and the
    /// physical address of every page.
    fn alloc(&mut self, pages: u64, wc: bool) -> Option<(T, Vec<u64>)>;
    /// A new job context.
    fn open(&mut self) -> Result<u32, Errno>;
    /// Ends a job context (its jobs are dropped, the NPU no longer reaches its buffers).
    fn close(&mut self, ssid: u32);
    /// Maps pages into a context; their NPU address.
    fn map(
        &mut self,
        ssid: u32,
        kind: Kind,
        frames: &[u64],
        read_only: bool,
        coherent: bool,
    ) -> Result<u64, Errno>;
    /// Removes a mapping.
    fn unmap(&mut self, ssid: u32, kind: Kind, va: u64, pages: u64);
    /// Queues the command buffer at `cmd`; the job id.
    fn submit(&mut self, ssid: u32, cmd: u64) -> Result<u32, Errno>;
    /// The status of job `id` if it finished.
    fn done(&mut self, id: u32) -> Option<u32>;
    /// Counts the resets of the NPU: a job submitted under an older number is lost.
    fn generation(&mut self) -> u64;
    /// Resets the NPU (a job hangs).
    fn reset(&mut self);
    /// Heartbeat counter of the compute engine.
    fn heartbeat(&mut self) -> Result<u64, Errno>;
    /// Monotonic time in nanoseconds.
    fn now_ns(&mut self) -> u64;
    /// A number no other inference gets.
    fn unique_id(&mut self) -> u64;
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> u32 {
    crate::mem::get_u32(b, at)
}

pub(crate) fn u64_at(b: &[u8], at: usize) -> u64 {
    crate::mem::get_u64(b, at)
}

pub(crate) fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn put64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

/// `struct drm_version` (64 bytes): three numbers, then length and address for name, date and
/// description; each text is copied as far as the program's buffer reaches.
fn version(arg: &mut [u8], user: &mut impl User) -> Result<(), Errno> {
    let (major, minor, patch) = DRIVER_VERSION;
    arg[0..4].copy_from_slice(&major.to_le_bytes());
    arg[4..8].copy_from_slice(&minor.to_le_bytes());
    arg[8..12].copy_from_slice(&patch.to_le_bytes());
    for (at, text) in [(16, DRIVER_NAME), (32, ""), (48, DRIVER_DESC)] {
        let (len, addr) = (u64_at(arg, at) as usize, u64_at(arg, at + 8));
        let n = len.min(text.len());
        if n > 0 && addr != 0 && !user.write(addr, &text.as_bytes()[..n]) {
            return Err(Errno::Fault);
        }
        put64(arg, at, text.len() as u64);
    }
    Ok(())
}

fn get_param<T: Clone>(
    facts: &Facts,
    file: &mut File<T>,
    eng: &mut impl Engine<T>,
    arg: &mut [u8],
) -> Result<(), Errno> {
    let index = u32_at(arg, 4);
    let value = match u32_at(arg, 0) {
        param::DEVICE_ID => facts.device_id as u64,
        param::DEVICE_REVISION => facts.revision as u64,
        param::PLATFORM_TYPE => 0, // silicon
        param::CORE_CLOCK_RATE => facts.clock_hz,
        param::NUM_CONTEXTS => (crate::ctx::LAST_SSID - crate::ctx::FIRST_SSID + 1) as u64,
        param::CONTEXT_BASE_ADDRESS => facts.user_base,
        param::CONTEXT_PRIORITY => file.priority as u64,
        param::CONTEXT_ID => file.context(eng)? as u64,
        param::FW_API_VERSION => *facts.fw_api.get(index as usize).ok_or(Errno::Inval)? as u64,
        param::ENGINE_HEARTBEAT => eng.heartbeat()?,
        param::UNIQUE_INFERENCE_ID => eng.unique_id(),
        param::TILE_CONFIG => facts.tile_config as u64,
        param::SKU => facts.sku as u64,
        param::CAPABILITIES => (index == CAP_DMA_MEMORY_RANGE && facts.dma_range) as u64,
        param::PREEMPT_BUFFER_SIZE => 0,
        _ => return Err(Errno::Inval),
    };
    put64(arg, 8, value);
    Ok(())
}

fn set_param<T: Clone>(file: &mut File<T>, arg: &[u8]) -> Result<(), Errno> {
    match (u32_at(arg, 0), u64_at(arg, 8)) {
        (param::CONTEXT_PRIORITY, v) if v <= PRIORITY_MAX as u64 => {
            file.priority = v as u32;
            Ok(())
        }
        _ => Err(Errno::Inval),
    }
}

/// Sizes the request structures must have at least (by DRM number).
fn min_size(nr_: u32) -> Option<usize> {
    Some(match nr_ {
        DRM_VERSION => 64,
        DRM_GEM_CLOSE => 8,
        DRM_GET_CAP => 16,
        n if n < DRM_COMMAND_BASE => return None,
        n => match n - DRM_COMMAND_BASE {
            nr::GET_PARAM | nr::SET_PARAM => 16,
            nr::BO_CREATE | nr::BO_WAIT => 24,
            nr::BO_INFO | nr::SUBMIT => 32,
            _ => return None,
        },
    })
}

/// Handles request `req` of the open `file`. `arg` is the request's structure, copied from the
/// program; the caller copies it back when the request reads and this returns `Ok`.
/// [`Errno::Again`] from a wait means: let the program sleep and ask again.
pub fn ioctl<T: Clone>(
    facts: &Facts,
    file: &mut File<T>,
    eng: &mut impl Engine<T>,
    req: u32,
    arg: &mut [u8],
    user: &mut impl User,
) -> Result<(), Errno> {
    let r = Request::decode(req).ok_or(Errno::NoTty)?;
    // a DRM request this kernel does not have is refused like an unknown value
    let need = min_size(r.nr).ok_or(Errno::Inval)?;
    if arg.len() < need {
        return Err(Errno::Inval);
    }
    file.collect(eng);
    match r.nr {
        DRM_VERSION => version(arg, user),
        DRM_GET_CAP => {
            put64(arg, 8, 0); // nothing of DRM's optional parts (no PRIME, no sync objects)
            Ok(())
        }
        DRM_GEM_CLOSE => file.bo_close(eng, u32_at(arg, 0)),
        n => match n - DRM_COMMAND_BASE {
            nr::GET_PARAM => get_param(facts, file, eng, arg),
            nr::SET_PARAM => set_param(file, arg),
            nr::BO_CREATE => file.bo_create(eng, arg),
            nr::BO_INFO => file.bo_info(arg),
            nr::SUBMIT => file.submit(eng, arg, user),
            _ => file.bo_wait(eng, arg),
        },
    }
}
