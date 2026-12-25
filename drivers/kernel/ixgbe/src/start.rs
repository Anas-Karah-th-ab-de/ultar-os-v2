//! From a reset card to one that receives and sends over one ring each (legacy descriptors, 16 bytes).

use crate::regs::*;
use crate::{gone, halt, wait, Card, Fault, Seen};

/// Where the rings lie (device addresses) and how large they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rings {
    /// Receive descriptors.
    pub receive: u64,
    /// Send descriptors.
    pub send: u64,
    /// Descriptors in each.
    pub entries: u32,
    /// Bytes of one receive buffer (a multiple of 1024).
    pub buffer: u32,
}

impl Rings {
    /// Both rings.
    pub fn at(receive: u64, send: u64, entries: u32, buffer: u32) -> Rings {
        Rings { receive, send, entries, buffer }
    }
}

/// The MAC address the card loaded into receive address 0.
pub fn address(c: &mut impl Card) -> Option<[u8; 6]> {
    let (lo, hi) = (c.read(RAL0).to_le_bytes(), c.read(RAH0).to_le_bytes());
    let mac = [lo[0], lo[1], lo[2], lo[3], hi[0], hi[1]];
    (mac != [0; 6] && mac != [0xff; 6]).then_some(mac)
}

/// Resets the card and makes it ready for its rings; its MAC address.
pub fn prepare(c: &mut impl Card) -> Result<[u8; 6], Fault> {
    if gone(c) {
        return Err(Fault::Gone);
    }
    halt::reset(c)?;
    c.change(CTRL_EXT, 0, CTRL_EXT_DRV_LOAD | CTRL_EXT_NS_DIS);
    let mac = address(c).ok_or(Fault::Address)?;
    c.change(RAH0, !0xffff, 1 << 31);
    (0..128).for_each(|i| c.write(MTA + i * 4, 0));
    // the CRC is stripped in both places alike; every group (mDNS, IPv6 neighbours) and broadcasts are taken
    c.write(RXCTRL, 0);
    c.change(HLREG0, HLREG0_LOOP, HLREG0_NORMAL);
    c.change(RDRXCTL, 0, RDRXCTL_CRC_STRIP);
    c.change(FCTRL, FCTRL_ALL, FCTRL_GROUPS);
    Ok(mac)
}

/// Starts both rings; every receive descriptor but one belongs to the card.
pub fn rings(c: &mut impl Card, r: &Rings) -> Result<(), Fault> {
    c.write(SRRCTL, (r.buffer / 1024) | SRRCTL_DROP);
    queue(c, [RDBAL, RDBAH, RDLEN, RDH, RDT, RXDCTL], r.receive, r.entries, Fault::Receive)?;
    c.write(RDT, r.entries - 1);
    c.change(RXCTRL, 0, RXCTRL_ON);
    c.change(DMATXCTL, 0, 1);
    queue(c, [TDBAL, TDBAH, TDLEN, TDH, TDT, TXDCTL], r.send, r.entries, Fault::Send)
}

fn queue(c: &mut impl Card, [low, high, len, head, tail, ctl]: [u32; 6], at: u64, entries: u32, e: Fault) -> Result<(), Fault> {
    c.write(low, at as u32);
    c.write(high, (at >> 32) as u32);
    c.write(len, entries * 16);
    c.write(head, 0);
    c.write(tail, 0);
    c.change(ctl, QUEUE_FLUSH, QUEUE_ON);
    match wait(c, ctl, QUEUE_ON, QUEUE_ON, 50_000) {
        Seen::Yes => Ok(()),
        Seen::No => Err(e),
        Seen::Gone => Err(Fault::Gone),
    }
}

/// Everything from the reset to running rings.
pub fn start(c: &mut impl Card, r: &Rings) -> Result<[u8; 6], Fault> {
    let mac = prepare(c)?;
    rings(c, r)?;
    Ok(mac)
}

/// Receive queue 0 reports through entry 0 of the MSI-X table: the card masks the source when it fires (the handler
/// lets it through again), at most one message in about 200 µs.
pub fn interrupts(c: &mut impl Card) {
    c.write(GPIE, 1 << 4 | 1 << 5 | 1 << 30 | 1 << 31);
    c.change(IVAR0, 0xff, 0x80);
    c.write(EITR0, 100 << 3);
    c.write(EIAC, 1);
    c.write(EIAM, 1);
    c.write(EIMS, 1);
}

/// 82599 to X550: whether the link is up, and its speed in Mbit/s.
pub fn link(c: &mut impl Card) -> (bool, u32) {
    let v = c.read(LINKS);
    if v == u32::MAX {
        return (false, 0);
    }
    (v & 1 << 30 != 0, [0, 100, 1_000, 10_000][(v >> 28 & 3) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Bad, Sim, MAC};

    const R: Rings = Rings { receive: 0x1_2345_6000, send: 0x7000, entries: 256, buffer: 2048 };

    #[test]
    fn a_card_receives_and_sends_after_the_start() {
        let mut s = Sim::new(false);
        assert_eq!(start(&mut s, &R), Ok(MAC));
        assert!(s.works(), "{s:?}");
        assert_eq!((s.read(RDBAL), s.read(RDBAH), s.read(RDLEN), s.read(RDT)), (0x2345_6000, 1, 4096, 255));
        assert!(!s.interrupts_on());
        interrupts(&mut s);
        assert!(s.interrupts_on());
        assert_eq!(link(&mut s), (true, 10_000));
    }

    #[test]
    fn a_ring_that_does_not_start_is_named() {
        for (bad, e) in [(Bad::ReceiveRing, Fault::Receive), (Bad::SendRing, Fault::Send), (Bad::NoAddress, Fault::Address), (Bad::Reset, Fault::Reset)] {
            let mut s = Sim::new(false);
            s.bad = bad;
            assert_eq!(start(&mut s, &R), Err(e));
            // what a start left behind can be taken down (but for the reset that hangs)
            assert_eq!(halt::stop(&mut s).is_ok(), bad != Bad::Reset);
        }
    }

    #[test]
    fn started_again_after_a_teardown_it_works_again() {
        let mut s = Sim::new(false);
        for _ in 0..5 {
            start(&mut s, &R).unwrap();
            assert!(s.works());
            halt::stop(&mut s).unwrap();
            assert!(s.silent());
        }
    }

    #[test]
    fn pulled_at_any_moment_the_start_fails_soon() {
        let mut whole = Sim::new(false);
        start(&mut whole, &R).unwrap();
        for n in 0..whole.accesses {
            let mut s = Sim::new(false);
            s.pull_after(n);
            let r = start(&mut s, &R);
            // the very last accesses may still leave a card that was started
            assert!(r.is_err() || n + 3 > whole.accesses, "after {n} accesses: {r:?}");
            assert!(s.waited_us < 3_000_000);
            assert_eq!(link(&mut s), (false, 0));
        }
    }
}
