//! The interposer: preloaded into a process (`LD_PRELOAD=libultar_hal_mali.so`), it answers
//! opening the render node (`ULTAR_MALI_NODE`, default `/dev/dri/renderD128` – the RK3128
//! kernel has no DRM, so the path is free) with a session on `/dev/mali`, and the DRM requests
//! on that descriptor with the emulation. Everything else goes to the C library unchanged.
//! `mmap` needs no help: the descriptor is a real `/dev/mali` one and the map offset of a
//! buffer is its graphics address, which is how the vendor driver maps.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::device::Mali;
use crate::emu::Emulator;

type Node = Arc<Emulator<Mali>>;

static ANY: AtomicBool = AtomicBool::new(false);

fn nodes() -> &'static Mutex<HashMap<c_int, Node>> {
    static N: OnceLock<Mutex<HashMap<c_int, Node>>> = OnceLock::new();
    N.get_or_init(|| Mutex::new(HashMap::new()))
}

fn node(fd: c_int) -> Option<Node> {
    if !ANY.load(Ordering::Acquire) {
        return None;
    }
    nodes().lock().ok()?.get(&fd).cloned()
}

fn add(fd: c_int, n: Node) {
    if let Ok(mut m) = nodes().lock() {
        m.insert(fd, n);
        ANY.store(true, Ordering::Release);
    }
}

fn remove(fd: c_int) -> Option<Node> {
    nodes().lock().ok()?.remove(&fd)
}

/// libdrm's own definition of a symbol: libdrm may have come with a library opened later
/// with `dlopen` (local scope), where `RTLD_NEXT` does not look.
fn libdrm_symbol(name: &std::ffi::CStr) -> usize {
    // SAFETY: looking up a symbol of libdrm, loaded if it is not there yet.
    unsafe {
        let next = libc::dlsym(libc::RTLD_NEXT, name.as_ptr());
        if !next.is_null() {
            return next as usize;
        }
        let mut h = libc::dlopen(c"libdrm.so.2".as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD);
        if h.is_null() {
            h = libc::dlopen(c"libdrm.so.2".as_ptr(), libc::RTLD_NOW);
        }
        if h.is_null() {
            let e = libc::dlerror();
            if !e.is_null() {
                eprintln!(
                    "ultar-hal-mali: libdrm: {}",
                    std::ffi::CStr::from_ptr(e).to_string_lossy()
                );
            }
            return 0;
        }
        let p = libc::dlsym(h, name.as_ptr());
        if p.is_null() {
            let e = libc::dlerror();
            if !e.is_null() {
                eprintln!(
                    "ultar-hal-mali: libdrm: {}",
                    std::ffi::CStr::from_ptr(e).to_string_lossy()
                );
            }
        }
        p as usize
    }
}

macro_rules! drm_real {
    ($name:literal, $ty:ty) => {{
        let p = libdrm_symbol(unsafe {
            std::ffi::CStr::from_bytes_with_nul_unchecked(concat!($name, "\0").as_bytes())
        });
        assert!(p != 0, concat!("ultar-hal-mali: no ", $name));
        // SAFETY: the symbol has this C signature.
        unsafe { std::mem::transmute::<usize, $ty>(p) }
    }};
}

macro_rules! real {
    ($name:literal, $ty:ty) => {{
        static F: OnceLock<usize> = OnceLock::new();
        let p = *F.get_or_init(|| {
            // SAFETY: looking up the next definition of a C library symbol.
            unsafe { libc::dlsym(libc::RTLD_NEXT, concat!($name, "\0").as_ptr().cast()) as usize }
        });
        assert!(p != 0, concat!("ultar-hal-mali: no ", $name));
        // SAFETY: the symbol has this C signature.
        unsafe { std::mem::transmute::<usize, $ty>(p) }
    }};
}

fn set_errno(e: c_int) {
    // SAFETY: the thread's errno.
    unsafe { *libc::__errno_location() = e };
}

fn is_node(path: *const c_char) -> bool {
    if path.is_null() {
        return false;
    }
    // SAFETY: a C string from the caller.
    let p = unsafe { CStr::from_ptr(path) }.to_bytes();
    // SAFETY: getenv reads the environment; the pointer is used at once.
    let want = unsafe { libc::getenv(c"ULTAR_MALI_NODE".as_ptr()) };
    if want.is_null() {
        p == b"/dev/dri/renderD128"
    } else {
        // SAFETY: as above.
        p == unsafe { CStr::from_ptr(want) }.to_bytes()
    }
}

