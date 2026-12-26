//! The driver leaves the Intel graphics device while the system runs, and comes back (OFFEN-PLAN 3.20; what the
//! hardware is told: `ultar_intel_display::leave`, `ultar_intel_gt::halt`, tested on the host).
//!
//! Console and `/dev/fb0` go to the picture in memory first (`grafik::abmelden`), then the GT stops with everything
//! programs had on it, then every pipe goes back to the firmware's surface or off, then the buffers go back. What the
//! hardware does not confirm keeps its memory for good. A program that draws on a screen, has it mapped or holds the
//! render node keeps the driver on the device ([`in_use`]).

use super::device::{Device, PipeRt};
use super::DEVICE;
use crate::efi::Framebuffer;
use crate::pci::PciDev;
use alloc::string::String;
use ultar_intel_display::plane::{self, PlaneConfig};
use ultar_intel_display::{ggtt, leave};

/// Whether a program uses the device.
pub(super) fn in_use() -> bool {
    crate::grafik::belegt() || crate::memfd::fb_mapped(1) || crate::svcdev::dri::in_use()
}

/// Takes the driver off the device `d`.
pub(super) fn remove(d: &PciDev) -> Result<(), String> {
    let shown = crate::console::framebuffer().map_or(0, |f| f.base);
    crate::grafik::abmelden("intel-display", shown, d);
    let gt = super::gt_start::leave();
    let Some(mut dev) = DEVICE.lock().take() else { return Ok(()) };
    super::second::leave(&mut dev);
    super::sleep::forget_all(&mut dev);
    let dark = dev.let_go();
    super::panel::forget();
    super::ton::core_off();
    // what is still scanned out stays the device's
    dev.release_unshown(&[]);
    let kept = dev.kept.len();
    crate::kprintln!("[intel-display] left: GT {}, pipes {}, {kept} buffer(s) kept", word(gt), word(dark));
    if gt && dark && kept == 0 { Ok(()) } else { Err(String::from("the graphics device did not confirm that it stopped")) }
}

fn word(confirmed: bool) -> &'static str {
    if confirmed { "stopped" } else { "NOT confirmed" }
}

impl Device {
    /// Every pipe off the driver's buffers. `true`: the hardware confirmed it for each.
    fn let_go(&mut self) -> bool {
        let mut all = true;
        for p in 0..self.plat.pipes {
            let rt = self.pipes[p as usize];
            if !rt.active {
                continue;
            }
            self.sound_off(p);
            // the firmware's mode runs on until a mode set ([`PipeRt::fw_surf`]): its picture returns
            let fw = self.boot.found.iter().find(|a| a.pipe == p && rt.fw_surf.is_some()).and_then(|a| a.plane).map(|f| f.cfg);
            if fw.is_none() {
                self.disable_pipe(p);
            }
            if let Err(e) = leave::plane(&mut self.mmio, p, fw.as_ref(), self.plat.display_ver) {
                crate::kprintln!("[intel-display] pipe {p} still reads its buffer: {e}");
                all = false;
            }
            self.pipes[p as usize] = PipeRt::default();
        }
        leave::quiet(&mut self.mmio, &self.plat, self.boot.dc_state_was);
        all
    }

    /// The first running pipe shows a buffer of the driver in the size it runs.
    fn own_picture(&mut self) -> Option<Framebuffer> {
        let p = self.pipes.iter().position(|r| r.active && r.plane.is_some())?;
        if !self.boot.bar2_shows_ggtt {
            return self.chip_picture(p);
        }
        let (w, h) = self.pipes[p].plane.map(|c| (c.width, c.height))?;
        let mut buf = self.new_buffer(w, h).ok()?;
        buf.draw(|_, _| 0);
        let (Some(base), cfg) = (self.aperture_addr(&buf), PlaneConfig { surf: buf.gtt, pitch: buf.pitch, width: w, height: h, format: plane::XRGB8888 }) else {
            self.free_buffer(buf);
            return None;
        };
        if plane::enable(&mut self.mmio, p as u8, 0, &cfg, self.plat.display_ver).is_err() {
            self.free_buffer(buf);
            return None;
        }
        self.pipes[p].plane = Some(cfg);
        let fb = Framebuffer { base, width: w, height: h, stride: buf.pitch / 4, bgr: true };
        self.hold(buf);
        Some(fb)
    }

    /// The picture pipe `p` shows, where all of it lies in one piece in the chip's own memory (the firmware's does) and
    /// inside BAR2.
    fn chip_picture(&mut self, p: usize) -> Option<Framebuffer> {
        let c = self.pipes[p].plane.filter(|c| c.format == plane::XRGB8888)?;
        let (bar2, size) = self.aperture?;
        let (at, true) = ggtt::behind(&mut self.mmio, c.surf, 0)? else { return None };
        let bytes = u64::from(c.pitch) * u64::from(c.height);
        let whole = (0..bytes).step_by(4096).all(|o| ggtt::behind(&mut self.mmio, c.surf, o) == Some((at + o, true)));
        let fb = Framebuffer { base: bar2 + at, width: c.width, height: c.height, stride: c.pitch / 4, bgr: true };
        (whole && at + bytes <= size).then_some(fb)
    }
}

/// The driver came back while the console draws into the picture in memory: a running pipe takes over from it. (A
/// pipe that was turned off is lit by the next look for monitors, `second::hotplug_poll`.)
pub(super) fn back() {
    if !crate::grafik::ersatz_zeigt() {
        return;
    }
    let fb = DEVICE.lock().as_mut().and_then(Device::own_picture);
    if let Some(fb) = fb {
        crate::grafik::ersatz_abloesen("intel-display", fb);
    }
}
