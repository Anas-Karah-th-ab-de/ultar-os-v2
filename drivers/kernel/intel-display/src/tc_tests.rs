//! Tests of the Type-C port modes: the mode from the live status (with the status captured on
//! the Beelink), connecting on both routes, the change between them, time-outs, the trackers
//! of the hot-plug path and the fate of a lit port.

use super::*;
use crate::error::Error;
use crate::regs::irq;
use crate::regs::port::aux as auxbits;
use crate::sim::Sim;
use alloc::boxed::Box;

const TC1: u8 = 3;
const TC4: u8 = 6;

fn live(legacy: bool, dp_alt: bool, tbt: bool) -> TcLive {
    TcLive {
        legacy,
        dp_alt,
        tbt,
    }
}

/// A Type-C port whose TCSS answers: power state follows the request, PHY ready.
fn tcss_answers(s: &mut Sim, p: u8) {
    s.set(port::tcss_ddi_status(p), port::TCSS_READY);
    s.on_write(
        port::buf_ctl1(p),
        Box::new(|regs, reg, v| {
            let n = if v & port::BUF1_TCSS_POWER_REQUEST != 0 {
                v | port::BUF1_TCSS_POWER_STATE
            } else {
                v & !port::BUF1_TCSS_POWER_STATE
            };
            regs.insert(reg, n);
        }),
    );
}

#[test]
fn mode_from_the_live_status() {
    for w in [Wiring::Unknown, Wiring::Legacy, Wiring::TypeC] {
        assert_eq!(mode_of(live(false, false, false), w), TcMode::Disconnected);
        assert_eq!(mode_of(live(false, true, false), w), TcMode::DpAlt);
        assert_eq!(mode_of(live(false, false, true), w), TcMode::Tbt);
        // DP-alt wins over Thunderbolt
        assert_eq!(mode_of(live(false, true, true), w), TcMode::DpAlt);
    }
    // legacy wins where the PCH pin is wired (or nothing says it is not)
    for w in [Wiring::Unknown, Wiring::Legacy] {
        assert_eq!(mode_of(live(true, false, false), w), TcMode::Legacy);
        assert_eq!(mode_of(live(true, true, true), w), TcMode::Legacy);
    }
    // a USB-C socket: the PCH pin says nothing
    assert_eq!(
        mode_of(live(true, false, false), Wiring::TypeC),
        TcMode::Disconnected
    );
    assert_eq!(mode_of(live(true, false, true), Wiring::TypeC), TcMode::Tbt);
    assert_eq!(TcMode::Tbt.name(), "tbt");
    assert_eq!(TcMode::Disconnected.name(), "none");
}

/// The live status captured on the Beelink (SDEISR 0x0b003006, monitor on the DP socket of
/// TC4, no dock): today's ports come out as they are driven today.
#[test]
fn captured_beelink_status_gives_todays_modes() {
    let mut s = Sim::new();
    s.set(irq::SDE_ISR, 0x0b00_3006);
    assert_eq!(live_mode(&mut s, TC4, Wiring::Unknown), TcMode::Legacy);
    assert_eq!(live_mode(&mut s, TC4, Wiring::Legacy), TcMode::Legacy);
    assert_eq!(live_mode(&mut s, 5, Wiring::Unknown), TcMode::Disconnected);
    // the PCH pins of TC1/TC2 read 1 in that capture: without the VBT's word they stay
    // "legacy" as before, with it they are empty USB-C sockets
    assert_eq!(live_mode(&mut s, TC1, Wiring::Unknown), TcMode::Legacy);
    assert_eq!(live_mode(&mut s, TC1, Wiring::TypeC), TcMode::Disconnected);
    let all = [
        (TC1, Wiring::TypeC),
        (4, Wiring::TypeC),
        (5, Wiring::Legacy),
        (TC4, Wiring::Legacy),
        (1, Wiring::Unknown),
    ];
    assert_eq!(
        live_modes(&mut s, &all),
        [
            TcMode::Disconnected,
            TcMode::Disconnected,
            TcMode::Disconnected,
            TcMode::Legacy
        ]
    );
    // a dock on TC1 on top of that capture
    s.set(irq::PICA_ISR, irq::pica_tbt(0));
    assert_eq!(live_mode(&mut s, TC1, Wiring::TypeC), TcMode::Tbt);
    assert_eq!(live_mode(&mut s, TC1, Wiring::Unknown), TcMode::Legacy);
    assert_eq!(live_mode(&mut s, TC4, Wiring::Legacy), TcMode::Legacy);
    // ports A/B
    assert_eq!(live_mode(&mut s, 1, Wiring::Unknown), TcMode::Disconnected);
    s.set(irq::SDE_ISR, irq::sde_ddi(1));
    assert_eq!(live_mode(&mut s, 1, Wiring::Unknown), TcMode::Legacy);
}

