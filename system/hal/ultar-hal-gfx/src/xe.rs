//! The requests of the Linux `xe` render node that the copy engine needs, in pure Rust: an address
//! space, a queue on the copy engine, one batch buffer, user-pointer bindings and one exec with a
//! user fence. The Ultar kernel answers the same requests (`docs/archiv/integration/intel-gt.md`), so this
//! runs on Ultar and on Linux with `xe`. Layouts: `include/uapi/drm/xe_drm.h` (MIT).

use crate::GfxError;
use rustix::ioctl::{ioctl, opcode, Direction, Opcode, Updater};
use rustix::mm::{mmap, munmap, MapFlags, ProtFlags};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::fd::AsFd;
use std::path::Path;
use std::ptr::NonNull;

/// The render node of the first GPU.
pub const RENDER_NODE: &str = "/dev/dri/renderD128";

const fn xe(nr: u8, size: usize) -> Opcode {
    opcode::from_components(Direction::ReadWrite, b'd', 0x40 + nr, size)
}
const DRM_VERSION: Opcode = opcode::read_write::<[u8; 64]>(b'd', 0x00);
const GEM_CREATE: Opcode = xe(0x01, 56);
const GEM_MMAP_OFFSET: Opcode = xe(0x02, 40);
const VM_CREATE: Opcode = xe(0x03, 32);
const VM_BIND: Opcode = xe(0x05, 136);
const EXEC_QUEUE_CREATE: Opcode = xe(0x06, 48);
const EXEC: Opcode = xe(0x09, 56);
const WAIT_USER_FENCE: Opcode = xe(0x0a, 72);

/// `DRM_XE_ENGINE_CLASS_COPY`.
const CLASS_COPY: u16 = 1;
/// `DRM_XE_VM_BIND_OP_MAP_USERPTR`, `DRM_XE_VM_BIND_OP_UNMAP`.
const OP_MAP_USERPTR: u32 = 2;
const OP_UNMAP: u32 = 1;
/// `DRM_XE_SYNC_TYPE_USER_FENCE`, `DRM_XE_SYNC_FLAG_SIGNAL`.
const SYNC_USER_FENCE: u32 = 2;
const SYNC_SIGNAL: u32 = 1;
/// Cache attribute (PAT index) for memory the CPU caches: write-back, seen coherently by the GPU.
pub const PAT_COHERENT: u16 = 3;
/// Cache attribute for memory nobody caches (a framebuffer).
pub const PAT_UNCACHED: u16 = 2;
/// Where the batch buffer lies in the GPU address space.
const BATCH_VA: u64 = 0x10_0000;
/// Size of the batch buffer; the fence lives in its last 8 bytes.
pub const BATCH_BYTES: usize = 4096;
const FENCE_AT: usize = BATCH_BYTES - 8;

fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn put64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + 8].copy_from_slice(&v.to_le_bytes());
}
fn get32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn get64(b: &[u8], at: usize) -> u64 {
    get32(b, at) as u64 | (get32(b, at + 4) as u64) << 32
}

/// One request; the kernel may update `arg`.
fn request<const OP: Opcode, const N: usize>(f: &File, arg: &mut [u8; N]) -> Result<(), GfxError> {
    // SAFETY: `arg` is a buffer of exactly the size encoded in `OP`, which is the size of the
    // structure the request reads and writes; it lives for the call.
    unsafe { ioctl(f.as_fd(), Updater::<OP, [u8; N]>::new(arg)) }.map_err(GfxError::from)
}

/// An open render node with what one copy-engine user needs.
#[derive(Debug)]
pub struct XeCopy {
    file: File,
    vm: u32,
    queue: u32,
    batch: NonNull<c_void>,
    seq: u64,
}

// SAFETY: the batch mapping is owned by this value alone; moving it between threads is as safe as
// moving a `Vec<u8>`.
unsafe impl Send for XeCopy {}

impl XeCopy {
    /// Opens `path` (default [`RENDER_NODE`]) if its driver is `xe`, with an address space, a
    /// copy-engine queue and a mapped batch buffer.
    pub fn open(path: Option<&Path>) -> Result<XeCopy, GfxError> {
        let path = path.unwrap_or(Path::new(RENDER_NODE));
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let mut name = [0u8; 8];
        let mut v = [0u8; 64];
        put64(&mut v, 16, name.len() as u64);
        put64(&mut v, 24, name.as_mut_ptr() as u64);
        request::<DRM_VERSION, 64>(&file, &mut v)?;
        if &name[..2] != b"xe" || get64(&v, 16) != 2 {
            return Err(GfxError::NoDevice);
        }
        let mut vm = [0u8; 32];
        request::<VM_CREATE, 32>(&file, &mut vm)?;
        let vm = get32(&vm, 12);
        let queue = Self::queue(&file, vm)?;
        let batch = Self::batch(&file, vm)?;
        Ok(XeCopy {
            file,
            vm,
            queue,
            batch,
            seq: 0,
        })
    }

    fn queue(file: &File, vm: u32) -> Result<u32, GfxError> {
        let mut instance = [0u8; 8];
        instance[..2].copy_from_slice(&CLASS_COPY.to_le_bytes());
        let mut q = [0u8; 48];
        q[8] = 1;
        q[10] = 1;
        put32(&mut q, 12, vm);
        put64(&mut q, 24, instance.as_ptr() as u64);
        request::<EXEC_QUEUE_CREATE, 48>(file, &mut q)?;
        Ok(get32(&q, 20))
    }

