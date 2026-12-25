//! virtio-gpu (virtio 1.2, section 5.7), 2D only: the displays of virtual machines with
//! `-device virtio-gpu-pci` or `-device virtio-vga` (QEMU, cloud hosts).
//!
//! The device shows a *resource* that lives on the host. The picture memory programs draw into
//! (`/dev/fb0`, the console) is ordinary RAM attached to that resource as its backing; nothing
//! reaches the screen until the driver tells the device which rectangle to copy
//! (`TRANSFER_TO_HOST_2D`) and to show (`RESOURCE_FLUSH`). The display layer (`grafik.rs`) hands
//! out a linear frame buffer; [`tick`] compares it in bands of lines – only those a program wrote to
//! where it says so ([`damage`]) – and sends the bands that changed ([`screen`]). Nobody waits for the
//! device there: its answers come with an interrupt ([`irq`], [`device`]).
//!
//! A second display of the host is `/dev/fb1` ([`second`]); it may come and go while the system runs.
//!
//! Everything the device answers is untrusted: sizes, counts and lengths are checked and
//! clamped. A device that stops answering is started again, a few times; then the picture stays as it is and
//! the kernel goes on. See `docs/archiv/integration/virtio-gpu.md`.

use super::virtio::{device_type, Transport};
use crate::driver::{Driver, Result};
use crate::efi::Framebuffer;
use crate::grafik::Anzeige;
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

mod commands;
mod damage;
mod device;
mod irq;
mod screen;
mod second;
pub use damage::wrote;
use device::{Answer, Device};
use screen::{bytes_of, Screen};

pub struct Drv;
pub static DRV: Drv = Drv;

/// virtio device type of a GPU (PCI device id 0x1040 + 16 = 0x1050).
const DEVICE_TYPE: u16 = 16;
/// Milliseconds between two looks at the picture (longer when a look takes long, see [`tick`]).
const PERIOD_MS: u64 = 16;
/// With several cores the first one (it reads keyboards and pointers) only does the picture
/// when no other core did for this long.
const LATE_MS: u64 = 75;
/// Time between two looks for a changed display where the device sends no interrupt for it.
const EVENT_MS: u64 = 256;
/// How often a silent device is started again, and the least time between two starts.
const RESTARTS_MOST: u32 = 5;
const RESTART_MS: u64 = 1000;
/// After this time without a new silence earlier starts no longer count.
const CALM_MS: u64 = 600_000;

struct Gpu {
    dev: Device,
    /// `/dev/fb0`.
    first: Screen,
    /// `/dev/fb1`, while the host has a second display.
    second: Option<Box<Screen>>,
    /// The host's displays are to be read without its asking.
    anew: bool,
    counts: Counts,
}

/// How often the driver looked at the picture and sent a frame.
struct Counts {
    looks: u32,
    /// Looks that compared the whole picture.
    whole: u32,
    frames: u64,
    /// Looks that ended with a refusal of the device (the first one is logged).
    refusals: u32,
    /// Starts after the device went silent, those of them close together, and when the last one was (ms since start).
    restarts: u32,
    tries: u32,
    restarted: u64,
}

static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
/// A device is driven and its picture is to be kept up to date.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The device stopped answering: [`poll`] starts it again.
static SILENT: AtomicBool = AtomicBool::new(false);
/// A display of the host changed (the device's interrupt, or time to ask it): [`poll`] looks.
static CHANGED: AtomicBool = AtomicBool::new(false);
static NEXT_LOOK_MS: AtomicU64 = AtomicU64::new(0);
static NEXT_EVENT_MS: AtomicU64 = AtomicU64::new(0);
/// Milliseconds the longest look took (for `/proc/ultar/anzeige`).
static LOOK_MAX_MS: AtomicU64 = AtomicU64::new(0);

impl Gpu {
    /// One look at the pictures: what changed since the last one goes to the host. No heap use
    /// (runs from the timer interrupt).
    fn look(&mut self) -> Answer<()> {
        self.dev.answers();
        if let Some(fault) = self.dev.refused.take() {
            // what was refused is not on the screen: everything once more
            self.first.sent_nothing();
            self.second.iter_mut().for_each(|s| s.sent_nothing());
            return Err(fault);
        }
        if self.dev.busy()? {
            // the last frame is still on its way: what was drawn since stays noted
            return Ok(());
        }
        self.counts.looks = self.counts.looks.wrapping_add(1);
        let screens = 1 + self.second.is_some() as usize;
        let (sent, whole) = self.first.refresh(&mut self.dev, screens)?;
        self.counts.whole = self.counts.whole.wrapping_add(whole as u32);
        self.counts.frames += sent as u64;
        if let Some(s) = &mut self.second {
            self.counts.frames += s.refresh(&mut self.dev, 1)?.0 as u64;
        }
        self.dev.kick();
        Ok(())
    }