/// `ULTAR_MALI_TRACE=1`: every request on a node and its answer to standard error.
fn trace() -> bool {
    static T: OnceLock<bool> = OnceLock::new();
    // SAFETY: getenv reads the environment.
    *T.get_or_init(|| !unsafe { libc::getenv(c"ULTAR_MALI_TRACE".as_ptr()) }.is_null())
}

fn open_node(flags: c_int) -> c_int {
    let mali = match Mali::open() {
        Ok(m) => m,
        Err(e) => {
            set_errno(e);
            return -1;
        }
    };
    let cloexec = if flags & libc::O_CLOEXEC != 0 {
        libc::F_DUPFD_CLOEXEC
    } else {
        libc::F_DUPFD
    };
    // SAFETY: duplicating our own descriptor for the caller.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_fcntl,
            mali.fd() as libc::c_long,
            cloexec as libc::c_long,
            3 as libc::c_long,
        )
    } as c_int;
    if fd < 0 {
        return -1;
    }
    add(fd, Arc::new(Emulator::new(mali)));
    fd
}

/// # Safety
/// C `open`.
#[no_mangle]
pub unsafe extern "C" fn open(path: *const c_char, flags: c_int, mode: c_uint) -> c_int {
    if is_node(path) {
        return open_node(flags);
    }
    real!(
        "open",
        unsafe extern "C" fn(*const c_char, c_int, c_uint) -> c_int
    )(path, flags, mode)
}

/// # Safety
/// C `open64`.
#[no_mangle]
pub unsafe extern "C" fn open64(path: *const c_char, flags: c_int, mode: c_uint) -> c_int {
    if is_node(path) {
        return open_node(flags);
    }
    real!(
        "open64",
        unsafe extern "C" fn(*const c_char, c_int, c_uint) -> c_int
    )(path, flags, mode)
}

/// # Safety
/// C `openat`.
#[no_mangle]
pub unsafe extern "C" fn openat(
    dir: c_int,
    path: *const c_char,
    flags: c_int,
    mode: c_uint,
) -> c_int {
    if is_node(path) {
        return open_node(flags);
    }
    real!(
        "openat",
        unsafe extern "C" fn(c_int, *const c_char, c_int, c_uint) -> c_int
    )(dir, path, flags, mode)
}

/// # Safety
/// C `openat64`.
#[no_mangle]
pub unsafe extern "C" fn openat64(
    dir: c_int,
    path: *const c_char,
    flags: c_int,
    mode: c_uint,
) -> c_int {
    if is_node(path) {
        return open_node(flags);
    }
    real!(
        "openat64",
        unsafe extern "C" fn(c_int, *const c_char, c_int, c_uint) -> c_int
    )(dir, path, flags, mode)
}

/// # Safety
/// C `ioctl` (the variadic argument is one pointer-sized word on ARM and x86-64).
#[no_mangle]
pub unsafe extern "C" fn ioctl(fd: c_int, req: c_ulong, arg: *mut c_void) -> c_int {
    match on_node(fd, req, arg) {
        Some(r) => r,
        None => real!(
            "ioctl",
            unsafe extern "C" fn(c_int, c_ulong, *mut c_void) -> c_int
        )(fd, req, arg),
    }
}

/// # Safety
/// glibc's `ioctl` for programs built with 64-bit time on 32-bit ARM (`_TIME_BITS=64`, as Ubuntu
/// and Buildroot build them): libdrm and Mesa call this name.
#[no_mangle]
pub unsafe extern "C" fn __ioctl_time64(fd: c_int, req: c_ulong, arg: *mut c_void) -> c_int {
    match on_node(fd, req, arg) {
        Some(r) => r,
        None => real!(
            "__ioctl_time64",
            unsafe extern "C" fn(c_int, c_ulong, *mut c_void) -> c_int
        )(fd, req, arg),
    }
}

/// A request on a node: the emulation's answer as `ioctl` gives it; `None` for other descriptors.
fn on_node(fd: c_int, req: c_ulong, arg: *mut c_void) -> Option<c_int> {
    let n = node(fd)?;
    // SAFETY: the caller passes the structure the request names.
    let r = unsafe { crate::drm::ioctl(&n, req as u32, arg.cast()) };
    if trace() {
        eprintln!(
            "ultar-hal-mali: ioctl fd {fd} req {:#010x} -> {r:?}",
            req as u32
        );
    }
    Some(match r {
        Ok(()) => 0,
        Err(e) => {
            set_errno(e);
            -1
        }
    })
}

