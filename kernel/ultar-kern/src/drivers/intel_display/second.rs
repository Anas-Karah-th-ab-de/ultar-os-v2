//! A second monitor (extended desktop): a further DisplayPort output whose monitor answers is lit
//! on a free pipe at its preferred EDID mode, with its own kernel buffer. The kernel's display
//! layer offers it as `/dev/fb1` (`grafik::fb`); the compositor places it next to the first one.
//!
//! Lit once at probe (a monitor plugged in later is found with the console command
//! `anzeige zweiter`; hot-plug at run time is polled by nobody yet). Both pipes take their own
//! half of the display buffer (DDB), so the first picture is not touched; the display clock is
//! not raised while a pipe runs – a second mode that needs more clock is refused (and reported).

use super::device::{Device, Output, Sink};
use super::DEVICE;
use crate::efi::Framebuffer;
use alloc::format;
use alloc::string::String;
use ultar_intel_display::dp::dpcd;
use ultar_intel_display::mode::Timing;
use ultar_intel_display::modelist;

/// The lit second monitor.
#[derive(Clone)]
pub struct Second {
    /// Pipe it runs on.
    pub pipe: u8,
    /// Output (port).
    pub port: u8,
    /// What the CPU draws into (aperture).
    pub fb: Framebuffer,
    /// Its modes and EDID.
    pub sink: Sink,
}

/// A new buffer of the size of `t`, lit on pipe `p` / output `o`. The buffer stays with the
/// device (released once no plane shows it); a failed mode set restored the previous mode.
pub fn light(
    dev: &mut Device,
    p: u8,
    o: Output,
    t: Timing,
    caps: dpcd::Caps,
) -> Result<Framebuffer, String> {
    let (w, h) = (u32::from(t.hdisplay), u32::from(t.vdisplay));
    let mut buf = dev.new_buffer(w, h).map_err(|e| format!("{e}"))?;
    let Some(cpu) = dev.aperture_addr(&buf) else {
        dev.free_buffer(buf);
        return Err(String::from("buffer outside the aperture"));
    };
    buf.draw(|_, _| 0);
    let r = dev.modeset_dp(p, o, t, &buf, caps);
    let fb = Framebuffer {
        base: cpu,
        width: w,
        height: h,
        stride: buf.pitch / 4,
        bgr: true,
    };
    // kept in both cases: after a failure the plane may still scan it out until the next
    // blank; it is released once nothing shows it
    dev.hold(buf);
    match r {
        Ok(()) => Ok(fb),
        Err(e) => {
            dev.release_unshown(&[]);
            Err(format!("mode set failed: {e}"))
        }
    }
}

/// The first DisplayPort output no pipe drives whose monitor answers on AUX, with its caps.
fn free_output(dev: &mut Device) -> Option<(Output, dpcd::Caps)> {
    let busy: alloc::vec::Vec<u8> = dev
        .pipes
        .iter()
        .filter(|r| r.active)
        .map(|r| r.port)
        .collect();
    let candidates: alloc::vec::Vec<Output> = dev
        .outputs
        .iter()
        .copied()
        .filter(|o| o.dp && !busy.contains(&o.port))
        .collect();
    candidates
        .into_iter()
        .find_map(|o| dev.probe(o).caps.map(|c| (o, c)))
}

/// Lights a second monitor when one is attached (probe and `anzeige zweiter`).
pub fn light_at_probe(dev: &mut Device) {
    match light_free(dev) {
        Ok(Some(s)) => crate::kprintln!(
            "[intel-display] second monitor: pipe {} port {} {}x{}",
            s.pipe,
            s.port,
            s.fb.width,
            s.fb.height
        ),
        Ok(None) => {}
        Err(e) => crate::kprintln!("[intel-display] second monitor not lit: {e}"),
    }
}

fn light_free(dev: &mut Device) -> Result<Option<Second>, String> {
    if dev.second.is_some() || !dev.plat.can_modeset() || !dev.pipes.iter().any(|r| r.active) {
        return Ok(None);
    }
    let Some((o, caps)) = free_output(dev) else {
        return Ok(None);
    };
    let p = dev
        .pipes
        .iter()
        .position(|r| !r.active)
        .ok_or("no free pipe")? as u8;
    let sink = dev.read_sink(o, None);
    let t = *sink.modes.first().ok_or("the monitor has no usable mode")?;
    let fb = light(dev, p, o, t, caps)?;
    let s = Second {
        pipe: p,
        port: o.port,
        fb,
        sink,
    };
    dev.second = Some(s.clone());
    crate::grafik::zweiter_setzen(Some(fb));
    Ok(Some(s))
}

/// `anzeige zweiter`: looks for a second monitor again.
pub fn search() -> String {
    let mut g = DEVICE.lock();
    let Some(dev) = g.as_mut() else {
        return String::from("no Intel display device");
    };
    match light_free(dev) {
        Ok(Some(s)) => format!(
            "pipe {} port {} {}x{}",
            s.pipe, s.port, s.fb.width, s.fb.height
        ),
        Ok(None) if dev.second.is_some() => String::from("a second monitor runs already"),
        Ok(None) => String::from("no further monitor answers"),
        Err(e) => e,
    }
}

/// Switches the second monitor to `w`×`h` at `mhz` (0: its preferred rate for that size).
pub fn switch(w: u32, h: u32, mhz: u32) -> Result<Framebuffer, String> {
    let mut g = DEVICE.lock();
    let dev = g.as_mut().ok_or("no Intel display device")?;
    let s = dev.second.clone().ok_or("no second monitor")?;
    let t = modelist::pick(&s.sink.modes, w, h, mhz)
        .ok_or_else(|| format!("{w}x{h} is not a mode of this monitor"))?;
    let rt = dev.pipes[s.pipe as usize];
    if rt.active && rt.timing.same_signal(&t) {
        return Ok(s.fb);
    }
    let o = dev
        .outputs
        .iter()
        .copied()
        .find(|o| o.port == s.port)
        .ok_or("output gone")?;
    let caps = dev
        .probe(o)
        .caps
        .ok_or("the monitor does not answer on AUX")?;
    let same_size = (t.hdisplay, t.vdisplay) == (rt.timing.hdisplay, rt.timing.vdisplay);
    let fb = match rt.plane.filter(|_| rt.active && same_size) {
        // another refresh rate only: the surface stays
        Some(plane) => {
            dev.modeset_dp_plane(s.pipe, o, t, plane, caps)
                .map_err(|e| format!("mode set failed: {e}"))?;
            s.fb
        }
        None => light(dev, s.pipe, o, t, caps)?,
    };
    if let Some(sec) = dev.second.as_mut() {
        sec.fb = fb;
    }
    Ok(fb)
}

/// The buffer the second monitor showed before a switch may go once the program draws into the
/// new one.
pub fn switched() {
    if let Some(dev) = DEVICE.lock().as_mut() {
        dev.release_unshown(&[]);
    }
}

/// Modes (as listed to a person) and EDID of the second monitor.
pub fn sink() -> Option<Sink> {
    DEVICE
        .try_lock()?
        .as_ref()?
        .second
        .as_ref()
        .map(|s| s.sink.clone())
}
