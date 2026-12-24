//! Mode set of display 14 for HDMI/DVI (TMDS, 8 bits per colour, up to 340 MHz without
//! scrambling) on a Type-C port wired to a fixed HDMI connector (C20 PHY, "legacy" Type-C mode).
//!
//! Order as Intel's HDMI enable sequence in Linux' `intel_ddi_pre_enable_hdmi`, `hsw_crtc_enable`
//! and `intel_ddi_enable_hdmi` (MIT): Type-C PHY, PLL in TMDS mode on four lanes, transcoder clock,
//! transcoder function (HDMI or DVI, port width ×4), timings, DDB/watermarks, plane, transcoder on,
//! then the port: D2D link, drive level, port width, DDI buffer, PHY out of idle.
//! An HDMI sink gets the AVI infoframe ([`crate::infoframe`]); audio and scrambling (TMDS above
//! 340 MHz, HDMI 2.0 via SCDC) are not done.

use crate::error::{Error, Result};
use crate::hw::Hw;
use crate::infoframe;
use crate::mode::{self, Timing, FLAG_PHSYNC, FLAG_PVSYNC};
use crate::modeset::{self, others_running, prepare_core, tc_connect, tc_disconnect};
use crate::phy::{c20_hdmi, pll};
use crate::plane::{self, PlaneConfig};
use crate::regs::{self, ddi, pipe, port};
use crate::{cdclk, wm};

/// Everything an HDMI mode set needs.
#[derive(Clone, Copy, Debug)]
pub struct HdmiModeset {
    /// Pipe (= transcoder).
    pub pipe: u8,
    /// Type-C port with a fixed HDMI connector.
    pub port: u8,
    /// Timing (TMDS clock = pixel clock at 8 bits per colour).
    pub timing: Timing,
    /// Primary plane content.
    pub plane: PlaneConfig,
    /// DVI instead of HDMI (the sink's EDID has no HDMI block).
    pub dvi: bool,
    /// The AVI infoframe sent with every picture (`None`: none, always so for DVI).
    pub avi: Option<infoframe::Avi>,
}

/// Four TMDS lanes (three data, one clock).
const LANES: u8 = 4;

/// Whether a timing can be sent over HDMI by this driver (TMDS range without scrambling).
pub fn carries(t: &Timing) -> bool {
    (c20_hdmi::MIN_KHZ..=c20_hdmi::MAX_KHZ).contains(&t.clock)
}

/// Checks before anything is touched: timing, plane, port kind, TMDS range, CDCLK.
pub fn precheck<H: Hw>(hw: &mut H, m: &HdmiModeset) -> Result<()> {
    m.timing.validate()?;
    m.plane.validate()?;
    if !port::is_tc(m.port) {
        return Err(Error::NotSupported("HDMI on ports A/B (C10 PHY)"));
    }
    if !carries(&m.timing) {
        return Err(Error::NotSupported(
            "TMDS clock above 340 MHz (needs scrambling)",
        ));
    }
    let need = cdclk::needed(&[m.timing.clock], 14);
    modeset::init_choose_ok(need)?;
    if others_running(hw, m.pipe) {
        let have = cdclk::read(hw, 14).ok_or(Error::NotSupported("CDCLK off while a pipe runs"))?;
        if have < need {
            return Err(Error::CdclkTooLow { have, need });
        }
    }
    Ok(())
}

/// Transcoder function word: port, HDMI/DVI, 8 bpc, four lanes, sync polarity.
pub fn func_bits(m: &HdmiModeset) -> u32 {
    let mode = if m.dvi {
        ddi::DdiMode::Dvi
    } else {
        ddi::DdiMode::Hdmi
    };
    let mut func =
        ddi::port_bits_tgl(m.port) | mode.bits() | ddi::bpc_bits(8).unwrap_or(0) | (3 << 1);
    if m.timing.flags & FLAG_PHSYNC != 0 {
        func |= ddi::FUNC_PHSYNC;
    }
    if m.timing.flags & FLAG_PVSYNC != 0 {
        func |= ddi::FUNC_PVSYNC;
    }
    func
}

