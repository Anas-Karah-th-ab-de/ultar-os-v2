//! Shared memory on old Android kernels without `memfd_create` (Linux before 3.17, e.g. the
//! Rockchip 3.10 kernel of the RK3128 TV box, docs/integration/tv-box-rk3128.md).
//!
//! Only a fallback, and only where `memfd_create` answers `ENOSYS` ([`memfd_missing`]):
//! [`crate::shm`] creates such a region instead of a sealed memory file, and the compositor
//! accepts one only from the ashmem device itself ([`accepted`]), so no ashmem ioctl ever runs
//! on another descriptor of a client. What replaces the seals:
//! - Size: an ashmem region gets its size once and keeps it from its first mapping on
//!   (`ASHMEM_SET_SIZE` is refused then). The compositor maps first and reads the size again
//!   afterwards; a client that changed it in between is refused, so no read past the end of
//!   the region can raise `SIGBUS` (the guarantee of the `SHRINK` seal).
//! - Writes: `ASHMEM_SET_PROT_MASK` takes `PROT_WRITE` away from every later mapping (the
//!   guarantee of `FUTURE_WRITE`).
//! - Cost: the app writes every page before sending, and the compositor refuses a region with
//!   a hole (`SEEK_HOLE`, which ashmem passes on to its shmem file), so the pages stay charged
//!   to the app.
//!
//! - Purging: the compositor refuses a region with an unpinned part (`ASHMEM_GET_PIN_STATUS`),
//!   which the kernel may drop under memory pressure.
//!
//! Left open (docs/integration/tv-box-rk3128.md): the app can still unpin its pages after the
//! compositor took the region; under memory pressure the kernel drops them, and the
//! compositor reads zeros there (wrong content of that app's own window, no fault: the size
//! stays). Bounded by the buffer size limit.

use rustix::fs::{
    fstat, memfd_create, open, seek, stat, FileType, MemfdFlags, Mode, OFlags, SeekFrom,
};
use rustix::io::Errno;
use rustix::ioctl::{ioctl, opcode, Ioctl, IoctlOutput, Opcode};
use std::ffi::c_void;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::OnceLock;

const ASHMEM: u8 = 0x77;
const SET_NAME: Opcode = opcode::write::<[u8; 256]>(ASHMEM, 1);
const SET_SIZE: Opcode = opcode::write::<usize>(ASHMEM, 3);
const GET_SIZE: Opcode = opcode::none(ASHMEM, 4);
const SET_PROT_MASK: Opcode = opcode::write::<std::ffi::c_ulong>(ASHMEM, 5);
const GET_PROT_MASK: Opcode = opcode::none(ASHMEM, 6);
const GET_PIN_STATUS: Opcode = opcode::none(ASHMEM, 9);
/// `ASHMEM_IS_PINNED`, the answer of `GET_PIN_STATUS` for a range without an unpinned part.
const IS_PINNED: IoctlOutput = 1;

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
    // SAFETY: an `unsafe fn` of the trait; nothing is read through the pointer, the answer is
    // the return value of the call.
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
    // SAFETY: an `unsafe fn` of the trait; the call writes nothing back.
    unsafe fn output_from_ptr(_: IoctlOutput, _: *mut c_void) -> rustix::io::Result<()> {
        Ok(())
    }
}

/// `struct ashmem_pin` of `ASHMEM_GET_PIN_STATUS`: offset and length (0: to the end).
#[repr(C)]
struct Pin {
    offset: u32,
    len: u32,
}

/// `ASHMEM_GET_PIN_STATUS` for a range.
struct PinStatus(Pin);

// SAFETY: the kernel reads one `struct ashmem_pin` (two u32) from the pointer and writes
// nothing back; the answer is the return value.
unsafe impl Ioctl for PinStatus {
    type Output = IoctlOutput;
    const IS_MUTATING: bool = false;
    fn opcode(&self) -> Opcode {
        GET_PIN_STATUS
    }
    fn as_ptr(&mut self) -> *mut c_void {
        std::ptr::from_mut(&mut self.0).cast()
    }
    // SAFETY: an `unsafe fn` of the trait; nothing is read back through the pointer.
    unsafe fn output_from_ptr(out: IoctlOutput, _: *mut c_void) -> rustix::io::Result<IoctlOutput> {
        Ok(out)
    }
}

/// The ashmem device.
const DEVICE: &str = "/dev/ashmem";

/// Whether this kernel lacks `memfd_create` (Linux before 3.17). Asked once per process.
pub fn memfd_missing() -> bool {
    static MISSING: OnceLock<bool> = OnceLock::new();
    *MISSING.get_or_init(|| {
        matches!(
            memfd_create("ultar-probe", MemfdFlags::CLOEXEC),
            Err(Errno::NOSYS)
        )
    })
}

/// Device number of the ashmem character device, if there is one.
fn device_number() -> Option<u64> {
    static NUMBER: OnceLock<Option<u64>> = OnceLock::new();
    *NUMBER.get_or_init(|| {
        let st = stat(DEVICE).ok()?;
        let rdev: u64 = st.st_rdev;
        (FileType::from_raw_mode(st.st_mode) == FileType::CharacterDevice).then_some(rdev)
    })
}