    /// The device forgot everything or hung: reset, set up and shown the pictures it has to show.
    fn restart(&mut self) -> Result<()> {
        self.counts.restarts += 1;
        self.counts.tries += 1;
        self.counts.restarted = crate::arch::uptime_ms();
        self.anew = true;
        self.dev.again()?;
        self.first.show_again(&mut self.dev)?;
        if let Some(s) = &mut self.second {
            s.show_again(&mut self.dev)?;
        }
        Ok(())
    }
}

/// Negotiates, reads the display and shows a first (black) picture.
fn start(d: &PciDev, transport: Transport) -> Result<Gpu> {
    let mut dev = Device::start(d, transport)?;
    let displays = dev.displays().map_err(|e| format!("display info: {e}"))?;
    let scanout = displays.iter().position(Option::is_some).unwrap_or(0);
    let mut first = Screen::new(0, scanout as u32, displays[scanout]);
    if let Err(e) = first.read_edid(&mut dev) {
        crate::kprintln!("[virtio-gpu] no EDID: {e}");
        if dev.stopped {
            return Err(format!("EDID: {e}"));
        }
    }
    first.memory(&dev, bytes_of(first.preferred).max(bytes_of((1920, 1080))))?;
    let mode = first.modes().first().copied().ok_or("no mode fits the picture memory")?;
    first.set_mode(&mut dev, mode)?;
    let counts = Counts { looks: 0, whole: 0, frames: 0, refusals: 0, restarts: 0, tries: 0, restarted: 0 };
    Ok(Gpu { dev, first, second: None, anew: true, counts })
}

/// The first display as the display layer sees it; the state is in [`GPU`].
struct First;

impl Anzeige for First {
    fn name(&self) -> &'static str {
        "virtio-gpu"
    }
    fn herkunft(&self) -> &'static str {
        "hand"
    }
    fn modi(&self) -> Vec<(u32, u32)> {
        GPU.lock().as_ref().map(|g| g.first.modes()).unwrap_or_default()
    }
    fn setzen(&mut self, w: u32, h: u32) -> core::result::Result<Framebuffer, String> {
        let mut guard = GPU.lock();
        let gpu = guard.as_mut().ok_or("virtio-gpu is gone")?;
        gpu.first.set_mode(&mut gpu.dev, (w, h))?;
        Ok(gpu.first.frame_buffer())
    }
    fn edid(&self) -> Option<Vec<u8>> {
        GPU.lock().as_ref()?.first.edid()
    }
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "virtio-gpu"
    }
    fn matches(&self, d: &PciDev) -> bool {
        device_type(d) == Some(DEVICE_TYPE)
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        if GPU.lock().is_some() {
            return Err("one virtio-gpu is driven already".into());
        }
        // taking the scanout replaces the firmware's picture (virtio-vga): not under a program
        if crate::grafik::belegt() {
            return Err("a program uses the screen; bound at the next start".into());
        }
        let gpu = match start(d, Transport::new(d)?) {
            Ok(gpu) => gpu,
            Err(e) => {
                // the device must not keep using the queue of a driver that gave up
                if let Ok(t) = Transport::new(d) {
                    t.reset();
                }
                irq::off(d);
                return Err(e);
            }
        };
        let had_screen = crate::console::framebuffer().is_some();
        let (mode, scanout, scanouts, answers) = (gpu.first.mode, gpu.first.scanout, gpu.dev.scanouts, irq::word());
        let (memory, edid) = (gpu.first.memory_mb(), gpu.first.edid_len());
        *GPU.lock() = Some(gpu);
        SILENT.store(false, Ordering::Release);
        ACTIVE.store(true, Ordering::Release);
        crate::kprintln!("[virtio-gpu] scanout {scanout} of {scanouts}: {}x{}, picture memory {memory} MB, EDID {edid} bytes, answers {answers}", mode.0, mode.1);
        let mode = crate::grafik::erste_groesse(&First.modi(), mode);
        crate::grafik::anmelden(Box::new(First));
        match crate::grafik::modus(mode.0, mode.1) {
            Ok(_) if !had_screen => {
                // the input nodes that exist only with a screen appear with it (as for a dock's)
                crate::input::uevent(0, "add");
                crate::input::uevent(1, "add");
            }
            Ok(_) => {}
            Err(e) => crate::kprintln!("[virtio-gpu] the console stays on the old picture: {e}"),
        }
        // a second display that is there already
        CHANGED.store(true, Ordering::Release);
        poll();
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// A program draws on the screen (or has its memory mapped).
    fn in_use(&self, _d: &PciDev) -> bool {
        crate::grafik::belegt() || crate::memfd::fb_mapped(1)
    }
    /// Teardown: the picture is no longer sent, console and `/dev/fb0` go to the picture in memory, `/dev/fb1` goes, then the
    /// device is reset (virtio 1.2 §2.1: it stops using the queue and forgets its resources with their backing). The
    /// command pages and the picture memory stay for the next start ([`device`], [`screen`]).
    fn remove(&self, d: &PciDev) -> Result<()> {
        ACTIVE.store(false, Ordering::Release);
        let gpu = GPU.lock().take().ok_or("not driven")?;
        crate::grafik::abmelden("virtio-gpu", gpu.first.frame_buffer().base, d);
        if gpu.second.is_some() {
            second::gone();
        }
        let quiet = Transport::new(d)?.reset();
        irq::off(d);
        if !quiet {
            return Err("reset not confirmed".into());
        }
        gpu.dev.free();
        Ok(())
    }
}

