//! Bluetooth bridge of a device handle: the USB Bluetooth controller behind a USB host controller's
//! driver process (`ultar-usbtreiber`) is served at `/dev/ultar/hciN` (`svcdev/hci.rs`), which
//! stays in the kernel with its right, its single opener and its rules (one H4 record per call,
//! no vendor commands). The node number is one the kernel's own driver (`drivers/gen_xhci/bt.rs`)
//! does not use; it keeps it while no process drives the controller.
//!
//! The process announces the controller (`UPCI_HCI_ATTACH`, returns the node number), hands over
//! every event and ACL packet the controller sent (`UPCI_HCI_DELIVER`), fetches every command and
//! ACL packet the program wrote (`UPCI_HCI_FETCH`) and takes the controller away when it is
//! unplugged (`UPCI_HCI_DETACH`). Bit 59 of the handle's `read` mask: a record waits for the
//! process, or a program opened or closed the node.
//!
//! The kernel checks both directions: a delivered record must be a whole event (`0x04`, code,
//! length, parameters) or whole ACL data (at most [`bt::MAX_ACL_DATA`] octets); a written one is
//! checked by the node (`bt::valid`, no vendor commands) before it is queued. Both queues are
//! bounded: records the program does not read are dropped and counted, a program that writes
//! faster than the process sends gets `EAGAIN`. When the process dies the node stays, but a
//! program that held it reads `ENODEV` and opens it again once the next process drives it.

use super::super::{EAGAIN, EBUSY, EFAULT, EINVAL, ENODEV};
use super::{key, Bound, EACCES, PENDING};
use crate::drivers::gen_xhci::bt;
use crate::proc;
use crate::syscall::with;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

/// Announces the controller of this handle; returns its node number.
pub const UPCI_HCI_ATTACH: u64 = 0x5550_431b;
/// A record from the controller; argument: the address of `[address: u64, length: u64]`.
pub const UPCI_HCI_DELIVER: u64 = 0x5550_431c;
/// The next record for the controller into `[address: u64, capacity: u64]`: its length,
/// `EAGAIN` if there is none, `EINVAL` if it does not fit (it stays).
pub const UPCI_HCI_FETCH: u64 = 0x5550_431d;
/// The controller is gone (unplugged): its node goes.
pub const UPCI_HCI_DETACH: u64 = 0x5550_431e;
/// Bit of the `read` mask: a record waits for the process, or the node was opened or closed.
pub const HCI_BIT: u64 = 1 << 59;
/// Records the program wrote and the process did not fetch yet.
const OUT_RECORDS: usize = 64;

/// The controller behind a driver process.
struct Controller {
    /// Serial number (an open descriptor holds it; never reused).
    serial: u64,
    /// Node number (`hciN`).
    index: u8,
    /// `bus << 8 | device << 3 | function` of the host controller.
    addr: u16,
    id: String,
    /// Slot of the handle that drives the controller, plus one; 0: nobody.
    holder: AtomicUsize,
    /// A program holds the node.
    open: AtomicBool,
    /// From the controller (for the program), its size in octets; to the controller.
    inq: Mutex<(VecDeque<Vec<u8>>, usize)>,
    outq: Mutex<VecDeque<Vec<u8>>>,
    /// Records passed each way, dropped (the program did not read), refused (malformed).
    up: AtomicU64,
    down: AtomicU64,
    dropped: AtomicU64,
    refused: AtomicU64,
}

impl Controller {
    /// Tells the driver process that something changed.
    fn nudge(&self) {
        let h = self.holder.load(Ordering::Acquire);
        if h != 0 {
            PENDING[h - 1].fetch_or(HCI_BIT, Ordering::AcqRel);
            key(h - 1).changed(crate::kernspeed::Src::Geraet);
        }
    }

    fn clear(&self) {
        *self.inq.lock() = (VecDeque::new(), 0);
        self.outq.lock().clear();
    }
}

static CONTROLLER: Mutex<Option<Arc<Controller>>> = Mutex::new(None);
static SERIAL: AtomicU64 = AtomicU64::new(1);

fn controller() -> Option<Arc<Controller>> {
    CONTROLLER.lock().clone()
}

/// The controller with serial number `serial`, if it is still there.
fn this(serial: u64) -> Option<Arc<Controller>> {
    controller().filter(|c| c.serial == serial)
}

/// Readers of the node may look again.
fn wake_readers() {
    crate::waitkey::Key::BLUETOOTH.changed(crate::kernspeed::Src::Bluetooth);
    proc::device_wake();
}

// ------------------------------------------------------------------ the node's side

