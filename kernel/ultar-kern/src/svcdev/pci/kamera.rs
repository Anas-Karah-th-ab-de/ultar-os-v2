//! Camera bridge of a device handle: the USB camera behind a USB host controller's driver process
//! (`ultar-usbtreiber`) gives its pictures to the node `/dev/ultar/kamera` (`svcdev/kamera.rs`),
//! which stays in the kernel with its right, its single opener and its rules (one whole picture per
//! read, only the newest one). The kernel's own camera driver (`drivers/gen_xhci/uvc.rs`) goes
//! first: the bridge serves the node only while no camera of the kernel is there.
//!
//! The process announces the camera (`UPCI_CAM_ATTACH`, argument: the small and the full picture
//! size for the device list), asks whether a program holds the node and which picture it wants
//! (`UPCI_CAM_STATE`), hands over every finished picture (`UPCI_CAM_DELIVER`) and takes the
//! camera away when it is unplugged (`UPCI_CAM_DETACH`). Bit 60 of the handle's `read` mask: a
//! program opened or closed the node.
//!
//! What crosses is the picture as the camera made it: the kernel checks the length (at most
//! [`MAX_PICTURE`]) and the JPEG start, or the head of an uncompressed one, nothing else; the program reading it (the
//! camera service) decodes it. The camera outlives its process: while nobody drives it the node stays and `open`
//! gives `ENODEV`.

use super::super::{EBUSY, EFAULT, EINVAL, ENODEV};
use super::{key, Bound, EACCES, PENDING};
use crate::proc;
use crate::syscall::with;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, AtomicU8, AtomicUsize, Ordering};
use spin::Mutex;

/// Announces the camera of this handle; argument: `small width | small height << 16 | full
/// width << 32 | full height << 48`.
pub const UPCI_CAM_ATTACH: u64 = 0x5550_4317;
/// Returns 0 while no program holds the node, 1 for the small picture, 2 for the full one.
pub const UPCI_CAM_STATE: u64 = 0x5550_4318;
/// A finished picture; argument: the address of `[address: u64, length: u64]` in the process.
pub const UPCI_CAM_DELIVER: u64 = 0x5550_4319;
/// The camera is gone (unplugged): its node goes.
pub const UPCI_CAM_DETACH: u64 = 0x5550_431a;
/// Bit of the `read` mask: a program opened or closed the node.
pub const CAM_BIT: u64 = 1 << 60;
/// Largest picture taken (as the kernel's driver).
pub const MAX_PICTURE: usize = ultar_uvc::PICTURE_MAX;

/// Why the node cannot be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No camera, or no process drives it now.
    Gone,
    /// A program holds it.
    Busy,
}

/// The camera behind a driver process.
struct Camera {
    /// Serial number (an open descriptor holds it; never reused).
    serial: u64,
    /// `bus << 8 | device << 3 | function` of the host controller.
    addr: u16,
    id: String,
    /// Slot of the handle that drives the camera, plus one; 0: nobody.
    holder: AtomicUsize,
    /// 0: closed, 1: the small picture, 2: the full picture.
    want: AtomicU8,
    /// The newest picture and its number; the number the reader took last.
    picture: Mutex<(u64, Option<Vec<u8>>)>,
    taken: AtomicU64,
    /// Picture sizes the process named, for the device list.
    sizes: AtomicU64,
    /// Pictures delivered and refused (too large, neither a JPEG nor a whole uncompressed one).
    pictures: AtomicU64,
    refused: AtomicU64,
}

impl Camera {
    /// Tells the driver process that something changed.
    fn nudge(&self) {
        let h = self.holder.load(Ordering::Acquire);
        if h != 0 {
            PENDING[h - 1].fetch_or(CAM_BIT, Ordering::AcqRel);
            key(h - 1).changed(crate::kernspeed::Src::Geraet);
        }
    }
}

static CAMERA: Mutex<Option<Arc<Camera>>> = Mutex::new(None);
static SERIAL: AtomicU64 = AtomicU64::new(1);

fn camera() -> Option<Arc<Camera>> {
    CAMERA.lock().clone()
}

/// The camera with serial number `serial`, if it is still there.
fn this(serial: u64) -> Option<Arc<Camera>> {
    camera().filter(|c| c.serial == serial)
}

/// Readers of the node may look again.
fn wake_readers() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    crate::socket::bump_paced(&LAST, 0, crate::waitkey::Key::CAMERA, crate::kernspeed::Src::Camera);
    proc::device_wake();
}

// ------------------------------------------------------------------ the node's side

/// Whether a camera announced itself (the node exists, also while its process restarts).
pub fn present() -> bool {
    CAMERA.lock().is_some()
}

/// Opens the camera for one program (`full`: the full picture): its serial number.
pub fn open(full: bool) -> Result<u64, Refused> {
    let c = camera().ok_or(Refused::Gone)?;
    if c.holder.load(Ordering::Acquire) == 0 {
        return Err(Refused::Gone);
    }
    let want = if full { 2 } else { 1 };
    if c.want.compare_exchange(0, want, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Err(Refused::Busy);
    }
    *c.picture.lock() = (0, None);
    c.taken.store(0, Ordering::Release);
    c.nudge();
    Ok(c.serial)
}

/// The program let go: the process stops the stream.
pub fn close(serial: u64) {
    if let Some(c) = this(serial) {
        c.want.store(0, Ordering::Release);
        *c.picture.lock() = (0, None);
        c.nudge();
    }
}

