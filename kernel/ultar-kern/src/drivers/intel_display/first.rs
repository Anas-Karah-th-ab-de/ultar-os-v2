//! The only screen, its cable pulled and plugged in again (OFFEN-PLAN 3.26; when: `ultar_intel_display::replug`).
//! Its pipe and `/dev/fb0` run on meanwhile. Back again, a DisplayPort monitor gets the running mode once more, with the
//! same buffer, for only that trains the link. Guarded like every mode set. Host tests only, no device has shown it yet.

use super::device::{Device, Output, PipeRt};
use super::hdmi::Link;
use super::{guard, sleep};
use alloc::format;
use alloc::string::String;
use spin::Mutex;
use ultar_intel_display::replug::{mode_for, Cable};
use ultar_intel_display::tc;

static CABLE: Mutex<Cable> = Mutex::new(Cable::new());

/// From the look at the connectors, about twice a second.
pub(super) fn look(dev: &mut Device) {
    if !dev.plat.can_modeset() || sleep::is_asleep(0) {
        return;
    }
    let Some(p) = sleep::first_pipe(dev) else { return };
    let rt = dev.pipes[usize::from(p)];
    let Some(o) = dev.outputs.iter().copied().find(|o| o.port == rt.port && !o.panel) else { return };
    let fate = tc::lit_fate(&mut dev.mmio, o.port, o.wiring);
    let mut cable = CABLE.lock();
    let before = cable.is_pulled();
    let due = cable.look(fate, crate::arch::uptime_ms());
    if cable.is_pulled() && !before {
        crate::kprintln!("[intel-display] first monitor on port {} pulled; its picture waits", o.port);
    }
    if !due {
        return;
    }
    match dev.renew(p, rt, o) {
        Ok(true) => crate::kprintln!("[intel-display] first monitor on port {} back", o.port),
        // (HDMI needs no training: the monitor finds the running signal by itself)
        Ok(false) => {}
        Err(e) => {
            crate::kprintln!("[intel-display] first monitor on port {} plugged in, no picture yet: {e}", o.port);
            return;
        }
    }
    cable.done(crate::arch::uptime_ms());
}

impl Device {
    /// Sets the mode of pipe `p`, which ran as `rt`, once more for the monitor at `o` now. `Ok(false)`: not needed.
    fn renew(&mut self, p: u8, rt: PipeRt, o: Output) -> Result<bool, String> {
        let link = self.link_of(o).ok_or("the monitor does not answer")?;
        let sink = self.read_sink(o, None);
        if !matches!(link, Link::Dp(_)) {
            self.sink = sink;
            return Ok(false);
        }
        let plane = rt.plane.filter(|_| rt.active && rt.timing.clock != 0 && self.comes_back(&rt));
        let plane = plane.ok_or("the driver cannot set this mode again")?;
        let t = mode_for(&rt.timing, &sink.modes).ok_or("the monitor has no mode of this size")?;
        self.sink = sink;
        let set = guard::around_switch(|| self.modeset_link(p, o, t, plane, link));
        if set.is_err() && !self.pipes[usize::from(p)].active {
            // nothing is lit any more: it is tried until it is, at another socket too
            sleep::lost(sleep::Asleep { idx: 0, pipe: p, port: o.port, timing: rt.timing, plane });
        }
        set.map(|()| true).map_err(|e| format!("mode set failed: {e}"))
    }
}