/// # Safety
/// C `close`.
#[no_mangle]
pub unsafe extern "C" fn close(fd: c_int) -> c_int {
    if ANY.load(Ordering::Acquire) {
        // The last descriptor of a node ends its session (the emulator's drop stops the event
        // thread and closes our own descriptor).
        drop(remove(fd));
    }
    real!("close", unsafe extern "C" fn(c_int) -> c_int)(fd)
}

fn track_dup(old: c_int, new: c_int) {
    if new >= 0 {
        if let Some(n) = node(old) {
            add(new, n);
        }
    }
}

/// # Safety
/// C `dup`.
#[no_mangle]
pub unsafe extern "C" fn dup(fd: c_int) -> c_int {
    let n = real!("dup", unsafe extern "C" fn(c_int) -> c_int)(fd);
    track_dup(fd, n);
    n
}

/// # Safety
/// C `dup2`.
#[no_mangle]
pub unsafe extern "C" fn dup2(old: c_int, new: c_int) -> c_int {
    if ANY.load(Ordering::Acquire) && old != new {
        drop(remove(new));
    }
    let n = real!("dup2", unsafe extern "C" fn(c_int, c_int) -> c_int)(old, new);
    if n != old {
        track_dup(old, n);
    }
    n
}

/// # Safety
/// C `dup3`.
#[no_mangle]
pub unsafe extern "C" fn dup3(old: c_int, new: c_int, flags: c_int) -> c_int {
    if ANY.load(Ordering::Acquire) {
        drop(remove(new));
    }
    let n = real!("dup3", unsafe extern "C" fn(c_int, c_int, c_int) -> c_int)(old, new, flags);
    track_dup(old, n);
    n
}

unsafe fn fcntl_with(name: &'static str, fd: c_int, cmd: c_int, arg: c_ulong) -> c_int {
    let n = if name == "fcntl64" {
        real!(
            "fcntl64",
            unsafe extern "C" fn(c_int, c_int, c_ulong) -> c_int
        )(fd, cmd, arg)
    } else if name == "__fcntl_time64" {
        real!(
            "__fcntl_time64",
            unsafe extern "C" fn(c_int, c_int, c_ulong) -> c_int
        )(fd, cmd, arg)
    } else {
        real!(
            "fcntl",
            unsafe extern "C" fn(c_int, c_int, c_ulong) -> c_int
        )(fd, cmd, arg)
    };
    if cmd == libc::F_DUPFD || cmd == libc::F_DUPFD_CLOEXEC {
        track_dup(fd, n);
    }
    n
}

/// # Safety
/// C `fcntl` (one word argument, as every command Mesa and libdrm use).
#[no_mangle]
pub unsafe extern "C" fn fcntl(fd: c_int, cmd: c_int, arg: c_ulong) -> c_int {
    fcntl_with("fcntl", fd, cmd, arg)
}

/// # Safety
/// glibc's `fcntl` for programs built with 64-bit time on 32-bit ARM.
#[no_mangle]
pub unsafe extern "C" fn __fcntl_time64(fd: c_int, cmd: c_int, arg: c_ulong) -> c_int {
    fcntl_with("__fcntl_time64", fd, cmd, arg)
}

/// # Safety
/// C `fcntl64` (32-bit C libraries with 64-bit file offsets).
#[no_mangle]
pub unsafe extern "C" fn fcntl64(fd: c_int, cmd: c_int, arg: c_ulong) -> c_int {
    fcntl_with("fcntl64", fd, cmd, arg)
}

/// A map of a buffer through the node: dma-buf buffers are mapped through their own
/// descriptor (the vendor driver does not map memory bound from a dma-buf); the vendor's own
/// allocations go to the node as they are.
fn redirect(fd: c_int, off: i64) -> Option<c_int> {
    let n = node(fd)?;
    let off = u64::try_from(off).ok()?;
    n.map_target(off).map(|(dma, _)| dma)
}

