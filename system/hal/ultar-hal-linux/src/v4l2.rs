//! Video capture devices (`dev/video<N>`, V4L2) with memory-mapped buffers, single- and
//! multi-planar, as far as a still picture needs them: capabilities, format, buffer ring,
//! streaming, waiting for a frame, and the mapped frame bytes.
//!
//! The structures are those of `include/uapi/linux/videodev2.h` on 64-bit targets; their sizes
//! and field offsets are checked against the kernel ABI in the tests. The only pointer the
//! kernel follows is `m.planes` of a multi-planar `struct v4l2_buffer`: it always points to a
//! local array of [`MAX_PLANES`] planes, and `length` says so.
//!
//! [`probe_capture_isolated`] asks a node for its capabilities in a child process that is
//! killed after a timeout: some camera drivers (Exynos FIMC-IS) hang in `open` or `QUERYCAP`.
#![allow(unsafe_code)]

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::io::Errno;
use rustix::ioctl::{ioctl, opcode, Opcode, Setter, Updater};
use rustix::mm::{mmap, munmap, MapFlags, ProtFlags};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::ptr::NonNull;
use std::time::Duration;

const _: () = assert!(usize::BITS == 64, "64-bit targets only");

/// `V4L2_CAP_VIDEO_CAPTURE`.
pub const CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
/// `V4L2_CAP_VIDEO_CAPTURE_MPLANE`.
pub const CAP_VIDEO_CAPTURE_MPLANE: u32 = 0x0000_1000;
/// `V4L2_BUF_TYPE_VIDEO_CAPTURE`.
pub const BUF_TYPE_CAPTURE: u32 = 1;
/// `V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE`.
pub const BUF_TYPE_CAPTURE_MPLANE: u32 = 9;
/// `V4L2_MEMORY_MMAP`.
pub const MEMORY_MMAP: u32 = 1;
/// Planes of a multi-planar buffer this module asks for (`VIDEO_MAX_PLANES`).
pub const MAX_PLANES: usize = 8;

/// `O_NONBLOCK`.
const NONBLOCK: i32 = 0o4000;

/// `struct v4l2_capability`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capability {
    /// Driver name (NUL padded).
    pub driver: [u8; 16],
    /// Device name (NUL padded).
    pub card: [u8; 32],
    /// Bus location (NUL padded).
    pub bus_info: [u8; 32],
    /// Driver version.
    pub version: u32,
    /// Capabilities of the whole physical device.
    pub capabilities: u32,
    /// Capabilities of this node (0 on old drivers).
    pub device_caps: u32,
    reserved: [u32; 3],
}

impl Capability {
    /// The capabilities of this node: `device_caps`, or `capabilities` when a driver leaves
    /// `device_caps` empty.
    pub fn node_caps(&self) -> u32 {
        if self.device_caps != 0 {
            self.device_caps
        } else {
            self.capabilities
        }
    }
}

/// `struct v4l2_format`: the buffer type and the 200-byte union (plus its 8-byte alignment
/// padding, 204 bytes after `type_`); the fields of `pix` and `pix_mp` are read by offset.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// Buffer type (`BUF_TYPE_*`).
    pub type_: u32,
    /// The union as the kernel lays it out.
    pub data: [u8; 204],
}

impl Format {
    /// An empty format for buffer type `type_`.
    pub fn new(type_: u32) -> Format {
        Format {
            type_,
            data: [0; 204],
        }
    }
}

/// `struct v4l2_requestbuffers`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct RequestBuffers {
    count: u32,
    type_: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

/// `struct v4l2_plane`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Plane {
    bytesused: u32,
    length: u32,
    /// union: `mem_offset` (u32) / `userptr` / `fd`
    m: u64,
    data_offset: u32,
    reserved: [u32; 11],
}

/// `struct v4l2_buffer` (64-bit `struct timeval`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Buffer {
    index: u32,
    type_: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    pad: u32,
    timestamp: [i64; 2],
    timecode: [u8; 16],
    sequence: u32,
    memory: u32,
    /// union: `offset` (u32) / `planes` (pointer) / `userptr` / `fd`
    m: u64,
    length: u32,
    reserved2: u32,
    request_fd: i32,
    reserved: u32,
}