/// Whether the compositor may treat the client descriptor `fd` as an ashmem region: only on
/// a kernel without `memfd_create` (sealed memory files are the stronger contract everywhere
/// else) and only when `fd` is the ashmem device itself (checked with `fstat`, before any
/// ashmem ioctl touches it).
pub fn accepted<Fd: AsFd>(fd: Fd) -> bool {
    if !memfd_missing() {
        return false;
    }
    let Some(number) = device_number() else {
        return false;
    };
    let Ok(st) = fstat(fd) else {
        return false;
    };
    let rdev: u64 = st.st_rdev;
    FileType::from_raw_mode(st.st_mode) == FileType::CharacterDevice && rdev == number
}

/// Whether every page of the first `len` bytes of the region is allocated (and so charged to
/// the process that wrote it): its first hole lies at `len` or later. Needs a mapped region
/// (ashmem passes `SEEK_HOLE` on to its shmem file, which exists from the first mapping on).
pub fn allocated<Fd: AsFd>(fd: Fd, len: usize) -> bool {
    matches!(seek(fd, SeekFrom::Hole(0)), Ok(hole) if hole >= len as u64)
}

/// A read-only region holding `bytes` (with no hole), for data the process hands to others,
/// such as the keymap: written through a mapping of its own that is gone when this returns,
/// then every later mapping is limited to reading.
pub fn create_read_only(name: &str, bytes: &[u8]) -> Result<OwnedFd, Errno> {
    let fd = create(name, bytes.len())?;
    // SAFETY: a fresh writable shared mapping (null hint) of the region's `bytes.len()` bytes,
    // written once and unmapped before the descriptor leaves this function.
    unsafe {
        let ptr = rustix::mm::mmap(
            std::ptr::null_mut(),
            bytes.len(),
            rustix::mm::ProtFlags::READ | rustix::mm::ProtFlags::WRITE,
            rustix::mm::MapFlags::SHARED,
            &fd,
            0,
        )?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
        rustix::mm::munmap(ptr, bytes.len())?;
    }
    restrict_read_only(&fd)?;
    Ok(fd)
}

/// Creates an ashmem region of `len` bytes named `name`.
pub fn create(name: &str, len: usize) -> Result<OwnedFd, Errno> {
    let fd = open(DEVICE, OFlags::RDWR | OFlags::CLOEXEC, Mode::empty())?;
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

/// Whether no part of the region is unpinned (given up to the kernel's purging).
pub fn pinned<Fd: AsFd>(fd: Fd) -> bool {
    let whole = PinStatus(Pin { offset: 0, len: 0 });
    // SAFETY: GET_PIN_STATUS reads the `struct ashmem_pin` in `whole`, which lives for the call.
    matches!(unsafe { ioctl(fd, whole) }, Ok(IS_PINNED))
}

/// Takes `PROT_WRITE` (and `PROT_EXEC`) away from every later mapping of the region.
pub fn restrict_read_only<Fd: AsFd>(fd: Fd) -> Result<(), Errno> {
    // SAFETY: SET_PROT_MASK takes the mask by value.
    unsafe { ioctl(fd, ByValue::<SET_PROT_MASK>(PROT_READ)) }.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::{ftruncate, MemfdFlags};

    #[test]
    fn nothing_is_taken_for_ashmem_where_memfd_exists() {
        // The build and test hosts have memfd_create: the fallback stays off, and no ashmem
        // ioctl is ever issued on a client descriptor there.
        assert!(!memfd_missing());
        let fd = memfd_create("t", MemfdFlags::CLOEXEC).unwrap();
        ftruncate(&fd, 4096).unwrap();
        assert!(!accepted(&fd));
        let null = open("/dev/null", OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty()).unwrap();
        assert!(!accepted(&null));
    }

    #[test]
    fn a_hole_anywhere_is_seen() {
        // memfd and ashmem share the shmem file underneath: the same SEEK_HOLE answers.
        let fd = memfd_create("t", MemfdFlags::CLOEXEC).unwrap();
        ftruncate(&fd, 3 * 4096).unwrap();
        assert!(!allocated(&fd, 3 * 4096), "nothing written yet");
        rustix::io::pwrite(&fd, &[1u8; 4096], 0).unwrap();
        rustix::io::pwrite(&fd, &[1u8; 4096], 2 * 4096).unwrap();
        assert!(!allocated(&fd, 3 * 4096), "a hole in the middle");
        assert!(allocated(&fd, 4096), "the first page alone is written");
        rustix::io::pwrite(&fd, &[1u8; 4096], 4096).unwrap();
        assert!(allocated(&fd, 3 * 4096));
    }

    #[test]
    fn a_region_counts_as_pinned_only_when_the_device_says_so() {
        // `struct ashmem_pin` is two u32 on every target; any other descriptor answers no.
        assert_eq!(std::mem::size_of::<Pin>(), 8);
        assert_eq!(GET_PIN_STATUS, 0x7709);
        let fd = memfd_create("t", MemfdFlags::CLOEXEC).unwrap();
        assert!(!pinned(&fd));
    }
}
