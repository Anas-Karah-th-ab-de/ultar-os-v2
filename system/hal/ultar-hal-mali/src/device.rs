//! One session on the vendor kernel driver (`/dev/mali`): the [`Backend`] of the emulation on
//! the real chip.

use std::os::fd::RawFd;

use crate::emu::{errno, Backend, Errno};
use crate::uk;

pub const DEVICE: &str = "/dev/mali";

pub struct Mali {
    fd: RawFd,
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
        Ok(Self {
            fd,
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
}

impl Drop for Mali {
    fn drop(&mut self) {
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

    fn wake(&self) -> Result<(), Errno> {
        let mut p = uk::PostNotification {
            kind: uk::NOTIFICATION_APPLICATION_QUIT,
            ..Default::default()
        };
        raw_ioctl(self.fd, uk::IOC_POST_NOTIFICATION, &mut p)
    }
}