/// Node number of the bridged controller (it exists also while its process restarts).
pub fn index() -> Option<u8> {
    CONTROLLER.lock().as_ref().map(|c| c.index)
}

/// Opens node `index` for one program: its serial number; `None`: not the bridge's node.
pub fn open(index: u8) -> Option<Result<u64, i64>> {
    let c = controller().filter(|c| c.index == index)?;
    if c.holder.load(Ordering::Acquire) == 0 {
        return Some(Err(-ENODEV));
    }
    if c.open.swap(true, Ordering::AcqRel) {
        return Some(Err(-EBUSY));
    }
    c.clear();
    c.nudge();
    Some(Ok(c.serial))
}

/// The program let go.
pub fn close(serial: u64) {
    if let Some(c) = this(serial) {
        if c.dropped.load(Ordering::Relaxed) > 0 {
            crate::kprintln!("[bt] hci{} (treiberprozess): {} records dropped while open", c.index, c.dropped.load(Ordering::Relaxed));
        }
        c.open.store(false, Ordering::Release);
        c.clear();
        c.nudge();
    }
}

/// The next record from the controller; `Ok(None)`: none yet; `Err`: the controller left.
pub fn take(serial: u64) -> Result<Option<Vec<u8>>, ()> {
    let c = this(serial).ok_or(())?;
    let mut q = c.inq.lock();
    let r = q.0.pop_front();
    if let Some(r) = &r {
        q.1 -= r.len();
    }
    Ok(r)
}

/// Puts a record back in front (the reader's buffer was too small).
pub fn untake(serial: u64, rec: Vec<u8>) {
    if let Some(c) = this(serial) {
        let mut q = c.inq.lock();
        q.1 += rec.len();
        q.0.push_front(rec);
    }
}

/// Whether a read would not wait (a record is there, or the controller left).
pub fn ready(serial: u64) -> bool {
    this(serial).is_none_or(|c| !c.inq.lock().0.is_empty())
}

/// Queues one checked record for the controller: `Ok`, or the error of the write.
pub fn send(serial: u64, rec: Vec<u8>) -> Result<(), i64> {
    let c = this(serial).ok_or(-ENODEV)?;
    if c.holder.load(Ordering::Acquire) == 0 {
        return Err(-crate::svcdev::EIO);
    }
    {
        let mut q = c.outq.lock();
        if q.len() >= OUT_RECORDS {
            return Err(-EAGAIN);
        }
        q.push_back(rec);
    }
    c.nudge();
    Ok(())
}

// ------------------------------------------------------------------ the process's side

/// A controller nobody drives yet, with a serial number of its own.
fn fresh(index: u8, addr: u16, id: String) -> Arc<Controller> {
    Arc::new(Controller {
        serial: SERIAL.fetch_add(1, Ordering::Relaxed),
        index,
        addr,
        id,
        holder: AtomicUsize::new(0),
        open: AtomicBool::new(false),
        inq: Mutex::new((VecDeque::new(), 0)),
        outq: Mutex::new(VecDeque::new()),
        up: AtomicU64::new(0),
        down: AtomicU64::new(0),
        dropped: AtomicU64::new(0),
        refused: AtomicU64::new(0),
    })
}

/// The controller the handle `b` drives.
fn of(b: &Bound) -> Option<Arc<Controller>> {
    controller().filter(|c| c.holder.load(Ordering::Acquire) == b.slot + 1)
}

fn attach(b: &Bound) -> i64 {
    // only a USB host controller (class 0c, subclass 03) has a Bluetooth controller behind it
    if (b.dev.class, b.dev.subclass) != (0x0c, 0x03) {
        return -EACCES;
    }
    let addr = (b.dev.bus as u16) << 8 | (b.dev.dev as u16) << 3 | b.dev.func as u16;
    let mut slot = CONTROLLER.lock();
    let c = match slot.as_ref() {
        Some(c) if c.addr != addr => return -EBUSY,
        Some(c) => c.clone(),
        None => {
            let Some(index) = bt::reserve() else { return -EBUSY };
            let c = fresh(index, addr, b.dev.id());
            *slot = Some(c.clone());
            c
        }
    };
    drop(slot);
    if c.holder.compare_exchange(0, b.slot + 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return -EBUSY;
    }
    crate::kprintln!("[pci-griff] {} -> /dev/ultar/hci{} (treiberprozess, bluetoothbruecke)", b.dev.id(), c.index);
    // records written while no process drove the controller are gone with the old process
    c.outq.lock().clear();
    i64::from(c.index)
}