/// Legacy, DP-alt and nothing attached: `connect` writes what `tc_connect` wrote before.
#[test]
fn without_a_thunderbolt_partner_the_phy_is_taken_as_before() {
    for (sde, pica, wiring) in [
        (irq::sde_tc(3), 0, Wiring::Unknown),
        (irq::sde_tc(3), 0, Wiring::Legacy),
        (0, irq::pica_dp_alt(3), Wiring::TypeC),
        (0, 0, Wiring::Unknown),
    ] {
        let mut old = Sim::new();
        tcss_answers(&mut old, TC4);
        let owned = modeset::tc_connect(&mut old, TC4).unwrap();
        for probe in [false, true] {
            let mut new = Sim::new();
            tcss_answers(&mut new, TC4);
            new.set(irq::SDE_ISR, sde);
            new.set(irq::PICA_ISR, pica);
            let route = if probe {
                connect_for_probe(&mut new, TC4, wiring)
            } else {
                connect(&mut new, TC4, wiring)
            };
            assert_eq!(route, Ok(Route::Phy { owned }));
            assert_eq!(new.writes, old.writes);
        }
    }
    // ports A/B: nothing to take
    let mut s = Sim::new();
    assert_eq!(
        connect(&mut s, 1, Wiring::Unknown),
        Ok(Route::Phy { owned: BOTH_LANES })
    );
    assert!(s.writes.is_empty());
}

#[test]
fn a_held_phy_is_kept_for_probing() {
    let mut s = Sim::new();
    s.set(irq::SDE_ISR, irq::sde_tc(3));
    s.set(port::buf_ctl1(TC4), port::BUF1_TC_PHY_OWNERSHIP);
    assert_eq!(
        connect_for_probe(&mut s, TC4, Wiring::Legacy),
        Ok(Route::Phy { owned: BOTH_LANES })
    );
    assert!(s.writes.is_empty());
}

#[test]
fn thunderbolt_connects_through_the_tunnel_without_the_phy() {
    let mut s = Sim::new();
    s.set(irq::PICA_ISR, irq::pica_tbt(0));
    let t0 = s.now_us();
    assert_eq!(connect(&mut s, TC1, Wiring::TypeC), Ok(Route::Tunnel));
    assert_eq!(Route::Tunnel.owned(), 0);
    // no TCSS power request, no ownership, no PHY message
    assert!(s.writes_to(port::buf_ctl1(TC1)).is_empty());
    assert!(s.writes_to(port::msgbus_ctl(TC1, 0)).is_empty());
    // AUX goes to the Thunderbolt controller and has power (which keeps TC-cold away)
    assert_eq!(
        s.get(port::aux_ctl(TC1)),
        auxbits::TBT_IO | auxbits::POWER_REQUEST
    );
    assert!(aux::is_tunnel(&mut s, TC1));
    assert!(s.now_us() - t0 >= 600);
    // connecting again changes nothing
    let n = s.writes.len();
    assert_eq!(
        connect_for_probe(&mut s, TC1, Wiring::TypeC),
        Ok(Route::Tunnel)
    );
    assert_eq!(s.writes.len(), n);
    release_tunnel(&mut s, TC1);
    assert_eq!(s.get(port::aux_ctl(TC1)), 0);
    // releasing a port that is not tunnelled writes nothing
    let n = s.writes.len();
    release_tunnel(&mut s, TC1);
    release_tunnel(&mut s, 0);
    assert_eq!(s.writes.len(), n);
}

/// Monitor pulled, dock plugged in (and back) on the same socket.
#[test]
fn changing_between_dp_alt_and_thunderbolt() {
    let mut s = Sim::new();
    tcss_answers(&mut s, TC1);
    s.set(irq::PICA_ISR, irq::pica_dp_alt(0));
    assert_eq!(
        connect(&mut s, TC1, Wiring::TypeC),
        Ok(Route::Phy { owned: BOTH_LANES })
    );
    assert!(s.get(port::buf_ctl1(TC1)) & port::BUF1_TC_PHY_OWNERSHIP != 0);
    // now a dock: the PHY goes back, AUX is routed to the tunnel
    s.set(irq::PICA_ISR, irq::pica_tbt(0));
    assert_eq!(connect(&mut s, TC1, Wiring::TypeC), Ok(Route::Tunnel));
    assert_eq!(
        s.get(port::buf_ctl1(TC1)) & (port::BUF1_TC_PHY_OWNERSHIP | port::BUF1_TCSS_POWER_REQUEST),
        0
    );
    assert!(aux::is_tunnel(&mut s, TC1));
    // and a monitor again: AUX back to the PHY, the PHY taken
    s.set(irq::PICA_ISR, irq::pica_dp_alt(0));
    assert_eq!(
        connect_for_probe(&mut s, TC1, Wiring::TypeC),
        Ok(Route::Phy { owned: BOTH_LANES })
    );
    assert!(!aux::is_tunnel(&mut s, TC1));
    assert!(s.get(port::buf_ctl1(TC1)) & port::BUF1_TC_PHY_OWNERSHIP != 0);
}