const QUERYCAP: Opcode = opcode::read::<Capability>(b'V', 0);
const G_FMT: Opcode = opcode::read_write::<Format>(b'V', 4);
const S_FMT: Opcode = opcode::read_write::<Format>(b'V', 5);
const REQBUFS: Opcode = opcode::read_write::<RequestBuffers>(b'V', 8);
const QUERYBUF: Opcode = opcode::read_write::<Buffer>(b'V', 9);
const QBUF: Opcode = opcode::read_write::<Buffer>(b'V', 15);
const DQBUF: Opcode = opcode::read_write::<Buffer>(b'V', 17);
const STREAMON: Opcode = opcode::write::<u32>(b'V', 18);
const STREAMOFF: Opcode = opcode::write::<u32>(b'V', 19);

/// Repeats a call interrupted by a signal.
fn again<T>(mut call: impl FnMut() -> rustix::io::Result<T>) -> io::Result<T> {
    loop {
        match call() {
            Err(Errno::INTR) => continue,
            other => return other.map_err(io::Error::from),
        }
    }
}

/// An open video node.
#[derive(Debug)]
pub struct Device {
    file: File,
}

/// One buffer of the ring as `QUERYBUF` describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferPlace {
    /// Bytes to map.
    pub len: usize,
    /// Offset to map them at.
    pub offset: u32,
}