/// # Safety
/// C `mmap`.
#[no_mangle]
#[allow(clippy::useless_conversion)] // off_t is 32 bits on ARMv7
pub unsafe extern "C" fn mmap(
    addr: *mut c_void,
    len: usize,
    prot: c_int,
    flags: c_int,
    fd: c_int,
    off: libc::off_t,
) -> *mut c_void {
    let m = real!(
        "mmap64",
        unsafe extern "C" fn(*mut c_void, usize, c_int, c_int, c_int, i64) -> *mut c_void
    );
    match redirect(fd, i64::from(off) & 0xffff_ffff) {
        Some(dma) => m(addr, len, prot, flags, dma, 0),
        None => real!(
            "mmap",
            unsafe extern "C" fn(
                *mut c_void,
                usize,
                c_int,
                c_int,
                c_int,
                libc::off_t,
            ) -> *mut c_void
        )(addr, len, prot, flags, fd, off),
    }
}

/// # Safety
/// C `mmap64`.
#[no_mangle]
pub unsafe extern "C" fn mmap64(
    addr: *mut c_void,
    len: usize,
    prot: c_int,
    flags: c_int,
    fd: c_int,
    off: i64,
) -> *mut c_void {
    let m = real!(
        "mmap64",
        unsafe extern "C" fn(*mut c_void, usize, c_int, c_int, c_int, i64) -> *mut c_void
    );
    match redirect(fd, off) {
        Some(dma) => m(addr, len, prot, flags, dma, 0),
        None => m(addr, len, prot, flags, fd, off),
    }
}

// ---- libdrm's device description ----
//
// Mesa asks libdrm what device a descriptor is (`drmGetDevice2`: bus, nodes); libdrm reads that
// from sysfs, where `/dev/mali` is no DRM device. For a node the interposer answers itself: a
// platform device with a render node and the Mali-400's compatible string.

const DRM_NODE_RENDER: usize = 2;
const DRM_NODE_MAX: usize = 3;
const DRM_BUS_PLATFORM: c_int = 2;

#[repr(C)]
pub struct DrmDevice {
    nodes: *mut *mut c_char,
    available_nodes: c_int,
    bustype: c_int,
    businfo: *mut c_void,
    deviceinfo: *mut c_void,
}

/// The descriptions handed out, as addresses, so `drmFreeDevice` knows its own.
fn ours() -> &'static Mutex<std::collections::HashSet<usize>> {
    static S: OnceLock<Mutex<std::collections::HashSet<usize>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

fn leak_cstr(s: &str) -> *mut c_char {
    std::ffi::CString::new(s).expect("no NUL").into_raw()
}

fn new_device() -> *mut DrmDevice {
    // SAFETY: plain C allocations that libdrm's users only read.
    unsafe {
        let render = std::ffi::CStr::from_ptr(node_path())
            .to_string_lossy()
            .into_owned();
        let nodes =
            libc::calloc(DRM_NODE_MAX, std::mem::size_of::<*mut c_char>()).cast::<*mut c_char>();
        *nodes.add(DRM_NODE_RENDER) = leak_cstr(&render);
        // businfo: `char fullname[512]`
        let bus = libc::calloc(1, 512).cast::<c_char>();
        let name = b"10091000.gpu";
        std::ptr::copy_nonoverlapping(name.as_ptr().cast::<c_char>(), bus, name.len());
        // deviceinfo: `char **compatible`, ending with NULL
        let compatible = libc::calloc(2, std::mem::size_of::<*mut c_char>()).cast::<*mut c_char>();
        *compatible = leak_cstr("arm,mali-400");
        let info =
            libc::calloc(1, std::mem::size_of::<*mut *mut c_char>()).cast::<*mut *mut c_char>();
        *info = compatible;
        let dev = libc::calloc(1, std::mem::size_of::<DrmDevice>()).cast::<DrmDevice>();
        (*dev).nodes = nodes;
        (*dev).available_nodes = 1 << DRM_NODE_RENDER;
        (*dev).bustype = DRM_BUS_PLATFORM;
        (*dev).businfo = bus.cast();
        (*dev).deviceinfo = info.cast();
        if let Ok(mut s) = ours().lock() {
            s.insert(dev as usize);
        }
        dev
    }
}

fn node_path() -> *const c_char {
    // SAFETY: getenv reads the environment.
    let want = unsafe { libc::getenv(c"ULTAR_MALI_NODE".as_ptr()) };
    if want.is_null() {
        c"/dev/dri/renderD128".as_ptr()
    } else {
        want
    }
}

