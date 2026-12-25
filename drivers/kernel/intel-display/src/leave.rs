//! The driver leaves the display engine while the system runs (OFFEN-PLAN 3.20): afterwards nothing scans out the
//! driver's memory, no pipe reports anything, and the engine may sleep as deeply as the firmware had allowed.
//!
//! A pipe that still runs the firmware's mode goes back to the firmware's surface: the monitor keeps its signal, and a
//! driver that binds again takes the pipe over as at the start. Every other pipe was turned off before (its mode set
//! ended, `modeset::disable`); here only its plane is made sure of. Memory may go back only when the hardware shows
//! that it latched the change – that takes a frame.

use crate::hw::Hw;
use crate::plane::{self, PlaneConfig};
use crate::power::{DC_STATE_EN, DC_STATE_MASK};
use crate::regs::{self, irq, pipe, TRANSCONF, TRANSCONF_STATE};
use crate::{Error, Platform};

/// Time for a change of the plane to be latched (two frames of the slowest mode, 24 Hz).
pub const LATCH_US: u32 = 100_000;

/// Whether the display engine answers no more (its registers read all ones).
pub fn gone<H: Hw>(hw: &mut H) -> bool {
    hw.read(pipe(0, TRANSCONF)) == u32::MAX && hw.read(regs::plane(0, 0, regs::PLANE_SURFLIVE)) == u32::MAX
}

/// Pipe `p` stops reading the driver's memory: back to what the firmware showed (`fw`, whole: size of a row and format
/// may differ from the driver's), or its plane off. `Ok` once the hardware latched it, or the pipe does not run, or the
/// engine is gone.
pub fn plane<H: Hw>(hw: &mut H, p: u8, fw: Option<&PlaneConfig>, display_ver: u8) -> Result<(), Error> {
    match fw {
        Some(cfg) => plane::enable(hw, p, 0, cfg, display_ver)?,
        None => plane::disable(hw, p, 0),
    }
    if hw.read(pipe(p, TRANSCONF)) & TRANSCONF_STATE == 0 {
        return Ok(()); // no blank comes any more, and nothing is read either
    }
    let live = regs::plane(p, 0, regs::PLANE_SURFLIVE);
    match hw.wait(live, !0xfff, fw.map_or(0, |c| c.surf), LATCH_US) {
        Err(e) if !gone(hw) => Err(e),
        _ => Ok(()),
    }
}

/// Reports of every pipe off; the engine may enter the states it was allowed before the driver came (`dc_state`).
pub fn quiet<H: Hw>(hw: &mut H, plat: &Platform, dc_state: u32) {
    for p in 0..plat.pipes {
        hw.write(irq::pipe_imr(p), u32::MAX);
        hw.write(irq::pipe_iir(p), u32::MAX);
    }
    if plat.display_ver >= 11 && dc_state & DC_STATE_MASK != 0 {
        hw.rmw(DC_STATE_EN, DC_STATE_MASK, dc_state & DC_STATE_MASK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regs::{PLANE_CTL, PLANE_SURF, PLANE_SURFLIVE};
    use crate::sim::Sim;
    use alloc::boxed::Box;

    const OURS: u32 = 0x0400_0000;
    const FIRMWARE: PlaneConfig = PlaneConfig { surf: 0x0010_0000, pitch: 8192, width: 1920, height: 1080, format: plane::XRGB8888 };

    /// Pipe 0 runs and shows a buffer of the driver; a new surface is live after some reads (`latch`: never).
    fn running(latch: bool) -> Sim {
        let mut s = Sim::new();
        s.set(pipe(0, TRANSCONF), 3 << 30);
        let r = |o| regs::plane(0, 0, o);
        s.set(r(PLANE_CTL), 1 << 31);
        s.set(r(PLANE_SURF), OURS);
        s.set(r(PLANE_SURFLIVE), OURS);
        if latch {
            s.on_write(r(PLANE_SURF), Box::new(move |regs, _, v| _ = regs.insert(r(PLANE_SURFLIVE), v)));
        }
        s
    }

    #[test]
    fn the_firmware_gets_its_picture_back() {
        let mut s = running(true);
        s.set(regs::plane(0, 0, regs::PLANE_STRIDE), 7680 / 64);
        assert_eq!(plane(&mut s, 0, Some(&FIRMWARE), 14), Ok(()));
        assert_eq!(s.get(regs::plane(0, 0, PLANE_SURFLIVE)), FIRMWARE.surf);
        assert_ne!(s.get(regs::plane(0, 0, PLANE_CTL)), 0, "its plane stays on");
        assert_eq!(s.get(regs::plane(0, 0, regs::PLANE_STRIDE)), 8192 / 64, "with its own row length");
    }

    #[test]
    fn a_pipe_without_the_firmware_s_mode_shows_nothing() {
        let mut s = running(true);
        assert_eq!(plane(&mut s, 0, None, 14), Ok(()));
        assert_eq!((s.get(regs::plane(0, 0, PLANE_CTL)), s.get(regs::plane(0, 0, PLANE_SURFLIVE))), (0, 0));
        // a pipe that is off latches nothing any more; that is as good
        let mut s = running(false);
        s.set(pipe(0, TRANSCONF), 0);
        assert_eq!(plane(&mut s, 0, None, 14), Ok(()));
    }

    #[test]
    fn memory_that_is_still_scanned_out_is_not_given_back() {
        for fw in [Some(&FIRMWARE), None] {
            let mut s = running(false);
            assert!(matches!(plane(&mut s, 0, fw, 9), Err(Error::Timeout { .. })));
        }
        let crooked = PlaneConfig { surf: FIRMWARE.surf + 1, ..FIRMWARE };
        assert!(plane(&mut running(true), 0, Some(&crooked), 14).is_err(), "no surface");
    }

    #[test]
    fn an_engine_that_is_gone_reads_nothing() {
        let mut s = Sim::new();
        s.set(pipe(0, TRANSCONF), u32::MAX);
        s.set(regs::plane(0, 0, PLANE_SURFLIVE), u32::MAX);
        assert!(gone(&mut s));
        assert_eq!(plane(&mut s, 0, None, 14), Ok(()));
    }

    #[test]
    fn reports_off_and_the_old_sleep_states_back() {
        let plat = crate::platform::lookup(0x7d51).unwrap();
        let mut s = Sim::new();
        s.set(DC_STATE_EN, 0x8);
        quiet(&mut s, &plat, 0x2);
        assert_eq!(s.get(DC_STATE_EN), 0xa);
        assert!((0..plat.pipes).all(|p| s.get(irq::pipe_imr(p)) == u32::MAX));
        // display 9 has no such register at this place
        let old = crate::platform::lookup(0x3e9b).or_else(|_| crate::platform::lookup(0x9bc4)).unwrap();
        let mut s = Sim::new();
        quiet(&mut s, &old, 0x2);
        assert!(s.writes_to(DC_STATE_EN).is_empty());
    }
}
