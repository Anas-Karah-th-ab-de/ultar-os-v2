//! A DisplayPort monitor behind a USB4/Thunderbolt dock on TC1 of the simulated display engine:
//! the mode set through the tunnel (no PHY register, the Thunderbolt clock, AUX through the
//! Thunderbolt controller), turning it off, the failures that must leave the port dark within
//! their time limits, and the change between a dock and a DP-alt monitor on the same socket.

use super::tests::{engine, request};
use super::*;
use crate::dp::sink::FakeSink;
use crate::phy::sim_phy;
use crate::phy::tbt::tests::{clock_answers, TC1};
use crate::regs::irq;
use crate::regs::port::aux as auxbits;
use crate::sim::Sim;
use alloc::boxed::Box;
use alloc::rc::Rc;
use core::cell::RefCell;

/// The engine of `tests.rs` with a USB-C socket on TC1: its PHY and TCSS answer, a sink answers
/// on its AUX channel (trained at once), and a dock's tunnel shows in the live status.
fn dock() -> (Sim, Rc<RefCell<FakeSink>>, Rc<RefCell<sim_phy::Phy>>) {
    let (mut s, _monitor_on_tc4) = engine();
    let phy = sim_phy::attach(&mut s, TC1);
    clock_answers(&mut s, TC1);
    let sink = FakeSink::attach(&mut s, TC1);
    sink.borrow_mut().dpcd[0x202..0x205].copy_from_slice(&[0x77, 0x77, 0x01]);
    s.set(port::tcss_ddi_status(TC1), port::TCSS_READY);
    s.on_write(
        port::buf_ctl1(TC1),
        Box::new(|regs, reg, v| {
            let follow = |n: u32, on: bool, bit: u32| if on { n | bit } else { n & !bit };
            let mut n = v | port::BUF1_SOC_PHY_READY;
            n = follow(
                n,
                v & port::BUF1_TCSS_POWER_REQUEST != 0,
                port::BUF1_TCSS_POWER_STATE,
            );
            n = follow(n, v & port::BUF1_D2D_ENABLE != 0, port::BUF1_D2D_STATE);
            let ddi_on = regs.get(&ddi::buf_ctl(TC1)).copied().unwrap_or(0) & ddi::BUF_ENABLE != 0;
            regs.insert(reg, follow(n, !ddi_on, port::BUF1_PHY_IDLE));
        }),
    );
    s.set(
        port::buf_ctl1(TC1),
        port::BUF1_SOC_PHY_READY | port::BUF1_PHY_IDLE,
    );
    s.on_write(
        ddi::buf_ctl(TC1),
        Box::new(|regs, _, v| {
            let r = port::buf_ctl1(TC1);
            let b = regs.get(&r).copied().unwrap_or(0);
            regs.insert(
                r,
                if v & ddi::BUF_ENABLE != 0 {
                    b & !port::BUF1_PHY_IDLE
                } else {
                    b | port::BUF1_PHY_IDLE
                },
            );
        }),
    );
    s.set(irq::PICA_ISR, irq::pica_tbt(0));
    (s, sink, phy)
}

/// Probes the sink on TC1 as the kernel does and builds the mode set request.
fn probe(s: &mut Sim) -> Result<(Route, DpModeset)> {
    let route = tc::connect_for_probe(s, TC1, Wiring::TypeC)?;
    aux::power_on(s, TC1);
    let caps = read_caps(s, TC1, 14)?;
    let m = DpModeset {
        port: TC1,
        wiring: Wiring::TypeC,
        ..request(caps)
    };
    Ok((route, m))
}

/// Whether any write to `reg` had one of `bits` set.
fn ever_wrote(s: &Sim, reg: u32, bits: u32) -> bool {
    s.writes_to(reg).iter().any(|v| v & bits != 0)
}

