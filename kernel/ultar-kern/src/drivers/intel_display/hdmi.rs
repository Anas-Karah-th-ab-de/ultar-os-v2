//! HDMI/DVI outputs of the running device (Type-C ports wired to a fixed HDMI connector, e.g. TC3
//! of the Beelink): the mode set through `ultar_intel_display::modeset_hdmi`, and the choice of
//! the link kind of an output (DP when the monitor answers on AUX, else HDMI/DVI from its EDID).

use super::device::{Device, Output, PipeRt};
use ultar_intel_display::dp::dpcd;
use ultar_intel_display::infoframe;
use ultar_intel_display::mode::Timing;
use ultar_intel_display::modeset_hdmi::{self, HdmiModeset};
use ultar_intel_display::plane::PlaneConfig;
use ultar_intel_display::regs::port::{is_c10, is_tc};
use ultar_intel_display::{edid, Error};

/// How an output is driven.
#[derive(Clone, Copy, Debug)]
pub enum Link {
    /// DisplayPort with the sink's capabilities.
    Dp(dpcd::Caps),
    /// TMDS; `dvi`: the sink is no HDMI sink (no infoframes, no audio).
    Hdmi {
        /// DVI instead of HDMI.
        dvi: bool,
        /// The sink follows the RGB range the infoframe names.
        range: bool,
    },
}

impl Link {
    /// Whether this link can carry `t` (HDMI: TMDS clock without scrambling).
    pub fn carries(&self, t: &Timing) -> bool {
        match self {
            Link::Dp(_) => true,
            Link::Hdmi { .. } => modeset_hdmi::carries(t),
        }
    }
}

/// Whether `o` is driven as HDMI (a fixed HDMI connector; DP++ connectors are driven as DP).
pub fn is_hdmi(o: &Output) -> bool {
    o.hdmi && !o.dp
}

impl Device {
    /// Whether the picture `rt` can be lit again once it is off: the driver sends HDMI only through the PHYs of the
    /// Type-C ports and up to 340 MHz (the firmware may have lit more).
    pub(super) fn comes_back(&self, rt: &PipeRt) -> bool {
        let wired = |f: fn(&Output) -> bool| self.outputs.iter().any(|o| o.port == rt.port && f(o));
        let sent = if is_tc(rt.port) {
            !wired(is_hdmi) || modeset_hdmi::carries(&rt.timing)
        } else {
            is_c10(rt.port) && !wired(|o| o.hdmi)
        };
        sent && rt.timing.validate().is_ok()
    }

    /// The link of output `o` with a monitor on it: DP when it speaks DP and the monitor answers
    /// on AUX, HDMI/DVI when it is an HDMI connector with a monitor whose EDID can be read.
    pub fn link_of(&mut self, o: Output) -> Option<Link> {
        let pr = self.probe(o);
        if let Some(c) = pr.caps.filter(|_| o.dp) {
            // (monitors at a socket got 8 on every machine so far and take them)
            let six = o.panel && pr.edid.as_deref().and_then(edid::colour_bits) == Some(6);
            return Some(Link::Dp(dpcd::Caps { bpc: if six { 6 } else { 8 }, ..c }));
        }
        if o.hdmi && pr.connected {
            let e = pr.edid?;
            return Some(Link::Hdmi {
                dvi: !edid::has_hdmi_block(&e),
                range: edid::rgb_range_selectable(&e),
            });
        }
        None
    }

    /// Lights `o` on pipe `p` with `timing` and plane `cfg` over `link`.
    pub fn modeset_link(
        &mut self,
        p: u8,
        o: Output,
        timing: Timing,
        cfg: PlaneConfig,
        link: Link,
    ) -> Result<(), Error> {
        match link {
            Link::Dp(caps) => self.modeset_dp_plane(p, o, timing, cfg, caps),
            Link::Hdmi { dvi, range } => self.modeset_hdmi(p, o, timing, cfg, (dvi, range)),
        }
    }

    /// The HDMI mode set with rollback to what ran on that output before.
    fn modeset_hdmi(
        &mut self,
        p: u8,
        o: Output,
        timing: Timing,
        cfg: PlaneConfig,
        (dvi, range): (bool, bool),
    ) -> Result<(), Error> {
        if !self.plat.can_modeset() {
            return Err(Error::NotSupported("mode set on this display generation"));
        }
        let rt = self
            .pipes
            .get(p as usize)
            .copied()
            .ok_or(Error::Invalid("pipe"))?;
        let new = HdmiModeset {
            pipe: p,
            port: o.port,
            timing,
            plane: cfg,
            dvi,
            avi: (!dvi).then(|| infoframe::avi(&timing, range)),
        };
        self.sound_off(p);
        let old = rt
            .plane
            .filter(|_| rt.active && rt.port == o.port && rt.timing.clock != 0)
            .map(|plane| HdmiModeset {
                timing: rt.timing,
                plane,
                avi: (!dvi).then(|| infoframe::avi(&rt.timing, range)),
                ..new
            });
        if rt.active && old.is_none() {
            modeset_hdmi::precheck(&mut self.mmio, &new)?;
            self.disable_pipe(p);
        }
        let r = modeset_hdmi::switch_hdmi(&mut self.mmio, old.as_ref(), &new);
        let out = self.note_hdmi(&new, r);
        self.rearm();
        out
    }

    /// Records the outcome of an HDMI switch to `new` in the pipe state.
    fn note_hdmi(
        &mut self,
        new: &HdmiModeset,
        r: Result<(), (Error, Option<Result<(), Error>>)>,
    ) -> Result<(), Error> {
        let (p, timing) = (new.pipe, new.timing);
        match r {
            Ok(()) => {
                crate::kprintln!(
                    "[intel-display] pipe {p} on port {} up: {}x{} {} kHz, {}",
                    new.port,
                    timing.hdisplay,
                    timing.vdisplay,
                    timing.clock,
                    if new.dvi { "DVI" } else { "HDMI" }
                );
                self.pipes[p as usize] = PipeRt {
                    active: true,
                    port: new.port,
                    timing,
                    plane: Some(new.plane),
                    ..Default::default()
                };
                Ok(())
            }
            Err((e, Some(Ok(())))) => {
                crate::kprintln!(
                    "[intel-display] HDMI mode set failed ({e}); previous mode restored"
                );
                Err(e)
            }
            // refused by the checks: nothing was touched
            Err((e, None)) => Err(e),
            Err((e, Some(Err(e2)))) => {
                crate::kprintln!(
                    "[intel-display] HDMI mode set failed ({e}); previous mode not restored: {e2}"
                );
                self.pipes[p as usize] = PipeRt::default();
                Err(e)
            }
        }
    }
}