impl Device {
    /// Opens `path` for reading and writing, non-blocking (and close-on-exec).
    pub fn open(path: &Path) -> io::Result<Device> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(NONBLOCK)
            .open(path)?;
        Ok(Device { file })
    }

    /// `VIDIOC_QUERYCAP`.
    pub fn capability(&self) -> io::Result<Capability> {
        let mut cap = Capability::default();
        // SAFETY: the opcode encodes the size of `struct v4l2_capability` (104 bytes, checked in
        // the tests); the kernel writes only into `cap`, which holds no pointers.
        again(|| unsafe { ioctl(&self.file, Updater::<QUERYCAP, Capability>::new(&mut cap)) })?;
        Ok(cap)
    }

    /// `VIDIOC_G_FMT` for buffer type `type_`; a driver that refuses leaves the format empty.
    pub fn format(&self, type_: u32) -> io::Result<Format> {
        let mut fmt = Format::new(type_);
        // SAFETY: the opcode encodes the size of `struct v4l2_format` (208 bytes, checked);
        // the capture members of the union hold no pointers the kernel follows.
        again(|| unsafe { ioctl(&self.file, Updater::<G_FMT, Format>::new(&mut fmt)) })?;
        Ok(fmt)
    }

    /// `VIDIOC_S_FMT`: asks for `fmt` and gets what the driver chose back in it.
    pub fn set_format(&self, fmt: &mut Format) -> io::Result<()> {
        // SAFETY: as in `format`; the kernel reads and writes `fmt` only.
        again(|| unsafe { ioctl(&self.file, Updater::<S_FMT, Format>::new(fmt)) })
    }

    /// `VIDIOC_REQBUFS` for `count` memory-mapped buffers of type `type_`; returns how many the
    /// driver allocated.
    pub fn request_buffers(&self, count: u32, type_: u32) -> io::Result<u32> {
        let mut req = RequestBuffers {
            count,
            type_,
            memory: MEMORY_MMAP,
            ..RequestBuffers::default()
        };
        // SAFETY: the opcode encodes the size of `struct v4l2_requestbuffers` (20 bytes,
        // checked); the structure holds no pointers.
        again(|| unsafe {
            ioctl(
                &self.file,
                Updater::<REQBUFS, RequestBuffers>::new(&mut req),
            )
        })?;
        Ok(req.count)
    }

    /// Issues a buffer ioctl on `buf`, with a local plane array for multi-planar types.
    /// Returns the buffer and its first plane as the kernel left them.
    fn buffer_call<const OP: Opcode>(&self, mut buf: Buffer) -> io::Result<(Buffer, Plane)> {
        let mut planes = [Plane::default(); MAX_PLANES];
        let mplane = buf.type_ == BUF_TYPE_CAPTURE_MPLANE;
        again(|| {
            if mplane {
                buf.m = planes.as_mut_ptr() as u64;
                buf.length = MAX_PLANES as u32;
            }
            // Multi-planar: `m.planes` points to `planes`, a local array of `MAX_PLANES`
            // `struct v4l2_plane` (64 bytes each, checked) that outlives the call, and `length`
            // is `MAX_PLANES`, so the kernel copies at most that many planes in and out.
            // Single-planar: `m` is an offset the kernel does not dereference.
            // SAFETY: opcode size = `struct v4l2_buffer` (88 bytes, checked); pointers as above.
            unsafe { ioctl(&self.file, Updater::<OP, Buffer>::new(&mut buf)) }
        })?;
        Ok((buf, planes[0]))
    }

    fn mmap_buffer(index: u32, type_: u32) -> Buffer {
        Buffer {
            index,
            type_,
            memory: MEMORY_MMAP,
            ..Buffer::default()
        }
    }

    /// `VIDIOC_QUERYBUF`: where buffer `index` of type `type_` is to be mapped.
    pub fn query_buffer(&self, index: u32, type_: u32) -> io::Result<BufferPlace> {
        let (buf, plane) = self.buffer_call::<QUERYBUF>(Self::mmap_buffer(index, type_))?;
        Ok(if type_ == BUF_TYPE_CAPTURE_MPLANE {
            BufferPlace {
                len: plane.length as usize,
                offset: (plane.m & 0xffff_ffff) as u32,
            }
        } else {
            BufferPlace {
                len: buf.length as usize,
                offset: (buf.m & 0xffff_ffff) as u32,
            }
        })
    }

    /// `VIDIOC_QBUF`: hands memory-mapped buffer `index` (back) to the driver.
    pub fn queue_buffer(&self, index: u32, type_: u32) -> io::Result<()> {
        self.buffer_call::<QBUF>(Self::mmap_buffer(index, type_))
            .map(|_| ())
    }

    /// `VIDIOC_DQBUF`: takes a filled buffer from the driver; returns its index
    /// (`WouldBlock` when none is ready).
    pub fn dequeue_buffer(&self, type_: u32) -> io::Result<u32> {
        self.buffer_call::<DQBUF>(Self::mmap_buffer(0, type_))
            .map(|(buf, _)| buf.index)
    }

    /// `VIDIOC_STREAMON` for buffer type `type_`.
    pub fn stream_on(&self, type_: u32) -> io::Result<()> {
        // SAFETY: the opcode encodes a `u32` argument the kernel reads by pointer; `Setter`
        // passes a pointer to its own copy of `type_`.
        again(|| unsafe { ioctl(&self.file, Setter::<STREAMON, u32>::new(type_)) })
    }

    /// `VIDIOC_STREAMOFF` for buffer type `type_`.
    pub fn stream_off(&self, type_: u32) -> io::Result<()> {
        // SAFETY: as in `stream_on`.
        again(|| unsafe { ioctl(&self.file, Setter::<STREAMOFF, u32>::new(type_)) })
    }

    /// Waits up to `timeout` for a frame; `false` when none came.
    pub fn wait_frame(&self, timeout: Duration) -> io::Result<bool> {
        let mut fds = [PollFd::new(&self.file, PollFlags::IN)];
        let timeout = Timespec::try_from(timeout).map_err(|_| io::Error::from(Errno::INVAL))?;
        Ok(poll(&mut fds, Some(&timeout))? > 0)
    }

    /// Maps the buffer at `place` (shared, read and write).
    pub fn map(&self, place: BufferPlace) -> io::Result<Mapping> {
        if place.len == 0 {
            return Err(io::Error::from(Errno::INVAL));
        }
        // SAFETY: a new shared mapping at an address the kernel chooses (null hint), so no
        // existing memory is replaced; `len` and `offset` are what `QUERYBUF` reported for this
        // device. The mapping is owned by the returned `Mapping` and unmapped once in its `Drop`.
        let ptr = unsafe {
            mmap(
                std::ptr::null_mut(),
                place.len,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &self.file,
                u64::from(place.offset),
            )
        }?;
        let ptr = NonNull::new(ptr).ok_or_else(|| io::Error::from(Errno::NOMEM))?;
        Ok(Mapping {
            ptr,
            len: place.len,
        })
    }
}

impl AsFd for Device {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.file.as_fd()
    }
}

/// One memory-mapped capture buffer (stays valid after the device is closed).
#[derive(Debug)]
pub struct Mapping {
    ptr: NonNull<c_void>,
    len: usize,
}

