//! Driver programs the kernel carries in its own image.
//!
//! A disk controller that is handed to a driver process (`drivers::user_mode`) has no driver in
//! the kernel. If the boot disk hangs on it, the driver's program cannot come from that disk. So
//! the kernel carries the block driver (feature `startplatte`): a static program inside the
//! kernel's image - signed and measured with it, never read from a medium. It is started for
//! every such controller before the file systems are looked for, with the one right
//! `DEVICE_HANDLE` and a device window of that controller's id, like any driver process.
//!
//! A controller whose process does not announce a disk in [`START_MS`] gets the kernel's own
//! driver after all (the start goes on; the log says so).
//!
//! The file systems hang on that process. If it ends, a new one cannot simply be started: a
//! program's start looks up paths, and a request that waits for the disk holds the file systems'
//! locks. So every controller has a second process that stands by (`--ersatz`): started and
//! through with everything a start needs, its node open, it only tries to bind the device now and
//! then. When the driver ends, the device is free, the one standing by binds it with calls on its
//! handle alone - a waiting request runs it on its own processor until the disk is back
//! (`svcdev/pci/block.rs`, `proc::lend`). The scheduler then starts the next one to stand by
//! ([`watch`]), at most [`RESTARTS`] times a minute.

use super::*;

#[cfg(feature = "startplatte")]
static BLOCK_DRIVER: &[u8] = include_bytes!(env!("ULTAR_BLOCKTREIBER"));
#[cfg(not(feature = "startplatte"))]
static BLOCK_DRIVER: &[u8] = &[];

const NAME: &str = "ultar-blocktreiber";
/// What `/proc/self/exe` says (no file; the C library wants an absolute path there).
const EXE: &str = "/kern/ultar-blocktreiber";
/// Time a carried driver has to announce its disk at the start.
const START_MS: u64 = 8_000;
/// Time the process that stands by has for its own start.
const SPARE_MS: u64 = 2_000;
/// New processes to stand by, per controller and minute.
const RESTARTS: u32 = 5;
/// How often the scheduler looks at the kept drivers without being asked.
const LOOK_MS: u64 = 2_000;

/// A controller the kernel started the block driver for.
struct Kept {
    /// `bus << 8 | device << 3 | function`.
    addr: u16,
    id: u32,
    arg: Option<&'static str>,
    /// The driver, and the process that stands by for it (0: none).
    pid: u64,
    spare: u64,
    /// Start of the minute the restarts are counted in, and their number.
    since: u64,
    count: u32,
}

static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
/// Set while the scheduler has to look at the kept drivers (cheap look for the scheduler).
static LOOK: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// When the scheduler last looked without being asked (ms since the start).
static LOOKED: AtomicU64 = AtomicU64::new(0);

/// Whether the kernel carries the block driver.
pub fn carried() -> bool {
    !BLOCK_DRIVER.is_empty()
}

/// The driver's argument for a mass-storage controller; `None`: the carried driver has none for it.
fn kind(d: &crate::pci::PciDev) -> Option<Option<&'static str>> {
    match (d.class, d.subclass, d.prog_if) {
        (0x01, 0x08, 0x02) => Some(Some("--nvme")),
        (0x01, 0x06, 0x01) => Some(Some("--ahci")),
        _ if d.vendor == 0x1af4 && matches!(d.device, 0x1042 | 0x1001) => Some(None),
        _ => None,
    }
}

/// A process of the carried driver that binds the controller `id` as soon as it is free.
fn spawn(id: u32, arg: Option<&'static str>) -> core::result::Result<u64, String> {
    let argv = [NAME, "--ersatz"].into_iter().chain(arg).map(String::from).collect();
    crate::proc::spawn_treiber_image(BLOCK_DRIVER, EXE, argv, crate::svcdev::pci::DeviceWindow::of([id, 0]))
}

/// Ends the process `pid` and lets the scheduler clear it away (its handle frees the device).
fn end(pid: u64) {
    kill_group(&mut PROCS.lock(), pid, 9);
    for _ in 0..4 {
        hintergrund_schritt();
    }
}

fn alive(pid: u64) -> bool {
    pid != 0 && PROCS.lock().iter().any(|p| p.pid == pid && !matches!(p.state, State::Zombie(_) | State::Dead | State::Exiting) && p.killed.is_none())
}

/// Lets the background run until `done` or `ms` are over.
fn run_until(ms: u64, done: &dyn Fn() -> bool) -> bool {
    let end_at = crate::arch::uptime_ms() + ms;
    while !done() {
        if crate::arch::uptime_ms() > end_at {
            return false;
        }
        hintergrund_schritt();
        core::hint::spin_loop();
    }
    true
}