/// The newest picture not taken yet; `Ok(None)`: none yet; `Err`: the camera left.
pub fn take(serial: u64) -> Result<Option<Vec<u8>>, ()> {
    let c = this(serial).ok_or(())?;
    let mut p = c.picture.lock();
    if p.0 <= c.taken.load(Ordering::Acquire) {
        return Ok(None);
    }
    c.taken.store(p.0, Ordering::Release);
    Ok(p.1.take())
}

/// Whether a read would not wait (a new picture is there, or the camera left).
pub fn ready(serial: u64) -> bool {
    this(serial).is_none_or(|c| c.picture.lock().0 > c.taken.load(Ordering::Acquire))
}

// ------------------------------------------------------------------ the process's side

/// The camera the handle `b` drives.
fn of(b: &Bound) -> Option<Arc<Camera>> {
    camera().filter(|c| c.holder.load(Ordering::Acquire) == b.slot + 1)
}

fn attach(b: &Bound, arg: u64) -> i64 {
    // only a USB host controller (class 0c, subclass 03) has a camera behind it
    if (b.dev.class, b.dev.subclass) != (0x0c, 0x03) {
        return -EACCES;
    }
    let addr = (b.dev.bus as u16) << 8 | (b.dev.dev as u16) << 3 | b.dev.func as u16;
    let mut slot = CAMERA.lock();
    let c = match slot.as_ref() {
        Some(c) if c.addr != addr => return -EBUSY,
        Some(c) => c.clone(),
        None => {
            let c = Arc::new(Camera {
                serial: SERIAL.fetch_add(1, Ordering::Relaxed),
                addr,
                id: b.dev.id(),
                holder: AtomicUsize::new(0),
                want: AtomicU8::new(0),
                picture: Mutex::new((0, None)),
                taken: AtomicU64::new(0),
                sizes: AtomicU64::new(0),
                pictures: AtomicU64::new(0),
                refused: AtomicU64::new(0),
            });
            *slot = Some(c.clone());
            c
        }
    };
    drop(slot);
    if c.holder.compare_exchange(0, b.slot + 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return -EBUSY;
    }
    c.sizes.store(arg, Ordering::Relaxed);
    crate::kprintln!(
        "[pci-griff] {} -> /dev/ultar/kamera ({}x{}, voll {}x{}, treiberprozess, kamerabruecke)",
        b.dev.id(),
        arg & 0xffff,
        arg >> 16 & 0xffff,
        arg >> 32 & 0xffff,
        arg >> 48
    );
    // a program that held the node across a restart: the new process starts the stream
    if c.want.load(Ordering::Acquire) != 0 {
        c.nudge();
    }
    0
}

fn deliver(c: &Camera, arg: u64) -> i64 {
    let Some(head) = with(|p| proc::read_user(p.space(), arg, 16)).flatten() else { return -EFAULT };
    let word = |at: usize| head.get(at..at + 8).map_or(0, |w| u64::from_le_bytes(w.try_into().unwrap_or([0; 8])));
    let (buf, len) = (word(0), word(8) as usize);
    if !(4..=MAX_PICTURE).contains(&len) {
        c.refused.fetch_add(1, Ordering::Relaxed);
        return -EINVAL;
    }
    if c.want.load(Ordering::Acquire) == 0 {
        return len as i64;
    }
    let Some(pic) = with(|p| proc::read_user(p.space(), buf, len)).flatten() else { return -EFAULT };
    if !ultar_uvc::usable(&pic) {
        c.refused.fetch_add(1, Ordering::Relaxed);
        return -EINVAL;
    }
    let n = c.pictures.fetch_add(1, Ordering::Relaxed) + 1;
    *c.picture.lock() = (n, Some(pic));
    wake_readers();
    len as i64
}

/// The bridge's `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    if req == UPCI_CAM_ATTACH {
        return Some(attach(b, arg));
    }
    if !matches!(req, UPCI_CAM_STATE | UPCI_CAM_DELIVER | UPCI_CAM_DETACH) {
        return None;
    }
    let Some(c) = of(b) else { return Some(-ENODEV) };
    Some(match req {
        UPCI_CAM_DELIVER => deliver(&c, arg),
        UPCI_CAM_DETACH => {
            // the node goes; a program that holds it reads ENODEV (the serial is no longer found)
            let mut slot = CAMERA.lock();
            if slot.as_ref().is_some_and(|x| Arc::ptr_eq(x, &c)) {
                *slot = None;
            }
            drop(slot);
            crate::kprintln!("[pci-griff] {} -> kamera abgemeldet", b.dev.id());
            wake_readers();
            0
        }
        _ => i64::from(c.want.load(Ordering::Acquire)),
    })
}

/// The handle in `slot` is gone: its camera waits without driver.
pub fn detach(slot: usize) {
    if let Some(c) = camera() {
        if c.holder.compare_exchange(slot + 1, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            *c.picture.lock() = (0, None);
        }
    }
}

/// Line of `/proc/ultar/pci-griffe` for the camera behind a driver process.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    if let Some(c) = camera() {
        let state = match (c.holder.load(Ordering::Acquire) != 0, c.want.load(Ordering::Acquire)) {
            (false, _) => "ohne-treiber",
            (true, 0) => "bereit",
            (true, _) => "laeuft",
        };
        let _ = writeln!(
            out,
            "kamera {} {state} bilder:{} abgelehnt:{}",
            c.id,
            c.pictures.load(Ordering::Relaxed),
            c.refused.load(Ordering::Relaxed)
        );
    }
}
