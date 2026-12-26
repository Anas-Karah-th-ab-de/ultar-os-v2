//! Screens switched off and on again while they stay plugged in (`FBIOBLANK`): the display mode
//! of Super+P ("this device only", "second display only") and turning screens off when idle.
//!
//! Off means pipe and port off – the monitor sees no signal and goes to standby, as with
//! Windows. What the screen showed (timing, plane, buffer) is kept, so it comes back with the
//! same picture; `/dev/fbN` stays, the compositor keeps drawing into it. A monitor pulled while
//! off is noticed when it is switched on again: it is then turned off for good (uevent remove).
//!
//! The last running screen goes off only with the word `sparen` (`guard::more`; no machine has proven it yet). Then the
//! display core rests as well (`ultar_intel_display::rest`), and a screen that does not come back is tried again every
//! two seconds, at another socket too ([`again`]): nobody is left in front of a dark device.

use super::device::{Device, Output};
use super::hdmi::Link;
use super::{guard, DEVICE};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_intel_display::mode::Timing;
use ultar_intel_display::optin::More;
use ultar_intel_display::plane::PlaneConfig;
use ultar_intel_display::{init, rest, Error};

/// A screen that is off but stays.
#[derive(Clone, Copy, Debug)]
pub struct Asleep {
    /// `/dev/fbN`.
    pub idx: u8,
    /// The pipe it ran on.
    pub pipe: u8,
    /// Its port.
    pub port: u8,
    /// The mode it showed.
    pub timing: Timing,
    /// What its plane showed (the buffer stays kept).
    pub plane: PlaneConfig,
}

/// The screens that are off (the device lock is always taken first).
static ASLEEP: Mutex<Vec<Asleep>> = Mutex::new(Vec::new());

fn find(idx: u8) -> Option<Asleep> {
    ASLEEP.lock().iter().copied().find(|a| a.idx == idx)
}

/// What the plane of screen `idx` showed before it was switched off.
pub(super) fn kept(idx: u8) -> Option<PlaneConfig> {
    find(idx).map(|a| a.plane)
}

/// The display core has no power: its registers say nothing and take nothing.
static RESTING: AtomicBool = AtomicBool::new(false);
/// Screen 0 shall be on and did not come back yet; when it is tried next (uptime, ms).
static MISSING: AtomicBool = AtomicBool::new(false);
static NEXT_TRY: AtomicU64 = AtomicU64::new(0);

/// Whether the display core rests (nothing may look at its registers).
pub(super) fn resting() -> bool {
    RESTING.load(Ordering::Relaxed)
}

/// The driver leaves the device: no screen waits to come back, and the core has power.
pub(super) fn forget_all(dev: &mut Device) {
    let _ = dev.rise(0);
    MISSING.store(false, Ordering::Relaxed);
    ASLEEP.lock().clear();
}

impl Device {
    /// Every screen is off: the display core rests.
    fn rest(&mut self) {
        super::ton::core_off();
        let r = rest::down(&mut self.mmio, self.plat.pipes);
        RESTING.store(true, Ordering::Relaxed);
        match r {
            Ok(()) => crate::kprintln!("[intel-display] every screen is off, the display core rests"),
            // (half way down: what follows is the same way up)
            Err(e) => crate::kprintln!("[intel-display] every screen is off, the display core does not rest: {e}"),
        }
    }

    /// The display core has power again, ready for a mode with this pixel clock (kHz).
    fn rise(&mut self, clock: u32) -> Result<(), Error> {
        if !RESTING.load(Ordering::Relaxed) {
            return Ok(());
        }
        rest::up(&mut self.mmio);
        init::core_init(&mut self.mmio, clock, false)?;
        RESTING.store(false, Ordering::Relaxed);
        self.rearm();
        Ok(())
    }

    /// The output that takes the picture of screen `a` now: its own, or another one whose monitor has the same mode
    /// size (it was plugged into another socket while the device was dark).
    fn way_for(&mut self, a: &Asleep) -> Result<(Output, Link, Timing), String> {
        let own = self.outputs.iter().copied().find(|o| o.port == a.port);
        if let Some((o, l)) = own.and_then(|o| self.link_of(o).map(|l| (o, l))) {
            return match l.carries(&a.timing) {
                true => Ok((o, l, a.timing)),
                false => Err(String::from("the monitor does not take the mode any more")),
            };
        }
        let none = || String::from("the monitor does not answer");
        if a.idx != 0 {
            return Err(none());
        }
        let (o, l) = super::second::free_output(self).ok_or_else(none)?;
        let size = (a.timing.hdisplay, a.timing.vdisplay);
        let modes = self.read_sink(o, None).modes;
        let t = modes.into_iter().find(|t| (t.hdisplay, t.vdisplay) == size && l.carries(t));
        t.map(|t| (o, l, t)).ok_or_else(|| String::from("the monitor has no mode of this size"))
    }
}

/// Surfaces of screens that are off: their buffers stay.
pub fn surfaces() -> Vec<u32> {
    ASLEEP.lock().iter().map(|a| a.plane.surf).collect()
}