/// Whether `rec` is one whole H4 record a controller sends: an event or ACL data.
pub fn from_controller(rec: &[u8]) -> bool {
    match rec.split_first() {
        Some((&bt::H4_EVENT, p)) => p.len() >= 2 && p.len() == 2 + p[1] as usize,
        Some((&bt::H4_ACL, _)) => bt::valid(rec),
        _ => false,
    }
}

/// `[address, length]` at `arg` in the process.
fn pair(arg: u64) -> Option<(u64, usize)> {
    let head = with(|p| proc::read_user(p.space(), arg, 16)).flatten()?;
    let word = |at: usize| head.get(at..at + 8).map_or(0, |w| u64::from_le_bytes(w.try_into().unwrap_or([0; 8])));
    Some((word(0), word(8) as usize))
}

fn deliver(c: &Controller, arg: u64) -> i64 {
    let Some((buf, len)) = pair(arg) else { return -EFAULT };
    if !(3..=1 + 4 + bt::MAX_ACL_DATA).contains(&len) {
        c.refused.fetch_add(1, Ordering::Relaxed);
        return -EINVAL;
    }
    let Some(rec) = with(|p| proc::read_user(p.space(), buf, len)).flatten() else { return -EFAULT };
    if !from_controller(&rec) {
        c.refused.fetch_add(1, Ordering::Relaxed);
        return -EINVAL;
    }
    if !c.open.load(Ordering::Acquire) {
        return len as i64;
    }
    {
        let mut q = c.inq.lock();
        if q.0.len() >= bt::MAX_RECORDS || q.1 + len > bt::MAX_BYTES {
            c.dropped.fetch_add(1, Ordering::Relaxed);
            return len as i64;
        }
        q.1 += len;
        q.0.push_back(rec);
    }
    c.up.fetch_add(1, Ordering::Relaxed);
    wake_readers();
    len as i64
}

fn fetch(c: &Controller, arg: u64) -> i64 {
    let Some((buf, cap)) = pair(arg) else { return -EFAULT };
    let Some(rec) = c.outq.lock().pop_front() else { return -EAGAIN };
    let ok = rec.len() <= cap && with(|p| proc::write_user(p.space(), buf, &rec)).unwrap_or(false);
    if !ok {
        let e = if rec.len() > cap { -EINVAL } else { -EFAULT };
        c.outq.lock().push_front(rec);
        return e;
    }
    c.down.fetch_add(1, Ordering::Relaxed);
    rec.len() as i64
}

/// The bridge's `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    if req == UPCI_HCI_ATTACH {
        return Some(attach(b));
    }
    if !matches!(req, UPCI_HCI_DELIVER | UPCI_HCI_FETCH | UPCI_HCI_DETACH) {
        return None;
    }
    let Some(c) = of(b) else { return Some(-ENODEV) };
    Some(match req {
        UPCI_HCI_DELIVER => deliver(&c, arg),
        UPCI_HCI_FETCH => fetch(&c, arg),
        _ => {
            // the node goes; a program that holds it reads ENODEV (the serial is no longer found)
            let mut slot = CONTROLLER.lock();
            if slot.as_ref().is_some_and(|x| Arc::ptr_eq(x, &c)) {
                *slot = None;
                bt::unreserve(c.index);
            }
            drop(slot);
            crate::kprintln!("[pci-griff] {} -> bluetooth hci{} abgemeldet", b.dev.id(), c.index);
            wake_readers();
            0
        }
    })
}

/// The handle in `slot` is gone: its controller waits without driver under a new serial number,
/// so a program that held the node reads `ENODEV` and opens it again (the next process starts
/// the controller afresh: what the program set up in it is gone).
pub fn detach(slot: usize) {
    let mut g = CONTROLLER.lock();
    let Some(c) = g.as_ref().filter(|c| c.holder.load(Ordering::Acquire) == slot + 1).cloned() else { return };
    *g = Some(fresh(c.index, c.addr, c.id.clone()));
    drop(g);
    c.holder.store(0, Ordering::Release);
    c.clear();
    wake_readers();
}

/// Line of `/proc/ultar/pci-griffe` for the Bluetooth controller behind a driver process.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    if let Some(c) = controller() {
        let state = match (c.holder.load(Ordering::Acquire) != 0, c.open.load(Ordering::Acquire)) {
            (false, _) => "ohne-treiber",
            (true, false) => "bereit",
            (true, true) => "offen",
        };
        let _ = writeln!(
            out,
            "bluetooth {} hci{} {state} hoch:{} runter:{} verworfen:{} abgelehnt:{}",
            c.id,
            c.index,
            c.up.load(Ordering::Relaxed),
            c.down.load(Ordering::Relaxed),
            c.dropped.load(Ordering::Relaxed),
            c.refused.load(Ordering::Relaxed)
        );
    }
}