    /// A buffer in system memory, mapped write-back here and bound coherently at [`BATCH_VA`].
    fn batch(file: &File, vm: u32) -> Result<NonNull<c_void>, GfxError> {
        let mut g = [0u8; 56];
        put64(&mut g, 8, BATCH_BYTES as u64);
        put32(&mut g, 16, 1); // system memory
        g[32] = 1; // CPU caching write-back
        request::<GEM_CREATE, 56>(file, &mut g)?;
        let handle = get32(&g, 28);
        let mut m = [0u8; 40];
        put32(&mut m, 8, handle);
        request::<GEM_MMAP_OFFSET, 40>(file, &mut m)?;
        // SAFETY: a fresh shared mapping of the buffer at the offset the driver named, of the
        // buffer's size; nothing else refers to it.
        let raw = unsafe {
            mmap(
                std::ptr::null_mut(),
                BATCH_BYTES,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                file,
                get64(&m, 16),
            )
        }?;
        let ptr = NonNull::new(raw).ok_or(GfxError::Sys(12))?;
        let mut b = bind_arg(vm, BATCH_VA, BATCH_BYTES as u64, 0, PAT_COHERENT);
        put32(&mut b, 24 + 8, handle);
        request::<VM_BIND, 136>(file, &mut b)?;
        Ok(ptr)
    }

    /// Binds `len` bytes of this process' memory at `addr` (shared mappings only on the Ultar
    /// kernel) at GPU address `va`.
    pub fn bind_user(&self, addr: usize, len: usize, va: u64, pat: u16) -> Result<(), GfxError> {
        let mut b = bind_arg(self.vm, va, len as u64, OP_MAP_USERPTR, pat);
        put64(&mut b, 24 + 16, addr as u64);
        request::<VM_BIND, 136>(&self.file, &mut b)
    }

    /// Removes what is bound at `[va, va + len)`.
    pub fn unbind(&self, va: u64, len: usize) -> Result<(), GfxError> {
        let mut b = bind_arg(self.vm, va, len as u64, OP_UNMAP, 0);
        request::<VM_BIND, 136>(&self.file, &mut b)
    }

    /// Runs `commands` (ended here) on the copy engine and waits up to `timeout_ns` for them.
    pub fn run(&mut self, commands: &[u32], timeout_ns: i64) -> Result<(), GfxError> {
        let words = BATCH_BYTES / 4 - 4;
        let end = [crate::xeblit::MI_BATCH_BUFFER_END, 0];
        if commands.len() + end.len() > words {
            return Err(GfxError::InvalidArgument);
        }
        let batch = self.batch_mut();
        for (i, w) in commands.iter().chain(end.iter()).enumerate() {
            batch[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        self.seq += 1;
        let fence = self.batch.as_ptr() as u64 + FENCE_AT as u64;
        let mut sync = [0u8; 48];
        put32(&mut sync, 8, SYNC_USER_FENCE);
        put32(&mut sync, 12, SYNC_SIGNAL);
        put64(&mut sync, 16, fence);
        put64(&mut sync, 24, self.seq);
        let mut e = [0u8; 56];
        put32(&mut e, 8, self.queue);
        put32(&mut e, 12, 1);
        put64(&mut e, 16, sync.as_ptr() as u64);
        put64(&mut e, 24, BATCH_VA);
        e[32] = 1;
        request::<EXEC, 56>(&self.file, &mut e)?;
        let mut w = [0u8; 72];
        put64(&mut w, 8, fence);
        put64(&mut w, 24, self.seq);
        put64(&mut w, 32, u64::MAX);
        put64(&mut w, 40, timeout_ns as u64);
        put32(&mut w, 48, self.queue);
        request::<WAIT_USER_FENCE, 72>(&self.file, &mut w)
    }

    fn batch_mut(&mut self) -> &mut [u8] {
        // SAFETY: the mapping is BATCH_BYTES long and owned by `self`; the GPU only reads it
        // while `run` waits, so no other reference exists while this borrow lives.
        unsafe { std::slice::from_raw_parts_mut(self.batch.as_ptr().cast::<u8>(), BATCH_BYTES) }
    }
}

impl Drop for XeCopy {
    fn drop(&mut self) {
        // SAFETY: the mapping made in `batch`, not used after this; queue, address space and
        // buffer end with the file.
        let _ = unsafe { munmap(self.batch.as_ptr(), BATCH_BYTES) };
    }
}

/// `struct drm_xe_vm_bind` with one operation.
fn bind_arg(vm: u32, va: u64, range: u64, op: u32, pat: u16) -> [u8; 136] {
    let mut b = [0u8; 136];
    put32(&mut b, 8, vm);
    put32(&mut b, 20, 1);
    b[24 + 12..24 + 14].copy_from_slice(&pat.to_le_bytes());
    put64(&mut b, 24 + 24, range);
    put64(&mut b, 24 + 32, va);
    put32(&mut b, 24 + 40, op);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_numbers_are_the_xe_ones() {
        // values from xe_drm.h as the Linux headers expand them
        assert_eq!(GEM_CREATE, 0xc038_6441);
        assert_eq!(VM_BIND, 0xc088_6445);
        assert_eq!(EXEC, 0xc038_6449);
        assert_eq!(WAIT_USER_FENCE, 0xc048_644a);
        assert_eq!(DRM_VERSION, 0xc040_6400);
    }

    #[test]
    fn a_bind_names_one_operation() {
        let b = bind_arg(7, 0x20_0000, 0x3000, OP_MAP_USERPTR, PAT_UNCACHED);
        assert_eq!((get32(&b, 8), get32(&b, 20)), (7, 1));
        assert_eq!(
            (get64(&b, 48), get64(&b, 56), get32(&b, 64)),
            (0x3000, 0x20_0000, 2)
        );
        assert_eq!(b[36], 2);
    }
}
