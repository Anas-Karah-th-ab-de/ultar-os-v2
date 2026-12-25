//! The mode set on port A: a notebook's built-in panel behind the C10 PHY, with a list of its own link rates.

use super::tests::{engine_at, request, Shared};
use super::*;
use crate::cdclk;
use crate::dp::sink::FakeSink;
use crate::phy::sim_phy::Phy;
use crate::sim::Sim;

const PORT_A: u8 = 0;

struct Notebook {
    s: Sim,
    m: DpModeset,
    sink: Shared<FakeSink>,
    phy: Shared<Phy>,
}

#[cfg(test)]
impl Notebook {
    /// A panel of eDP 1.4 on port A: it names no highest rate, but lists 1.62, 2.16 and 2.43 Gbit/s, on two lanes.
    fn new() -> Notebook {
        let (mut s, sink, phy) = engine_at(PORT_A);
        {
            let mut k = sink.borrow_mut();
            k.dpcd[..4].copy_from_slice(&[0x14, 0, 0xc2, 0x01]);
            k.dpcd[0x700] = dpcd::EDP_14;
            for (i, r) in [8_100u16, 10_800, 12_150].iter().enumerate() {
                k.dpcd[0x10 + 2 * i..0x12 + 2 * i].copy_from_slice(&r.to_le_bytes());
            }
        }
        let caps = read_panel_caps(&mut s, PORT_A, 14).unwrap();
        let m = DpModeset {
            port: PORT_A,
            panel: true,
            ..request(caps)
        };
        Notebook { s, m, sink, phy }
    }

    /// What the panel was told.
    fn told(&self, a: usize) -> u8 {
        self.sink.borrow().dpcd[a]
    }

    /// A register of the PHY.
    fn wire(&self, lane: u8, a: u16) -> Option<u8> {
        self.phy.borrow().regs.get(&(lane, a)).copied()
    }
}

#[test]
fn lights_the_panel_and_turns_it_off_again() {
    let mut n = Notebook::new();
    let cfg = enable_dp(&mut n.s, &n.m).unwrap();
    assert_eq!((cfg.rate, cfg.lanes), (243_000, 2));
    // the panel was told the place of the rate in its list, not a rate
    assert_eq!([0x100, 0x101, 0x115, 0x600].map(|a| n.told(a)), [0, 0x82, 2, 1]);
    // the PLL has the words of 2.43 Gbit/s, two of four transmitters run, a panel's drive strength
    assert_eq!([0xc00, 0xc02].map(|a| n.wire(0, a)), [Some(0x34), Some(0xda)]);
    assert_eq!([0x402, 0x602].map(|a| n.wire(1, a)), [Some(0x40); 2]);
    assert_eq!([0xc23, 0xc31].map(|a| n.wire(0, a)), [Some(4 << 5), Some(2 << 5)]);
    let s = &mut n.s;
    assert!(pll::enabled(s, PORT_A));
    assert_eq!(s.get(ddi::clk_valfreq(PORT_A)), 243_000);
    // routed to the first PHY and port, and nothing of a Type-C port was touched
    assert_eq!(s.get(ddi::clk_sel(0)), 1 << 28);
    let func = s.get(ddi::func_ctl(0));
    assert_eq!(func & ddi::FUNC_PORT_MASK_TGL, 1 << 27);
    assert!(func & ddi::FUNC_ENABLE != 0);
    assert!(s.get(pipe(0, regs::TRANSCONF)) & regs::TRANSCONF_STATE != 0);
    let tc_bits = port::BUF1_TCSS_POWER_REQUEST | port::BUF1_TC_PHY_OWNERSHIP;
    assert_eq!(s.get(port::buf_ctl1(PORT_A)) & tc_bits, 0);

    disable(s, 0, PORT_A).unwrap();
    assert!(!pll::enabled(s, PORT_A));
    // the lanes sleep in the state of this PHY
    let lanes = port::buf2_powerdown_state(0, 9) | port::buf2_powerdown_state(1, 9);
    let mask = port::buf2_powerdown_state(0, 0xf) | port::buf2_powerdown_state(1, 0xf);
    assert_eq!(s.get(port::buf_ctl2(PORT_A)) & mask, lanes);
    assert_eq!(n.told(0x600), 2);
    // and the picture comes back
    enable_dp(&mut n.s, &n.m).unwrap();
}

#[test]
fn a_panel_with_six_bits_per_colour_gets_six_and_dithering() {
    let mut n = Notebook::new();
    n.m.bpc = 6;
    // three quarters of the data: the next rate below carries it
    let cfg = enable_dp(&mut n.s, &n.m).unwrap();
    assert_eq!((cfg.rate, cfg.lanes), (216_000, 2));
    let func = n.s.get(ddi::func_ctl(0));
    assert_eq!(ddi::bpc_from_bits(func), 6);
    assert_eq!(n.s.get(pipe(0, regs::PIPE_MISC)), 0x50);
    assert_eq!(n.s.get(ddi::msa_misc(0)), ddi::msa_misc_bits(6));
}

#[test]
fn a_mode_beyond_the_panel_touches_nothing() {
    let Notebook { mut s, mut m, .. } = Notebook::new();
    m.timing.clock *= 2;
    let before = s.get(cdclk::CDCLK_CTL);
    assert!(enable_dp(&mut s, &m).is_err());
    assert_eq!(s.get(cdclk::CDCLK_CTL), before);
    assert_eq!(s.writes_to(port::clock_ctl(PORT_A)).len(), 0);
}

#[test]
fn a_socket_on_port_a_is_driven_harder_at_the_two_highest_rates() {
    let (mut s, sink, phy) = engine_at(PORT_A);
    sink.borrow_mut().dpcd[..4].copy_from_slice(&[0x12, 0x14, 0xc1, 0x01]);
    let caps = read_caps(&mut s, PORT_A, 14).unwrap();
    let m = DpModeset {
        port: PORT_A,
        ..request(caps)
    };
    // one lane carries 1080p60 only at 5.4 Gbit/s
    let cfg = enable_dp(&mut s, &m).unwrap();
    assert_eq!((cfg.rate, cfg.lanes), (540_000, 1));
    assert_eq!(sink.borrow().dpcd[0x100], 0x14);
    assert_eq!(phy.borrow().regs.get(&(0, 0xc23)), Some(&(5 << 5)));
}