/// Pipe of screen `idx` while it runs: 1 is the second monitor, 0 the first active other pipe.
fn running_pipe(dev: &Device, idx: u8) -> Option<u8> {
    let second = dev.second.as_ref().map(|s| s.pipe);
    match idx {
        1 => second.filter(|&p| dev.pipes[p as usize].active),
        0 => dev
            .pipes
            .iter()
            .enumerate()
            .find(|(p, r)| r.active && Some(*p as u8) != second)
            .map(|(p, _)| p as u8),
        _ => None,
    }
}

/// Screen `idx` is off.
pub fn is_asleep(idx: u8) -> bool {
    find(idx).is_some()
}

/// Pipes and ports held by screens that are off (not free for a new monitor).
pub fn held() -> (Vec<u8>, Vec<u8>) {
    let a = ASLEEP.lock();
    (
        a.iter().map(|a| a.pipe).collect(),
        a.iter().map(|a| a.port).collect(),
    )
}

/// The pipe of the first screen (also while it is off).
pub fn first_pipe(dev: &Device) -> Option<u8> {
    find(0).map(|a| a.pipe).or_else(|| running_pipe(dev, 0))
}

/// Switches screen `idx` off (`off`) or on again.
pub fn set(idx: u8, off: bool) -> Result<(), String> {
    let mut g = DEVICE.lock();
    let dev = g.as_mut().ok_or("no Intel display device")?;
    if !dev.plat.can_modeset() {
        return Err(String::from(
            "this display generation cannot switch a screen off",
        ));
    }
    if off {
        sleep(dev, idx)
    } else {
        wake(dev, idx)
    }
}

/// Switches screen `idx` off (the device lock is held).
pub(super) fn sleep(dev: &mut Device, idx: u8) -> Result<(), String> {
    if is_asleep(idx) {
        return Ok(());
    }
    let p = running_pipe(dev, idx).ok_or("the screen does not run")?;
    let others = dev
        .pipes
        .iter()
        .enumerate()
        .filter(|(q, r)| r.active && *q as u8 != p)
        .count();
    if others == 0 && !guard::more().has(More::SAVING) {
        return Err(String::from("the last running screen stays on (word sparen)"));
    }
    let rt = dev.pipes[p as usize];
    if dev.keeps(rt.port) {
        return Err(String::from("the built-in panel stays on (word licht)"));
    }
    if !dev.comes_back(&rt) {
        return Err(String::from("the driver cannot light this mode on this socket: the screen stays on"));
    }
    let plane = rt.plane.ok_or("the plane of the screen is not known")?;
    ASLEEP.lock().push(Asleep {
        idx,
        pipe: p,
        port: rt.port,
        timing: rt.timing,
        plane,
    });
    dev.disable_pipe(p);
    crate::kprintln!(
        "[intel-display] screen {idx} off (pipe {p}, port {})",
        rt.port
    );
    if others == 0 {
        dev.rest();
    }
    Ok(())
}

/// A mode set left the only screen dark: it is tried again until it is lit ([`again`]).
pub(super) fn lost(a: Asleep) {
    ASLEEP.lock().push(a);
    MISSING.store(true, Ordering::Relaxed);
    NEXT_TRY.store(crate::arch::uptime_ms() + 2000, Ordering::Relaxed);
}

/// Switches screen `idx` on again (the device lock is held).
pub(super) fn wake(dev: &mut Device, idx: u8) -> Result<(), String> {
    let Some(a) = find(idx) else {
        return Ok(());
    };
    let r = relight(dev, &a);
    let running = dev.pipes.iter().any(|r| r.active);
    if idx == 0 {
        // the only screen: it is tried again until it is there
        MISSING.store(r.is_err() && !running, Ordering::Relaxed);
        NEXT_TRY.store(crate::arch::uptime_ms() + 2000, Ordering::Relaxed);
    }
    if r.is_ok() || idx != 0 || running {
        ASLEEP.lock().retain(|x| x.idx != idx);
    }
    match r {
        Ok(()) => {
            crate::kprintln!("[intel-display] screen {idx} on (pipe {})", a.pipe);
            Ok(())
        }
        Err(e) => {
            if idx == 1 {
                // pulled while off: gone for good
                super::second::forget(dev);
            }
            dev.release_unshown(&[]);
            Err(e)
        }
    }
}

fn relight(dev: &mut Device, a: &Asleep) -> Result<(), String> {
    dev.rise(a.timing.clock).map_err(|e| format!("the display core does not start: {e}"))?;
    let (o, l, t) = dev.way_for(a)?;
    dev.modeset_link(a.pipe, o, t, a.plane, l).map_err(|e| format!("mode set failed: {e}"))
}

/// From the look at the connectors: the only screen, wanted and still dark, is tried again.
pub(super) fn again(dev: &mut Device) {
    let now = crate::arch::uptime_ms();
    if !MISSING.load(Ordering::Relaxed) || now < NEXT_TRY.load(Ordering::Relaxed) {
        return;
    }
    if let Err(e) = wake(dev, 0) {
        crate::kprintln!("[intel-display] screen 0 still dark: {e}");
    }
}

/// Screen `idx` for `/proc/ultar/anzeige`: "an" or "aus".
pub fn state(idx: u8) -> &'static str {
    if is_asleep(idx) {
        "aus"
    } else {
        "an"
    }
}

/// Refresh rate of a screen that is off (mHz).
pub fn rate(idx: u8) -> Option<u32> {
    find(idx).map(|a| a.timing.refresh_mhz())
}