fn phy_untouched(s: &Sim) -> bool {
    let phy_bits = port::BUF1_TC_PHY_OWNERSHIP | port::BUF1_TCSS_POWER_REQUEST;
    (0..2).all(|l| s.writes_to(port::msgbus_ctl(TC1, l)).is_empty())
        && s.writes_to(port::buf_ctl2(TC1)).is_empty()
        && s.writes_to(port::buf_ctl3(TC1)).is_empty()
        && !ever_wrote(s, port::buf_ctl1(TC1), phy_bits)
        && !ever_wrote(
            s,
            port::clock_ctl(TC1),
            port::clk_pll_request(0) | port::clk_refclk_request(0),
        )
}

fn port_dark(s: &Sim) -> bool {
    s.get(port::clock_ctl(TC1)) == 0
        && s.get(ddi::clk_valfreq(TC1)) == 0
        && s.get(ddi::buf_ctl(TC1)) & ddi::BUF_ENABLE == 0
        && s.get(port::buf_ctl1(TC1)) & (port::BUF1_IO_SELECT_TBT | port::BUF1_D2D_ENABLE) == 0
        && s.get(port::aux_ctl(TC1)) & (auxbits::TBT_IO | auxbits::POWER_REQUEST) == 0
        && s.get(pipe(0, regs::TRANSCONF)) & regs::TRANSCONF_ENABLE == 0
}

#[test]
fn a_monitor_behind_a_dock_is_lit_through_the_tunnel() {
    let (mut s, sink, _phy) = dock();
    let (route, m) = probe(&mut s).unwrap();
    assert_eq!(route, Route::Tunnel);
    let cfg = enable_dp(&mut s, &m).unwrap();
    assert_eq!(cfg.lanes, 4);
    // the port's PHY belongs to the Thunderbolt controller: not one register of it was written
    assert!(phy_untouched(&s));
    // main link and clock come from the Thunderbolt side
    let buf1 = s.get(port::buf_ctl1(TC1));
    assert!(buf1 & port::BUF1_IO_SELECT_TBT != 0);
    assert!(buf1 & port::BUF1_D2D_ENABLE != 0);
    assert_eq!(tbt::read_rate(&mut s, TC1), Some(cfg.rate));
    assert_eq!(s.get(ddi::clk_valfreq(TC1)), cfg.rate);
    // every AUX message went to the Thunderbolt controller
    let sent: alloc::vec::Vec<u32> = s
        .writes_to(port::aux_ctl(TC1))
        .into_iter()
        .filter(|v| v & auxbits::SEND_BUSY != 0)
        .collect();
    assert!(!sent.is_empty());
    assert!(sent
        .iter()
        .all(|v| v & auxbits::TBT_IO != 0 && v & auxbits::POWER_REQUEST != 0));
    // transcoder, transport and DDI as on any DP port
    assert_eq!(s.get(ddi::clk_sel(0)), ddi::clk_sel_bits(port::phy(TC1)));
    assert!(s.get(ddi::buf_ctl(TC1)) & ddi::BUF_ENABLE != 0);
    assert_eq!(
        s.get(ddi::dp_tp_ctl(0)) & ddi::TP_TRAIN_MASK,
        ddi::TrainPattern::Normal.bits()
    );
    assert!(s.get(pipe(0, regs::TRANSCONF)) & regs::TRANSCONF_STATE != 0);
    // the sink was trained over the tunnel's AUX and woken
    assert_eq!(sink.borrow().lane_requests.last(), Some(&0x04));
    assert_eq!(sink.borrow().dpcd[0x600], 1);
    assert_eq!(
        tc::lit_fate(&mut s, TC1, Wiring::TypeC),
        tc::Fate::Keep,
        "still lit on the same route"
    );
}

