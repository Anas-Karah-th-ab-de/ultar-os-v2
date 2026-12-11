//! Shared memory on old Android kernels without `memfd_create` (Linux before 3.17, e.g. the
//! Rockchip 3.10 kernel of the RK3128 TV box, docs/integration/tv-box-rk3128.md).
//!
//! Only a fallback: [`crate::shm`] uses it when `memfd_create` answers `ENOSYS`. An ashmem
//! region gets its size once and keeps it (`ASHMEM_SET_SIZE` is refused after the first
//! mapping), so a client cannot shrink it under the compositor's mapping and reads never
//! fault with `SIGBUS` – the guarantee the `SHRINK` seal gives on a newer kernel.
//! `ASHMEM_SET_PROT_MASK` takes away `PROT_WRITE` for every later mapping (the guarantee of
//! `FUTURE_WRITE`). Unpinned (purged) pages read as zeros and do not fault.

use rustix::fs::{open, Mode, OFlags};
use rustix::io::Errno;
use rustix::ioctl::{ioctl, opcode, Ioctl, IoctlOutput, Opcode};
use std::ffi::c_void;
use std::os::fd::{AsFd, OwnedFd};

const ASHMEM: u8 = 0x77;
const SET_NAME: Opcode = opcode::write::<[u8; 256]>(ASHMEM, 1);
const SET_SIZE: Opcode = opcode::write::<usize>(ASHMEM, 3);
const GET_SIZE: Opcode = opcode::none(ASHMEM, 4);
const SET_PROT_MASK: Opcode = opcode::write::<std::ffi::c_ulong>(ASHMEM, 5);
const GET_PROT_MASK: Opcode = opcode::none(ASHMEM, 6);

/// `PROT_READ` as the kernel counts it.
const PROT_READ: usize = 1;

/// An ioctl whose argument is an integer passed by value and whose answer is the return value.
struct ByValue<const OP: Opcode>(usize);

// SAFETY: the ashmem ioctls used here take their argument by value (or none) and write
// nothing into user memory; the answer is the call's return value.
unsafe impl<const OP: Opcode> Ioctl for ByValue<OP> {
    type Output = IoctlOutput;
    const IS_MUTATING: bool = false;
    fn opcode(&self) -> Opcode {
        OP
    }
    fn as_ptr(&mut self) -> *mut c_void {
        self.0 as *mut c_void
    }
    unsafe fn output_from_ptr(out: IoctlOutput, _: *mut c_void) -> rustix::io::Result<IoctlOutput> {
        Ok(out)
    }
}

/// The name buffer of `ASHMEM_SET_NAME`.
struct Name([u8; 256]);

// SAFETY: the kernel reads 256 bytes from the pointer and writes nothing back.
unsafe impl Ioctl for Name {
    type Output = ();
    const IS_MUTATING: bool = false;
    fn opcode(&self) -> Opcode {
        SET_NAME
    }
    fn as_ptr(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }
    unsafe fn output_from_ptr(_: IoctlOutput, _: *mut c_void) -> rustix::io::Result<()> {
        Ok(())
    }
}

/// Creates an ashmem region of `len` bytes named `name`.
pub fn create(name: &str, len: usize) -> Result<OwnedFd, Errno> {
    let fd = open("/dev/ashmem", OFlags::RDWR | OFlags::CLOEXEC, Mode::empty())?;
    let mut buf = [0u8; 256];
    let n = name.len().min(255);
    buf[..n].copy_from_slice(&name.as_bytes()[..n]);
    // SAFETY: SET_NAME reads the 256-byte buffer; SET_SIZE takes the size by value.
    unsafe {
        ioctl(&fd, Name(buf))?;
        ioctl(&fd, ByValue::<SET_SIZE>(len))?;
    }
    Ok(fd)
}

/// The size of the region, or `None` when `fd` is not an ashmem region.
pub fn size<Fd: AsFd>(fd: Fd) -> Option<usize> {
    // SAFETY: GET_SIZE takes no argument.
    let n = unsafe { ioctl(fd, ByValue::<GET_SIZE>(0)) }.ok()?;
    usize::try_from(n).ok().filter(|n| *n > 0)
}

/// Whether later mappings of the region can only be read.
pub fn is_read_only<Fd: AsFd>(fd: Fd) -> bool {
    // SAFETY: GET_PROT_MASK takes no argument.
    matches!(unsafe { ioctl(fd, ByValue::<GET_PROT_MASK>(0)) }, Ok(m) if m as usize & !PROT_READ == 0)
}

/// Takes `PROT_WRITE` (and `PROT_EXEC`) away from every later mapping of the region.
pub fn restrict_read_only<Fd: AsFd>(fd: Fd) -> Result<(), Errno> {
    // SAFETY: SET_PROT_MASK takes the mask by value.
    unsafe { ioctl(fd, ByValue::<SET_PROT_MASK>(PROT_READ)) }.map(|_| ())
}
