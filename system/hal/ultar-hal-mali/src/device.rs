//! One session on the vendor kernel driver (`/dev/mali`): the [`Backend`] of the emulation on
//! the real chip.

use std::os::fd::RawFd;

use crate::emu::{errno, Backend, Errno};
use crate::uk;

pub const DEVICE: &str = "/dev/mali";
pub const ION: &str = "/dev/ion";

// ION of the 3.10 kernel (legacy interface, handles).
const ION_IOC_ALLOC: u32 = 0xc014_4900;
const ION_IOC_FREE: u32 = 0xc004_4901;
const ION_IOC_SHARE: u32 = 0xc008_4904;
const ION_IOC_IMPORT: u32 = 0xc008_4905;
/// Heaps the RK3128 kernel has: bit 4 the vmalloc heap (scattered pages – the chip has an
/// MMU), bit 0 the contiguous one as fallback.
const ION_HEAPS: [u32; 2] = [1 << 4, 1 << 0];

#[repr(C)]
#[derive(Default)]
struct IonAlloc {
    len: usize,
    align: usize,
    heap_id_mask: u32,
    flags: u32,
    handle: i32,
}

#[repr(C)]
#[derive(Default)]
struct IonFd {
    handle: i32,
    fd: i32,
}

fn sys_open(path: &str) -> Result<RawFd, Errno> {
    let path = std::ffi::CString::new(path).expect("no NUL");
    // SAFETY: plain open(2) through the syscall, so a preloaded `open` is not re-entered.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat,
            libc::AT_FDCWD,
            path.as_ptr(),
            libc::O_RDWR | libc::O_CLOEXEC,
            0,
        )
    };
    if fd < 0 {
        Err(errno())
    } else {
        Ok(fd as RawFd)
    }
}

pub struct Mali {
    fd: RawFd,
    /// `/dev/ion` (buffers as dma-bufs), if there and not switched off (`ULTAR_MALI_ION=0`).
    ion: Option<RawFd>,
    cores: u32,
    versions: (u32, u32),
    /// Whether `fd` is ours to close.
    owned: bool,
}

/// `ioctl` through the C library, bypassing the interposer of this crate (the preloaded copy
/// answers other descriptors; the vendor ones go straight to the kernel).
fn raw_ioctl<T>(fd: RawFd, req: u32, arg: &mut T) -> Result<(), Errno> {
    loop {
        // SAFETY: `arg` is the structure the request number names (sizes are checked in uk.rs).
        let r = unsafe {
            libc::syscall(
                libc::SYS_ioctl,
                fd as libc::c_long,
                req as libc::c_ulong,
                arg as *mut T,
            )
        };
        if r >= 0 {
            return Ok(());
        }
        let e = errno();
        if e != libc::EINTR {
            return Err(e);
        }
    }
}

impl Mali {
    /// Opens `/dev/mali` and agrees on API 900.
    pub fn open() -> Result<Self, Errno> {
        let path = std::ffi::CString::new(DEVICE).expect("no NUL");
        // SAFETY: plain open(2) through the syscall, so a preloaded `open` is not re-entered.
        let fd = unsafe {
            libc::syscall(
                libc::SYS_openat,
                libc::AT_FDCWD,
                path.as_ptr(),
                libc::O_RDWR | libc::O_CLOEXEC,
                0,
            )
        };
        if fd < 0 {
            return Err(errno());
        }
        Self::from_fd(fd as RawFd, true)
    }

    /// Takes a descriptor of `/dev/mali` that is already open.
    pub fn from_fd(fd: RawFd, owned: bool) -> Result<Self, Errno> {
        let close = |e| {
            if owned {
                // SAFETY: our own descriptor.
                unsafe { libc::close(fd) };
            }
            e
        };
        let mut v = uk::GetApiVersionV2 {
            version: uk::make_version_id(uk::API_VERSION),
            ..Default::default()
        };
        raw_ioctl(fd, uk::IOC_GET_API_VERSION_V2, &mut v).map_err(close)?;
        if v.compatible == 0 {
            return Err(close(libc::EPROTO));
        }
        let mut c = uk::PpCoresGet::default();
        raw_ioctl(fd, uk::IOC_PP_NUMBER_OF_CORES_GET, &mut c).map_err(close)?;
        let mut pp = uk::CoreVersionGet::default();
        let mut gp = uk::CoreVersionGet::default();
        let _ = raw_ioctl(fd, uk::IOC_PP_CORE_VERSION_GET, &mut pp);
        let _ = raw_ioctl(fd, uk::IOC_GP2_CORE_VERSION_GET, &mut gp);
        let ion = match std::env::var("ULTAR_MALI_ION").as_deref() {
            Ok("0") => None,
            _ => sys_open(ION).ok(),
        };
        Ok(Self {
            fd,
            ion,
            cores: c.number_of_enabled_cores.max(1),
            versions: (gp.version, pp.version),
            owned,
        })
    }

    pub fn fd(&self) -> RawFd {
        self.fd
    }

    pub fn total_versions(&self) -> (u32, u32) {
        self.versions
    }

    pub fn has_ion(&self) -> bool {
        self.ion.is_some()
    }
}