/// # Safety
/// libdrm's `drmGetDevice2`.
#[no_mangle]
pub unsafe extern "C" fn drmGetDevice2(
    fd: c_int,
    flags: u32,
    device: *mut *mut DrmDevice,
) -> c_int {
    if node(fd).is_some() && !device.is_null() {
        *device = new_device();
        return 0;
    }
    drm_real!(
        "drmGetDevice2",
        unsafe extern "C" fn(c_int, u32, *mut *mut DrmDevice) -> c_int
    )(fd, flags, device)
}

/// # Safety
/// libdrm's `drmGetDevice`.
#[no_mangle]
pub unsafe extern "C" fn drmGetDevice(fd: c_int, device: *mut *mut DrmDevice) -> c_int {
    if node(fd).is_some() && !device.is_null() {
        *device = new_device();
        return 0;
    }
    drm_real!(
        "drmGetDevice",
        unsafe extern "C" fn(c_int, *mut *mut DrmDevice) -> c_int
    )(fd, device)
}

/// # Safety
/// libdrm's `drmFreeDevice`.
#[no_mangle]
pub unsafe extern "C" fn drmFreeDevice(device: *mut *mut DrmDevice) {
    if device.is_null() || (*device).is_null() {
        return;
    }
    let mine = ours()
        .lock()
        .map(|mut s| s.remove(&(*device as usize)))
        .unwrap_or(false);
    if mine {
        // The strings stay (a few bytes per call); the blocks go.
        let d = *device;
        libc::free((*d).nodes.cast());
        libc::free((*d).businfo);
        libc::free((*d).deviceinfo);
        libc::free(d.cast());
        *device = std::ptr::null_mut();
        return;
    }
    drm_real!("drmFreeDevice", unsafe extern "C" fn(*mut *mut DrmDevice))(device)
}

/// # Safety
/// libdrm's `drmGetNodeTypeFromFd`: a node is a render node.
#[no_mangle]
pub unsafe extern "C" fn drmGetNodeTypeFromFd(fd: c_int) -> c_int {
    if node(fd).is_some() {
        return DRM_NODE_RENDER as c_int;
    }
    drm_real!("drmGetNodeTypeFromFd", unsafe extern "C" fn(c_int) -> c_int)(fd)
}

/// # Safety
/// libdrm's `drmGetRenderDeviceNameFromFd`.
#[no_mangle]
pub unsafe extern "C" fn drmGetRenderDeviceNameFromFd(fd: c_int) -> *mut c_char {
    if node(fd).is_some() {
        return libc::strdup(node_path());
    }
    drm_real!(
        "drmGetRenderDeviceNameFromFd",
        unsafe extern "C" fn(c_int) -> *mut c_char
    )(fd)
}

/// # Safety
/// libdrm's `drmGetDeviceNameFromFd2`.
#[no_mangle]
pub unsafe extern "C" fn drmGetDeviceNameFromFd2(fd: c_int) -> *mut c_char {
    if node(fd).is_some() {
        return libc::strdup(node_path());
    }
    drm_real!(
        "drmGetDeviceNameFromFd2",
        unsafe extern "C" fn(c_int) -> *mut c_char
    )(fd)
}

/// # Safety
/// libdrm's `drmGetDevices2`: the devices of the system and, while the preload is in, the
/// emulated render node (EGL lists its devices with this and looks the node up among them).
#[no_mangle]
pub unsafe extern "C" fn drmGetDevices2(
    flags: u32,
    devices: *mut *mut DrmDevice,
    max: c_int,
) -> c_int {
    let n = drm_real!(
        "drmGetDevices2",
        unsafe extern "C" fn(u32, *mut *mut DrmDevice, c_int) -> c_int
    )(flags, devices, max);
    let n = n.max(0);
    if devices.is_null() {
        return n + 1;
    }
    if n < max {
        *devices.add(n as usize) = new_device();
        return n + 1;
    }
    n
}

/// # Safety
/// libdrm's `drmFreeDevices`.
#[no_mangle]
pub unsafe extern "C" fn drmFreeDevices(devices: *mut *mut DrmDevice, count: c_int) {
    if devices.is_null() {
        return;
    }
    for i in 0..count.max(0) as usize {
        drmFreeDevice(devices.add(i));
    }
}