#[test]
fn turning_a_tunnelled_port_off_gives_everything_back() {
    let (mut s, sink, _phy) = dock();
    let (_, m) = probe(&mut s).unwrap();
    enable_dp(&mut s, &m).unwrap();
    assert_eq!(disable(&mut s, m.pipe, m.port), Ok(()));
    tc_disconnect(&mut s, m.port);
    assert!(port_dark(&s));
    assert!(phy_untouched(&s));
    assert_eq!(sink.borrow().dpcd[0x600], 2, "sink asleep");
    assert_eq!(s.get(ddi::clk_sel(0)), 0);
    // and it comes up again
    let (route, m) = probe(&mut s).unwrap();
    assert_eq!(route, Route::Tunnel);
    enable_dp(&mut s, &m).unwrap();
    assert!(s.get(pipe(0, regs::TRANSCONF)) & regs::TRANSCONF_STATE != 0);
}

/// Time-out 1: the Thunderbolt clock never acknowledges (every link config of the fallback
/// order is tried): an error within bounded time, the port dark, nothing left requested.
#[test]
fn a_thunderbolt_clock_that_never_answers_leaves_the_port_dark() {
    let (mut s, _sink, _phy) = dock();
    let (_, m) = probe(&mut s).unwrap();
    s.on_write(port::clock_ctl(TC1), Box::new(|_, _, _| {}));
    let t0 = s.now_us();
    let r = enable_dp(&mut s, &m);
    assert!(
        matches!(r, Err(Error::Timeout { reg, .. }) if reg == port::clock_ctl(TC1)),
        "{r:?}"
    );
    assert!(s.now_us() - t0 < 200_000, "{} us", s.now_us() - t0);
    assert!(port_dark(&s));
    assert!(phy_untouched(&s));
    assert!(!ever_wrote(&s, ddi::buf_ctl(TC1), ddi::BUF_ENABLE));
    assert!(!ever_wrote(
        &s,
        pipe(0, regs::TRANSCONF),
        regs::TRANSCONF_ENABLE
    ));
}

/// Time-out 2: the tunnel carries AUX but the link never trains.
#[test]
fn a_tunnel_that_does_not_train_leaves_the_port_dark() {
    let (mut s, sink, _phy) = dock();
    let (_, m) = probe(&mut s).unwrap();
    sink.borrow_mut().dpcd[0x202..0x205].copy_from_slice(&[0, 0, 0]);
    let t0 = s.now_us();
    let r = enable_dp(&mut s, &m);
    assert!(matches!(r, Err(Error::LinkTraining(_))), "{r:?}");
    assert!(s.now_us() - t0 < 5_000_000, "{} us", s.now_us() - t0);
    assert!(port_dark(&s));
    assert!(phy_untouched(&s));
}

/// Time-out 3: the dock is pulled between probing and the mode set – AUX is silent, the port
/// stays dark. Nothing is attached now, so the attempt runs on the PHY path as before the
/// Thunderbolt branch and ends in its AUX time-out.
#[test]
fn a_dock_pulled_before_the_mode_set_leaves_the_port_dark() {
    let (mut s, _sink, _phy) = dock();
    let (_, m) = probe(&mut s).unwrap();
    s.set(irq::PICA_ISR, 0);
    s.on_write(port::aux_ctl(TC1), Box::new(|_, _, _| {}));
    let t0 = s.now_us();
    let r = enable_dp(&mut s, &m);
    assert!(r.is_err(), "{r:?}");
    assert!(s.now_us() - t0 < 5_000_000, "{} us", s.now_us() - t0);
    assert!(s.get(ddi::buf_ctl(TC1)) & ddi::BUF_ENABLE == 0);
    assert!(s.get(pipe(0, regs::TRANSCONF)) & regs::TRANSCONF_ENABLE == 0);
    assert_eq!(s.get(port::buf_ctl1(TC1)) & port::BUF1_IO_SELECT_TBT, 0);
    assert_eq!(
        s.get(port::buf_ctl1(TC1)) & (port::BUF1_TC_PHY_OWNERSHIP | port::BUF1_TCSS_POWER_REQUEST),
        0
    );
}