impl Drop for Mali {
    fn drop(&mut self) {
        if let Some(ion) = self.ion {
            // SAFETY: our own descriptor (its imported handles go with it).
            unsafe { libc::close(ion) };
        }
        if self.owned {
            // SAFETY: our own descriptor.
            unsafe { libc::close(self.fd) };
        }
    }
}

impl Backend for Mali {
    fn pp_cores(&self) -> u32 {
        self.cores
    }

    fn core_versions(&self) -> (u32, u32) {
        self.versions
    }

    fn alloc(&self, va: u32, size: u32) -> Result<(), Errno> {
        let mut a = uk::AllocMem {
            gpu_vaddr: va,
            vsize: size,
            psize: size,
            flags: 0,
            secure_shared_fd: -1,
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_MEM_ALLOC, &mut a)
    }

    fn free(&self, va: u32) -> Result<(), Errno> {
        let mut f = uk::FreeMem {
            gpu_vaddr: va,
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_MEM_FREE, &mut f)
    }

    fn bind_dma_buf(&self, va: u32, size: u32, fd: i32) -> Result<(), Errno> {
        let mut b = uk::BindMem {
            vaddr: va,
            size,
            flags: uk::MEMORY_BIND_BACKEND_DMA_BUF,
            mem_union: [fd as u32, 0, 0],
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_MEM_BIND, &mut b)
    }

    fn new_dma_buf(&self, size: u32) -> Result<i32, Errno> {
        let ion = self.ion.ok_or(libc::ENOSYS)?;
        let mut last = libc::ENOMEM;
        for heap in ION_HEAPS {
            let mut a = IonAlloc {
                len: size as usize,
                align: 4096,
                heap_id_mask: heap,
                ..Default::default()
            };
            if let Err(e) = raw_ioctl(ion, ION_IOC_ALLOC, &mut a) {
                last = e;
                continue;
            }
            let mut s = IonFd {
                handle: a.handle,
                fd: -1,
            };
            let shared = raw_ioctl(ion, ION_IOC_SHARE, &mut s);
            // The descriptor keeps the buffer; the handle is not needed any more.
            let mut h = a.handle;
            let _ = raw_ioctl(ion, ION_IOC_FREE, &mut h);
            shared?;
            return Ok(s.fd);
        }
        Err(last)
    }

    /// ION hands out one handle per buffer and client, whichever descriptor is imported.
    fn buffer_id(&self, fd: i32) -> Option<u64> {
        let ion = self.ion?;
        let mut d = IonFd { handle: 0, fd };
        raw_ioctl(ion, ION_IOC_IMPORT, &mut d).ok()?;
        Some(d.handle as u32 as u64)
    }

    fn dma_buf_size(&self, fd: i32) -> Result<u32, Errno> {
        let mut s = uk::DmaBufGetSize {
            mem_fd: fd as u32,
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_MEM_DMA_BUF_GET_SIZE, &mut s)?;
        Ok(s.size)
    }

    fn forget_buffer(&self, id: u64) {
        if let Some(ion) = self.ion {
            let mut h = id as i32;
            let _ = raw_ioctl(ion, ION_IOC_FREE, &mut h);
        }
    }

    fn unbind(&self, va: u32) -> Result<(), Errno> {
        let mut u = uk::UnbindMem {
            flags: uk::MEMORY_BIND_BACKEND_DMA_BUF,
            vaddr: va,
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_MEM_UNBIND, &mut u)
    }

    fn start_gp(&self, mut job: uk::GpStartJob) -> Result<u32, Errno> {
        let mut point: u32 = uk::NO_POINT;
        job.timeline_point_ptr = &mut point as *mut u32 as usize as u64;
        raw_ioctl(self.fd, uk::IOC_GP2_START_JOB, &mut job)?;
        Ok(point)
    }

    fn start_pp(&self, mut job: uk::PpStartJob) -> Result<u32, Errno> {
        let mut point: u32 = uk::NO_POINT;
        job.timeline_point_ptr = &mut point as *mut u32 as usize as u64;
        raw_ioctl(self.fd, uk::IOC_PP_START_JOB, &mut job)?;
        Ok(point)
    }

    fn wait_notification(&self) -> Result<uk::WaitForNotification, Errno> {
        let mut n = uk::WaitForNotification::default();
        raw_ioctl(self.fd, uk::IOC_WAIT_FOR_NOTIFICATION, &mut n)?;
        Ok(n)
    }

    fn gp_abort(&self, cookie: u32) -> Result<(), Errno> {
        let mut r = uk::GpSuspendResponse {
            cookie,
            code: uk::GP_JOB_ABORT,
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_GP2_SUSPEND_RESPONSE, &mut r)
    }

    fn gp_resume(&self, cookie: u32, start: u32, end: u32) -> Result<(), Errno> {
        let mut r = uk::GpSuspendResponse {
            cookie,
            code: uk::GP_JOB_RESUME_WITH_NEW_HEAP,
            arguments: [start, end],
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_GP2_SUSPEND_RESPONSE, &mut r)
    }

    fn wake(&self) -> Result<(), Errno> {
        let mut p = uk::PostNotification {
            kind: uk::NOTIFICATION_APPLICATION_QUIT,
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_POST_NOTIFICATION, &mut p)
    }
}
