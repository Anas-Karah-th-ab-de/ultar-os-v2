//! The driver behind the kernel's display layer (`grafik.rs`): lists the active output's EDID
//! modes (with refresh rate) and switches the mode with a DP mode set (stage B, display 14), guarded
//! by the start guard (`guard.rs`). The kernel console then draws through the aperture (uncached
//! CPU path into the buffer the display reads), so no cache flush is needed for it. From graphics
//! 12.70 on the aperture does not reach that buffer (OFFEN-PLAN 4.5a): only refresh rates there.

use super::device::Device;
use super::{guard, second, DEVICE};
use crate::efi::Framebuffer;
use crate::grafik::Anzeige;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_intel_display::mode::Timing;
use ultar_intel_display::modelist;

/// The Intel display as `Anzeige`.
pub struct IntelAnzeige;

impl Anzeige for IntelAnzeige {
    fn name(&self) -> &'static str {
        "intel-display"
    }

    fn herkunft(&self) -> &'static str {
        "hand"
    }

    fn modi(&self) -> Vec<(u32, u32)> {
        let mut v: Vec<(u32, u32)> = self.modi_hz().iter().map(|m| (m.0, m.1)).collect();
        v.dedup();
        v
    }

    // the report paths do not wait for a mode set (that can take a second): empty while one runs
    fn modi_hz(&self) -> Vec<(u32, u32, u32)> {
        let modes = DEVICE
            .try_lock()
            .and_then(|g| g.as_ref().map(offered))
            .unwrap_or_default();
        modelist::entries(&modes)
            .iter()
            .map(|e| (e.width, e.height, e.refresh_mhz))
            .collect()
    }

    fn setzen(&mut self, w: u32, h: u32) -> Result<Framebuffer, String> {
        self.setzen_hz(w, h, 0)
    }

    /// Switches to `w`×`h` at `mhz`. The old console buffer stays mapped and on the screen until
    /// the new mode runs; it is released only in [`Anzeige::umgeschaltet`], after the console
    /// moved to the new buffer. A failed mode set restores the previous mode (see `stage_b.rs`):
    /// the console keeps drawing into the buffer that is shown.
    fn setzen_hz(&mut self, w: u32, h: u32, mhz: u32) -> Result<Framebuffer, String> {
        guard::around_switch(|| switch(w, h, mhz))
    }

    fn umgeschaltet(&mut self) {
        // the console draws into the new buffer now: the old one may go
        if let Some(dev) = DEVICE.lock().as_mut() {
            dev.release_unshown(&[]);
        }
    }

    fn rate(&self) -> u32 {
        let Some(g) = DEVICE.try_lock() else {
            return 0;
        };
        let Some(d) = g.as_ref() else {
            return 0;
        };
        super::sleep::rate(0)
            .or_else(|| {
                super::sleep::first_pipe(d).map(|p| d.pipes[p as usize].timing.refresh_mhz())
            })
            .unwrap_or(0)
    }

    fn edid(&self) -> Option<Vec<u8>> {
        DEVICE.try_lock()?.as_ref()?.sink.edid.clone()
    }
}

/// The modes to choose from. Another size needs a new picture; where the processor cannot draw into one
/// (`BootFacts::bar2_shows_ggtt`), only those of the size that runs now.
fn offered(d: &Device) -> Vec<Timing> {
    let size = |t: &Timing| (t.hdisplay, t.vdisplay);
    let now = super::sleep::first_pipe(d).map(|p| size(&d.pipes[p as usize].timing));
    let mut modes = d.sink.modes.clone();
    modes.retain(|t| d.boot.bar2_shows_ggtt || Some(size(t)) == now);
    modes
}

fn switch(w: u32, h: u32, mhz: u32) -> Result<Framebuffer, String> {
    let mut g = DEVICE.lock();
    let dev = g.as_mut().ok_or("no Intel display device")?;
    if super::sleep::is_asleep(0) {
        return Err(String::from("the screen is off"));
    }
    let p = super::sleep::first_pipe(dev).ok_or("no active pipe")?;
    let rt = dev.pipes[p as usize];
    let t = modelist::pick(&dev.sink.modes, w, h, mhz)
        .ok_or_else(|| format!("{w}x{h} is not a mode of this monitor"))?;
    if rt.timing.same_signal(&t) {
        return crate::console::framebuffer().ok_or_else(|| String::from("no console framebuffer"));
    }
    let o = dev
        .outputs
        .iter()
        .copied()
        .find(|o| o.port == rt.port)
        .ok_or("the output of the pipe is not known")?;
    let link = dev.link_of(o).ok_or("the monitor does not answer")?;
    if !link.carries(&t) {
        return Err(format!("{w}x{h} needs a faster HDMI link (scrambling)"));
    }
    let same_size = (t.hdisplay, t.vdisplay) == (rt.timing.hdisplay, rt.timing.vdisplay);
    match rt.plane.filter(|_| same_size) {
        // another refresh rate only: the surface on the screen stays (no black frame, the
        // program drawing on it keeps its picture)
        Some(plane) => {
            dev.modeset_link(p, o, t, plane, link)
                .map_err(|e| format!("mode set failed: {e}"))?;
            crate::console::framebuffer().ok_or_else(|| String::from("no console framebuffer"))
        }
        None => second::light(dev, p, o, t, link),
    }
}