/// At the start, after the kernel's drivers are bound and before the disks are read: the carried
/// driver for every mass-storage controller that is handed to a driver process, and a second
/// process that stands by for it.
pub fn start_disks() {
    let held: Vec<crate::pci::PciDev> = crate::driver::DEVICES.lock().iter().filter(|b| b.dev.class == 0x01 && b.driver == Some(crate::drivers::USER_MODE_NAME)).map(|b| b.dev.clone()).collect();
    for d in held {
        let addr = (d.bus as u16) << 8 | (d.dev as u16) << 3 | d.func as u16;
        let id = (d.vendor as u32) << 16 | d.device as u32;
        // (no carried driver for it: it waits for a process started later - console, service)
        let Some(arg) = kind(&d).filter(|_| carried()) else { continue };
        let pid = match spawn(id, arg) {
            Ok(pid) => pid,
            Err(e) => {
                crate::kprintln!("[startplatte] {}: {NAME} startet nicht: {e}", d.id());
                fall_back(&d, addr);
                continue;
            }
        };
        if !run_until(START_MS, &|| crate::svcdev::pci::block::attached(addr) || !alive(pid)) || !crate::svcdev::pci::block::attached(addr) {
            crate::kprintln!("[startplatte] {}: {NAME} (prozess {pid}) meldet keine platte", d.id());
            end(pid);
            fall_back(&d, addr);
            continue;
        }
        // the one that stands by: through its start before anything waits for the disk
        let spare = spawn(id, arg).unwrap_or(0);
        run_until(SPARE_MS, &|| !PROCS.lock().iter().any(|p| p.pid == spare && matches!(p.state, State::Ready | State::Running(_))));
        crate::kprintln!("[startplatte] {} -> {NAME} aus dem kernabbild (prozess {pid}, ersatz {spare}, nur device_handle)", d.id());
        KEPT.lock().push(Kept { addr, id, arg, pid, spare, since: 0, count: 0 });
    }
}

fn fall_back(d: &crate::pci::PciDev, addr: u16) {
    match crate::driver::bind_late(addr) {
        Some(name) => crate::kprintln!("[startplatte] {}: kerntreiber {name} uebernimmt", d.id()),
        None => crate::kprintln!("[startplatte] {}: kein kerntreiber, die platte fehlt", d.id()),
    }
}

/// The driver of the disk at `addr` is gone (`svcdev/pci/block.rs`): the scheduler looks.
pub fn lost(addr: u16) {
    if KEPT.try_lock().is_none_or(|k| k.iter().any(|k| k.addr == addr)) {
        LOOK.store(true, Ordering::Release);
    }
}

/// Whether the running thread is one of the kept drivers (it never waits for its own disk).
pub fn own() -> bool {
    let me = current();
    me != 0 && KEPT.try_lock().is_none_or(|k| k.iter().any(|k| k.pid == me || k.spare == me))
}

/// The processes that can take over the disk at `addr` whose driver is gone, in the order to
/// try them: the driver itself (after the scheduler looked, that is the one that stood by) and
/// the one standing by; 0: none. `None`: the kernel keeps no driver for that disk.
pub fn successors(addr: u16) -> Option<[u64; 2]> {
    let kept = KEPT.try_lock()?;
    let k = kept.iter().find(|k| k.addr == addr)?;
    Some([k.pid, k.spare])
}

/// From the scheduler, with no lock held: the process that stood by and took a disk over is its
/// driver now, and a kept disk without one that stands by gets a new process.
pub fn watch() {
    let now = crate::arch::uptime_ms();
    let due = now.saturating_sub(LOOKED.load(Ordering::Relaxed)) > LOOK_MS;
    if !LOOK.swap(false, Ordering::AcqRel) && !due {
        return;
    }
    let Some(mut kept) = KEPT.try_lock() else {
        LOOK.store(true, Ordering::Release);
        return;
    };
    LOOKED.store(now, Ordering::Relaxed);
    for k in kept.iter_mut() {
        if !alive(k.pid) && k.spare != 0 {
            (k.pid, k.spare) = (k.spare, 0);
        }
        // (no new process while the disk has no driver: a start looks up paths, and requests
        // that wait for the disk hold the file systems' locks - it would only stand in the way)
        if alive(k.spare) || k.count > RESTARTS || !crate::svcdev::pci::block::attached(k.addr) {
            if !alive(k.spare) && k.count <= RESTARTS {
                LOOK.store(true, Ordering::Release);
            }
            continue;
        }
        if now.saturating_sub(k.since) > 60_000 {
            (k.since, k.count) = (now, 0);
        }
        k.count += 1;
        if k.count > RESTARTS {
            crate::kprintln!("[startplatte] {NAME} endet immer wieder: kein neuer ersatz mehr");
            continue;
        }
        match spawn(k.id, k.arg) {
            Ok(pid) => {
                crate::kprintln!("[startplatte] {NAME}: treiber ist prozess {}, neuer ersatz prozess {pid} ({}. mal)", k.pid, k.count);
                k.spare = pid;
            }
            Err(e) => crate::kprintln!("[startplatte] {NAME}: ersatz startet nicht: {e}"),
        }
    }
}