/// Pipe side: timings, DDB/watermarks, plane, transcoder on.
fn enable_pipe<H: Hw>(hw: &mut H, m: &HdmiModeset) -> Result<()> {
    let t = m.pipe;
    mode::write_regs(hw, t, &m.timing, 14);
    hw.write(pipe(t, regs::PIPE_MISC), 0);
    let lat = wm::read_latency(hw);
    let cpp = plane::bytes_per_pixel(m.plane.format).ok_or(Error::Invalid("pixel format"))?;
    let (clock, htotal) = (m.timing.clock, m.timing.htotal as u32);
    let pw = wm::level0(clock, htotal, m.plane.width, cpp, lat)?;
    let cw = wm::level0(clock, htotal, 256, 4, lat)?;
    let base = if t.is_multiple_of(2) {
        0
    } else {
        wm::PIPE_BLOCKS
    };
    wm::program(hw, t, base, &pw, &cw, clock, htotal)?;
    plane::enable(hw, t, 0, &m.plane, 14)?;
    hw.rmw(ddi::func_ctl(t), 0, ddi::FUNC_ENABLE);
    hw.write(pipe(t, regs::TRANSCONF), regs::TRANSCONF_ENABLE);
    hw.wait_set(pipe(t, regs::TRANSCONF), regs::TRANSCONF_STATE, 100_000)
        .map(|_| ())
}

/// Port side after the transcoder runs: D2D link, drive level, width, DDI buffer.
fn enable_port<H: Hw>(hw: &mut H, p: u8, owned: u8) -> Result<()> {
    hw.rmw(port::buf_ctl1(p), 0, port::BUF1_D2D_ENABLE);
    hw.wait_set(port::buf_ctl1(p), port::BUF1_D2D_STATE, 100)?;
    pll::set_levels(hw, p, owned, LANES, c20_hdmi::LEVEL)?;
    hw.rmw(
        port::buf_ctl1(p),
        port::BUF1_WIDTH_MASK | port::BUF1_REVERSAL,
        port::buf1_width_bits(LANES),
    );
    hw.write(
        ddi::buf_ctl(p),
        ddi::BUF_ENABLE | ddi::buf_width_bits(LANES),
    );
    hw.wait_clear(port::buf_ctl1(p), port::BUF1_PHY_IDLE, 10_000)
        .map(|_| ())
}

/// PLL, transcoder clock and function, pipe, port – after the Type-C PHY was taken.
fn light<H: Hw>(hw: &mut H, m: &HdmiModeset, owned: u8) -> Result<()> {
    pll::enable_hdmi(hw, m.port, owned, m.timing.clock)?;
    hw.write(ddi::clk_sel(m.pipe), ddi::clk_sel_bits(port::phy(m.port)));
    infoframe::send(hw, m.pipe, m.avi.as_ref().filter(|_| !m.dvi));
    hw.write(ddi::func_ctl(m.pipe), func_bits(m));
    enable_pipe(hw, m)?;
    enable_port(hw, m.port, owned)
}

/// Lights `m.port` with `m.timing` on `m.pipe`. On error pipe and port are off again and the
/// Type-C PHY is given back.
pub fn enable_hdmi<H: Hw>(hw: &mut H, m: &HdmiModeset) -> Result<()> {
    precheck(hw, m)?;
    prepare_core(hw, m.pipe, m.timing.clock)?;
    let owned = tc_connect(hw, m.port)?;
    let r = light(hw, m, owned);
    if r.is_err() {
        let _ = disable(hw, m.pipe, m.port);
    }
    r
}

/// Turns pipe `t` and HDMI port `p` off and gives the Type-C PHY back. Every step runs; the first
/// error is returned.
pub fn disable<H: Hw>(hw: &mut H, t: u8, p: u8) -> Result<()> {
    plane::disable(hw, t, 0);
    hw.rmw(pipe(t, regs::TRANSCONF), regs::TRANSCONF_ENABLE, 0);
    let off = hw
        .wait_clear(pipe(t, regs::TRANSCONF), regs::TRANSCONF_STATE, 100_000)
        .map(|_| ());
    hw.rmw(ddi::func_ctl(t), ddi::FUNC_ENABLE, 0);
    infoframe::send(hw, t, None);
    let port_off = modeset::disable_port(hw, t, p);
    tc_disconnect(hw, p);
    off.and(port_off)
}

/// Replaces `old` (what runs now on this output, if anything) by `new`; nothing is touched when
/// `new` fails the checks; when it fails later, `old` is lit again and its outcome returned too.
pub fn switch_hdmi<H: Hw>(
    hw: &mut H,
    old: Option<&HdmiModeset>,
    new: &HdmiModeset,
) -> core::result::Result<(), (Error, Option<Result<()>>)> {
    precheck(hw, new).map_err(|e| (e, None))?;
    if let Some(o) = old {
        let _ = disable(hw, o.pipe, o.port);
    }
    enable_hdmi(hw, new).map_err(|e| (e, old.map(|o| enable_hdmi(hw, o))))
}

#[cfg(test)]
#[path = "modeset_hdmi_tests.rs"]
mod tests;