// SAFETY: the mapping is owned by this value alone (like a `Box<[u8]>`); moving it to another
// thread moves the only handle to it.
unsafe impl Send for Mapping {}

impl Mapping {
    /// The mapped bytes. The driver fills them while the buffer is queued; read them between
    /// `dequeue_buffer` and the next `queue_buffer` of this buffer.
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `ptr` maps `len` readable bytes for the whole life of `self` (unmapped only in
        // `Drop`); the shared borrow of `self` keeps the mapping alive for the slice's lifetime.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr().cast::<u8>(), self.len) }
    }

    /// Length in bytes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the mapping is empty (never: `map` refuses length 0).
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: exactly the mapping created in `Device::map`, unmapped once; no slice from
        // `bytes` can outlive `self`.
        let _ = unsafe { munmap(self.ptr.as_ptr(), self.len) };
    }
}

/// What [`probe_capture_isolated`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    /// A capture node; the card name the driver reports.
    Capture(String),
    /// The child did not answer in time and was killed.
    Blocked,
    /// No capture node (or no answer).
    None,
}

/// Opens `path` read-only and asks for its capabilities in a child process; a child that does
/// not answer within `timeout` is killed and reported as [`Probe::Blocked`].
pub fn probe_capture_isolated(path: &Path, timeout: Duration) -> Probe {
    use std::os::unix::ffi::OsStrExt;
    let Ok(cpath) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return Probe::None;
    };
    let mut fds = [0i32; 2];
    // SAFETY: `pipe2` writes two descriptors into `fds`, a local array of two `c_int`.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Probe::None;
    }
    let (rd, wr) = (fds[0], fds[1]);
    // SAFETY: the child (pid 0) only runs `probe_child`: async-signal-safe calls on `cpath`
    // (made before the fork) and its own stack, then `_exit` – no allocation, no lock another
    // thread could hold, no return into Rust code after the fork.
    let pid = unsafe { libc::fork() };
    if pid == 0 {
        probe_child(&cpath, rd, wr);
    }
    // SAFETY: `wr` is this process' write end, created above and closed exactly once here.
    unsafe { libc::close(wr) };
    if pid < 0 {
        // SAFETY: as above for the read end.
        unsafe { libc::close(rd) };
        return Probe::None;
    }
    let (buf, got, alive) = probe_wait(rd, pid, timeout);
    // SAFETY: the read end, created above and closed exactly once here.
    unsafe { libc::close(rd) };
    let mut status = 0;
    if alive {
        // SAFETY: `pid` is our own child that has not been reaped yet (`probe_wait` saw it alive),
        // so the number cannot belong to another process.
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }
    // SAFETY: reaps our own child; `status` is a local `c_int`.
    unsafe { libc::waitpid(pid, &mut status, 0) };
    if alive {
        return Probe::Blocked;
    }
    if got >= 1 && buf[0] == 1 {
        let card = String::from_utf8_lossy(&buf[1..got])
            .trim_end_matches('\0')
            .trim()
            .to_string();
        Probe::Capture(card)
    } else {
        Probe::None
    }
}

/// The child of [`probe_capture_isolated`]: open, `QUERYCAP`, report, `_exit`.
fn probe_child(path: &std::ffi::CStr, rd: i32, wr: i32) -> ! {
    // SAFETY: only async-signal-safe calls (`close`, `open`, `ioctl`, `write`, `_exit`) on
    // descriptors of this process and on `path` (a C string made before the fork) and on local
    // arrays whose sizes the calls are given: `QUERYCAP` writes 104 bytes into `cap` (104 bytes).
    unsafe {
        libc::close(rd);
        let fd = libc::open(path.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK);
        if fd >= 0 {
            let mut cap = [0u8; 104];
            if libc::ioctl(fd, QUERYCAP as _, cap.as_mut_ptr()) == 0 {
                let caps = u32::from_ne_bytes([cap[84], cap[85], cap[86], cap[87]]);
                if caps & CAP_VIDEO_CAPTURE != 0 {
                    // 1 byte marker + 32 bytes card name
                    let mut out = [0u8; 33];
                    out[0] = 1;
                    out[1..].copy_from_slice(&cap[16..48]);
                    libc::write(wr, out.as_ptr().cast(), out.len());
                }
            }
            libc::close(fd);
        }
        libc::_exit(0)
    }
}