/// From the timer interrupt of every core: one look at the pictures when it is due. Never waits for the lock (a mode
/// change holds it) or for the device.
pub fn tick() {
    if !ACTIVE.load(Ordering::Relaxed) || SILENT.load(Ordering::Relaxed) {
        return;
    }
    let now = crate::arch::uptime_ms();
    let due = NEXT_LOOK_MS.load(Ordering::Relaxed);
    let first_of_many = crate::percpu::id() == 0 && crate::apic::ONLINE.load(Ordering::Relaxed) > 1;
    if now < due + if first_of_many { LATE_MS } else { 0 } {
        return;
    }
    let Some(mut guard) = GPU.try_lock() else { return };
    let Some(gpu) = guard.as_mut() else { return };
    let outcome = gpu.look();
    // a slow look (emulation without KVM) must not eat the core: at most a quarter of its time
    let spent = crate::arch::uptime_ms().saturating_sub(now);
    NEXT_LOOK_MS.store(now + PERIOD_MS.max(spent * 4), Ordering::Relaxed);
    LOOK_MAX_MS.fetch_max(spent, Ordering::Relaxed);
    let Err(fault) = outcome else { return };
    gpu.counts.refusals = gpu.counts.refusals.saturating_add(1);
    let (stopped, first) = (gpu.dev.stopped, gpu.counts.refusals == 1);
    drop(guard);
    if stopped {
        SILENT.store(true, Ordering::Release);
    } else if first {
        crate::kprintln!("[virtio-gpu] a part of the picture was not shown: {fault}");
    }
}

/// From `devices::poll`, never in an interrupt: a silent device is started again, a changed display looked at.
pub fn poll() {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    if SILENT.load(Ordering::Acquire) {
        return crate::heap::kernel(help);
    }
    if !irq::on() {
        let now = crate::arch::uptime_ms();
        if now >= NEXT_EVENT_MS.load(Ordering::Relaxed) {
            NEXT_EVENT_MS.store(now + EVENT_MS, Ordering::Relaxed);
            CHANGED.store(true, Ordering::Release);
        }
    }
    if CHANGED.swap(false, Ordering::AcqRel) {
        crate::heap::kernel(second::look);
    }
}

/// Test kernels only (`testfehler stumm`): the device is reset behind the driver's back and forgets its queue and
/// its pictures.
pub fn mute(d: &PciDev) -> bool {
    Transport::new(d).is_ok_and(|t| t.reset())
}

/// The device stopped answering.
fn help() {
    let Some(mut guard) = GPU.try_lock() else { return };
    let Some(gpu) = guard.as_mut() else { return };
    let quiet = crate::arch::uptime_ms().saturating_sub(gpu.counts.restarted);
    if quiet < RESTART_MS && gpu.counts.tries > 0 {
        return;
    }
    if quiet > CALM_MS {
        gpu.counts.tries = 0;
    }
    if gpu.counts.tries >= RESTARTS_MOST {
        ACTIVE.store(false, Ordering::Release);
        crate::kprintln!("[virtio-gpu] the picture stops here: no answer after {RESTARTS_MOST} restarts");
        return;
    }
    let outcome = gpu.restart();
    drop(guard);
    match outcome {
        Ok(()) => {
            crate::kprintln!("[virtio-gpu] no answer, started again");
            SILENT.store(false, Ordering::Release);
            CHANGED.store(true, Ordering::Release);
        }
        Err(e) => crate::kprintln!("[virtio-gpu] no answer, restart failed: {e}"),
    }
}

/// State for `/proc/ultar/anzeige`.
pub fn text() -> Option<String> {
    let guard = GPU.lock();
    let g = guard.as_ref()?;
    let (f, c) = (&g.first, &g.counts);
    let state = if g.dev.stopped { "stopped" } else { "ok" };
    let second = g.second.as_ref().map(|s| format!(", second scanout {} {}x{} (host wishes {}x{})", s.scanout, s.mode.0, s.mode.1, s.preferred.0, s.preferred.1));
    Some(format!(
        "scanout {} of {}, {}x{} (host wishes {}x{}), picture memory {} MB, frames {}, looks {} ({} of the whole picture, longest {} ms), refused {}, {state}, answers {}, restarts {}{}",
        f.scanout,
        g.dev.scanouts,
        f.mode.0,
        f.mode.1,
        f.preferred.0,
        f.preferred.1,
        f.memory_mb(),
        c.frames,
        c.looks,
        c.whole,
        LOOK_MAX_MS.load(Ordering::Relaxed),
        c.refusals,
        irq::word(),
        c.restarts,
        second.unwrap_or_default()
    ))
}