/// DP-alt on a port whose TCSS never gets ready: an error after the time limit, nothing stays
/// requested (the behaviour from before, through the new entry).
#[test]
fn a_phy_that_does_not_come_times_out() {
    let mut s = Sim::new();
    s.set(irq::PICA_ISR, irq::pica_dp_alt(0));
    let r = connect(&mut s, TC1, Wiring::TypeC);
    assert!(matches!(r, Err(Error::Timeout { .. })));
    assert!(s.now_us() < 20_000);
    assert_eq!(s.get(port::buf_ctl1(TC1)), 0);
}

#[test]
fn tracker_reports_only_changes_to_and_from_thunderbolt() {
    use TcMode::*;
    let mut t = ModeTracker::default();
    assert_eq!(t.update([Tbt, Disconnected, Disconnected, Legacy]), 0);
    assert_eq!(t.update([Tbt, Disconnected, Disconnected, Legacy]), 0);
    // plain connection changes are the connection mask's business
    assert_eq!(t.update([Tbt, DpAlt, Disconnected, Disconnected]), 0);
    assert_eq!(
        t.update([Disconnected, DpAlt, Disconnected, Legacy]),
        1 << 3
    );
    assert_eq!(t.update([DpAlt, Tbt, Disconnected, Legacy]), 1 << 4);
    assert_eq!(t.update([Tbt, Tbt, Disconnected, Tbt]), (1 << 3) | (1 << 6));
}

#[test]
fn fate_of_a_lit_port() {
    use TcMode::*;
    // lit through the PHY: as before, plus the change to a dock
    assert_eq!(fate(false, true, Legacy), Fate::Keep);
    assert_eq!(fate(false, true, DpAlt), Fate::Keep);
    assert_eq!(fate(false, false, Disconnected), Fate::Gone);
    // the PCH pin of a USB-C socket still reads 1: the old criterion decides
    assert_eq!(fate(false, true, Disconnected), Fate::Keep);
    assert_eq!(fate(false, true, Tbt), Fate::Rerouted);
    // lit through the tunnel
    assert_eq!(fate(true, true, Tbt), Fate::Keep);
    assert_eq!(fate(true, false, Disconnected), Fate::Gone);
    assert_eq!(fate(true, true, Disconnected), Fate::Gone);
    assert_eq!(fate(true, true, DpAlt), Fate::Rerouted);
    assert_eq!(fate(true, true, Legacy), Fate::Rerouted);

    let mut s = Sim::new();
    s.set(irq::SDE_ISR, 0x0b00_3006);
    assert_eq!(lit_fate(&mut s, TC4, Wiring::Legacy), Fate::Keep);
    s.set(irq::SDE_ISR, 0);
    assert_eq!(lit_fate(&mut s, TC4, Wiring::Legacy), Fate::Gone);
    s.set(port::buf_ctl1(TC1), port::BUF1_IO_SELECT_TBT);
    s.set(irq::PICA_ISR, irq::pica_tbt(0));
    assert_eq!(lit_fate(&mut s, TC1, Wiring::TypeC), Fate::Keep);
    s.set(irq::PICA_ISR, 0);
    assert_eq!(lit_fate(&mut s, TC1, Wiring::TypeC), Fate::Gone);
}

#[test]
fn port_watch_joins_connection_and_mode_changes() {
    use TcMode::*;
    let mut w = PortWatch::default();
    assert_eq!(
        w.update(1 << 6, [Disconnected, Disconnected, Disconnected, Legacy]),
        0
    );
    // a monitor on TC1: the connection mask sees it
    assert_eq!(
        w.update(
            (1 << 3) | (1 << 6),
            [DpAlt, Disconnected, Disconnected, Legacy]
        ),
        1 << 3
    );
    // a dock in its place: the mask is the same, the mode is not
    assert_eq!(
        w.update(
            (1 << 3) | (1 << 6),
            [Tbt, Disconnected, Disconnected, Legacy]
        ),
        1 << 3
    );
    assert_eq!(
        w.update(
            (1 << 3) | (1 << 6),
            [Tbt, Disconnected, Disconnected, Legacy]
        ),
        0
    );
    assert_eq!(
        w.update(1 << 3, [Tbt, Disconnected, Disconnected, Disconnected]),
        1 << 6
    );
}