/// The dock is replaced by a DP-alt monitor on the same socket and back: the lit port is seen
/// as rerouted, taken down, and lit on the other route.
#[test]
fn changing_between_a_dock_and_a_dp_alt_monitor() {
    let (mut s, _sink, phy) = dock();
    let (_, m) = probe(&mut s).unwrap();
    enable_dp(&mut s, &m).unwrap();

    s.set(irq::PICA_ISR, irq::pica_dp_alt(0));
    assert_eq!(tc::lit_fate(&mut s, TC1, Wiring::TypeC), tc::Fate::Rerouted);
    assert_eq!(disable(&mut s, m.pipe, m.port), Ok(()));
    tc_disconnect(&mut s, m.port);
    assert!(port_dark(&s));
    let (route, m) = probe(&mut s).unwrap();
    assert_eq!(route, Route::Phy { owned: BOTH_LANES });
    let cfg = enable_dp(&mut s, &m).unwrap();
    assert!(pll::enabled(&mut s, TC1));
    assert_eq!(pll::read_dp_rate(&mut s, TC1), Ok(Some(cfg.rate)));
    assert!(!phy.borrow().regs.is_empty(), "the PHY was programmed");
    let buf1 = s.get(port::buf_ctl1(TC1));
    assert!(buf1 & port::BUF1_TC_PHY_OWNERSHIP != 0);
    assert_eq!(buf1 & port::BUF1_IO_SELECT_TBT, 0);
    assert!(!aux::is_tunnel(&mut s, TC1));
    assert_eq!(
        s.get(port::clock_ctl(TC1)) & (port::CLK_DDI_SELECT_MASK | port::CLK_TBT_REQUEST),
        port::CLK_DDI_SELECT_MAXPCLK
    );
    assert_eq!(tc::lit_fate(&mut s, TC1, Wiring::TypeC), tc::Fate::Keep);

    // and the dock again
    s.set(irq::PICA_ISR, irq::pica_tbt(0));
    assert_eq!(tc::lit_fate(&mut s, TC1, Wiring::TypeC), tc::Fate::Rerouted);
    let _ = disable(&mut s, m.pipe, m.port);
    tc_disconnect(&mut s, m.port);
    let (route, m) = probe(&mut s).unwrap();
    assert_eq!(route, Route::Tunnel);
    enable_dp(&mut s, &m).unwrap();
    assert!(!pll::enabled(&mut s, TC1));
    assert_eq!(
        s.get(port::buf_ctl1(TC1)) & (port::BUF1_TC_PHY_OWNERSHIP | port::BUF1_TCSS_POWER_REQUEST),
        0
    );
    assert!(tbt::selected(&mut s, TC1));
    assert!(s.get(pipe(0, regs::TRANSCONF)) & regs::TRANSCONF_STATE != 0);
}

/// The dock is pulled while its monitor is lit: gone, and turning off still goes the tunnel's
/// way (the routing is read from the port, not from the live status).
#[test]
fn a_pulled_dock_is_gone_and_turned_off_cleanly() {
    let (mut s, _sink, _phy) = dock();
    let (_, m) = probe(&mut s).unwrap();
    enable_dp(&mut s, &m).unwrap();
    s.set(irq::PICA_ISR, 0);
    s.on_write(port::aux_ctl(TC1), Box::new(|_, _, _| {}));
    assert_eq!(tc::lit_fate(&mut s, TC1, Wiring::TypeC), tc::Fate::Gone);
    let t0 = s.now_us();
    // the sink does not answer the D3 write any more: reported, everything else ran
    assert!(disable(&mut s, m.pipe, m.port).is_err());
    tc_disconnect(&mut s, m.port);
    assert!(s.now_us() - t0 < 2_000_000, "{} us", s.now_us() - t0);
    assert!(port_dark(&s));
    assert!(phy_untouched(&s));
}
