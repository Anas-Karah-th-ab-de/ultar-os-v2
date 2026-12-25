//! Screens switched off and on again while they stay plugged in (`FBIOBLANK`): the display mode
//! of Super+P ("this device only", "second display only") and turning screens off when idle.
//!
//! Off means pipe and port off – the monitor sees no signal and goes to standby, as with
//! Windows. What the screen showed (timing, plane, buffer) is kept, so it comes back with the
//! same picture; `/dev/fbN` stays, the compositor keeps drawing into it. A monitor pulled while
//! off is noticed when it is switched on again: it is then turned off for good (uevent remove).

use super::device::Device;
use super::DEVICE;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;
use ultar_intel_display::mode::Timing;
use ultar_intel_display::plane::PlaneConfig;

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

/// The driver leaves the device: no screen waits to come back.
pub(super) fn forget_all() {
    ASLEEP.lock().clear();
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
    if others == 0 {
        return Err(String::from("the last running screen stays on"));
    }
    let rt = dev.pipes[p as usize];
    if dev.keeps(rt.port) {
        return Err(String::from("the built-in panel stays on (word licht)"));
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
    Ok(())
}

/// Switches screen `idx` on again (the device lock is held).
pub(super) fn wake(dev: &mut Device, idx: u8) -> Result<(), String> {
    let Some(a) = find(idx) else {
        return Ok(());
    };
    let link = dev
        .outputs
        .iter()
        .copied()
        .find(|o| o.port == a.port)
        .and_then(|o| dev.link_of(o).map(|l| (o, l)));
    let r = match link {
        Some((o, l)) if l.carries(&a.timing) => dev
            .modeset_link(a.pipe, o, a.timing, a.plane, l)
            .map_err(|e| format!("mode set failed: {e}")),
        Some(_) => Err(String::from("the monitor does not take the mode any more")),
        None => Err(String::from("the monitor does not answer")),
    };
    ASLEEP.lock().retain(|x| x.idx != idx);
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
