//! The HDMI mode set against the simulated display engine of the DP tests (PHY on TC4).

use super::*;
use crate::modeset::tests::{engine, TC4};
use crate::phy::{c20, c20_hdmi};
use crate::plane::XRGB8888;
use crate::sim::fhd;

fn request(timing: Timing, dvi: bool) -> HdmiModeset {
    HdmiModeset {
        pipe: 0,
        port: TC4,
        timing,
        plane: PlaneConfig {
            surf: 0x8000_0000,
            pitch: 7680,
            width: 1920,
            height: 1080,
            format: XRGB8888,
        },
        dvi,
        avi: Some(infoframe::avi(&timing, true)),
    }
}

#[test]
fn lights_1080p60_over_hdmi() {
    let (mut s, _sink) = engine();
    let phy = crate::phy::sim_phy::attach(&mut s, TC4);
    let m = request(fhd(), false);
    assert_eq!(enable_hdmi(&mut s, &m), Ok(()));
    // transcoder: TC4, HDMI mode, 8 bpc, ×4, sync high, enabled
    let func = s.get(ddi::func_ctl(0));
    assert_eq!(func, func_bits(&m) | ddi::FUNC_ENABLE);
    assert_eq!(ddi::DdiMode::from_bits(func), ddi::DdiMode::Hdmi);
    assert_eq!(func & ddi::FUNC_WIDTH_MASK, 3 << 1);
    assert!(s.get(pipe(0, regs::TRANSCONF)) & regs::TRANSCONF_STATE != 0);
    assert!(s.get(ddi::buf_ctl(TC4)) & ddi::BUF_ENABLE != 0);
    assert_eq!(s.get(ddi::clk_valfreq(TC4)), 148_500);
    assert!(pll::enabled(&mut s, TC4));
    // the tuned 148.5 MHz table went into the PHY, serdes rate says "not DP"
    let p = phy.borrow();
    let b = p.sram.get(&c20::mpllb_cfg(true, 0)) == Some(&c20_hdmi::HDMI_148_5.mpllb[0])
        || p.sram.get(&c20::mpllb_cfg(false, 0)) == Some(&c20_hdmi::HDMI_148_5.mpllb[0]);
    assert!(b, "HDMI PLL table in one context");
    assert_eq!(
        p.regs.get(&(0, c20::VDR_SERDES_RATE)).copied().unwrap_or(0) & c20::SERDES_MASK,
        0
    );
}

#[test]
fn an_hdmi_sink_gets_the_avi_infoframe_a_dvi_sink_none() {
    let (mut s, _sink) = engine();
    let _phy = crate::phy::sim_phy::attach(&mut s, TC4);
    enable_hdmi(&mut s, &request(fhd(), false)).unwrap();
    assert_eq!(s.get(infoframe::ctl(0)), infoframe::ENABLE_AVI);
    // type, version, length, the hole; then checksum and data
    assert_eq!(s.get(infoframe::avi_data(0)), 0x000d_0282);
    let sum = u32::from(infoframe::avi(&fhd(), true)[3]);
    assert_eq!(s.get(infoframe::avi_data(0) + 4), 0x0828_1200 | sum);
    assert_eq!(s.get(infoframe::avi_data(0) + 8), 16);
    // off with the output, so that a DVI or DP picture on this pipe has none
    disable(&mut s, 0, TC4).unwrap();
    assert_eq!(s.get(infoframe::ctl(0)), 0);
    enable_hdmi(&mut s, &request(fhd(), true)).unwrap();
    assert_eq!(s.get(infoframe::ctl(0)), 0);
}

#[test]
fn dvi_and_too_fast_modes() {
    let (mut s, _sink) = engine();
    let _phy = crate::phy::sim_phy::attach(&mut s, TC4);
    let m = request(fhd(), true);
    assert_eq!(ddi::DdiMode::from_bits(func_bits(&m)), ddi::DdiMode::Dvi);
    let fast = Timing {
        clock: 594_000,
        ..fhd()
    };
    assert!(!carries(&fast));
    assert!(matches!(
        precheck(&mut s, &request(fast, false)),
        Err(Error::NotSupported(_))
    ));
    // a refused mode touched nothing
    assert_eq!(s.get(ddi::func_ctl(0)), 0);
    assert!(carries(&fhd()));
}

#[test]
fn disable_turns_everything_off_and_gives_the_phy_back() {
    let (mut s, _sink) = engine();
    let _phy = crate::phy::sim_phy::attach(&mut s, TC4);
    enable_hdmi(&mut s, &request(fhd(), false)).unwrap();
    assert_eq!(disable(&mut s, 0, TC4), Ok(()));
    assert_eq!(s.get(ddi::func_ctl(0)), 0);
    assert_eq!(s.get(ddi::buf_ctl(TC4)) & ddi::BUF_ENABLE, 0);
    assert!(!pll::enabled(&mut s, TC4));
    assert_eq!(s.get(port::buf_ctl1(TC4)) & port::BUF1_TC_PHY_OWNERSHIP, 0);
}

#[test]
fn a_failed_switch_lights_the_old_mode_again() {
    let (mut s, _sink) = engine();
    let _phy = crate::phy::sim_phy::attach(&mut s, TC4);
    let old = request(fhd(), false);
    enable_hdmi(&mut s, &old).unwrap();
    // a mode with a plane too big for its timing passes no check: nothing is touched
    let mut bad = request(fhd(), false);
    bad.plane.width = 4000;
    assert!(matches!(
        switch_hdmi(&mut s, Some(&old), &bad),
        Err((_, None))
    ));
    assert!(s.get(pipe(0, regs::TRANSCONF)) & regs::TRANSCONF_STATE != 0);
}