/// Waits for the child's answer on `rd`: (answer, bytes, still running).
fn probe_wait(rd: i32, pid: i32, timeout: Duration) -> ([u8; 33], usize, bool) {
    let mut buf = [0u8; 33];
    let mut waited = Duration::ZERO;
    let step = Duration::from_millis(100);
    while waited < timeout {
        let mut pfd = libc::pollfd {
            fd: rd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one `pollfd` on the stack, count 1.
        if unsafe { libc::poll(&mut pfd, 1, step.as_millis() as i32) } > 0 {
            // SAFETY: reads at most `buf.len()` bytes into `buf`.
            let n = unsafe { libc::read(rd, buf.as_mut_ptr().cast(), buf.len()) };
            return (buf, usize::try_from(n).unwrap_or(0), false);
        }
        let mut status = 0;
        // SAFETY: asks about our own child without blocking; `status` is a local `c_int`.
        if unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) } == pid {
            // reaped here: the final `waitpid` then fails with ECHILD, which is harmless
            return (buf, 0, false);
        }
        waited += step;
    }
    (buf, 0, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn the_structures_have_the_kernel_layout() {
        assert_eq!(size_of::<Capability>(), 104);
        assert_eq!(offset_of!(Capability, card), 16);
        assert_eq!(offset_of!(Capability, capabilities), 84);
        assert_eq!(offset_of!(Capability, device_caps), 88);
        assert_eq!(size_of::<Format>(), 208);
        assert_eq!(size_of::<RequestBuffers>(), 20);
        assert_eq!(size_of::<Plane>(), 64);
        assert_eq!(offset_of!(Plane, m), 8);
        assert_eq!(size_of::<Buffer>(), 88);
        assert_eq!(offset_of!(Buffer, timestamp), 24);
        assert_eq!(offset_of!(Buffer, memory), 60);
        assert_eq!(offset_of!(Buffer, m), 64);
        assert_eq!(offset_of!(Buffer, length), 72);
    }

    #[test]
    fn the_opcodes_are_the_ones_of_videodev2_h() {
        assert_eq!(QUERYCAP as u64, 0x8068_5600);
        assert_eq!(G_FMT as u64, 0xC0D0_5604);
        assert_eq!(S_FMT as u64, 0xC0D0_5605);
        assert_eq!(REQBUFS as u64, 0xC014_5608);
        assert_eq!(QUERYBUF as u64, 0xC058_5609);
        assert_eq!(QBUF as u64, 0xC058_560F);
        assert_eq!(DQBUF as u64, 0xC058_5611);
        assert_eq!(STREAMON as u64, 0x4004_5612);
        assert_eq!(STREAMOFF as u64, 0x4004_5613);
    }

    #[test]
    fn the_node_capabilities_fall_back_to_the_device_ones() {
        let mut cap = Capability {
            capabilities: CAP_VIDEO_CAPTURE,
            ..Capability::default()
        };
        assert_eq!(cap.node_caps(), CAP_VIDEO_CAPTURE);
        cap.device_caps = CAP_VIDEO_CAPTURE_MPLANE;
        assert_eq!(cap.node_caps(), CAP_VIDEO_CAPTURE_MPLANE);
    }

    #[test]
    fn a_regular_file_is_no_video_node() {
        let path = std::env::temp_dir().join(format!("hal-v4l2-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let dev = Device::open(&path).unwrap();
        assert!(dev.capability().is_err());
        assert!(dev.format(BUF_TYPE_CAPTURE).is_err());
        assert!(dev.request_buffers(4, BUF_TYPE_CAPTURE).is_err());
        assert!(dev.query_buffer(0, BUF_TYPE_CAPTURE_MPLANE).is_err());
        assert!(dev.dequeue_buffer(BUF_TYPE_CAPTURE).is_err());
        assert!(dev.stream_on(BUF_TYPE_CAPTURE).is_err());
        assert!(dev.map(BufferPlace { len: 0, offset: 0 }).is_err());
        assert_eq!(
            probe_capture_isolated(&path, Duration::from_secs(1)),
            Probe::None
        );
        assert!(Device::open(&path.with_extension("none")).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_missing_node_probes_as_none() {
        assert_eq!(
            probe_capture_isolated(
                Path::new("/nonexistent-ultar/video0"),
                Duration::from_secs(1)
            ),
            Probe::None
        );
    }
}
