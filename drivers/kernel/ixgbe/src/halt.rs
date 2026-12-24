//! Reset and teardown. A card that still has requests under way when it is reset may lose track of them (82599
//! datasheet §4.2.1.6.1, §5.2.5.3.2): the driver asks for silence first, and where the card does not get there it
//! empties the way to PCI Express and resets twice.

use crate::regs::*;
use crate::{gone, wait, Card, Fault, Seen};

/// Time for the requests under way to end.
const SILENCE_US: u32 = 100_000;
const RESET_US: u32 = 1_000_000;

/// Every source of interrupts off.
pub fn quiet(c: &mut impl Card) {
    c.write(EIMC, 0x7fff_ffff);
    EIMC_EX.iter().for_each(|r| c.write(*r, u32::MAX));
}

/// No new requests, and the ones under way are done. `No`: not within the time.
fn silence(c: &mut impl Card) -> Seen {
    c.change(CTRL, 0, CTRL_GIO_DIS);
    wait(c, STATUS, STATUS_GIO, 0, SILENCE_US)
}

/// Empties the card's buffers towards PCI Express; nothing goes out on the wire meanwhile.
fn empty(c: &mut impl Card) {
    let normal = c.read(HLREG0);
    c.write(HLREG0, normal | HLREG0_LOOP);
    let _ = c.read(STATUS);
    c.wait_us(3_000);
    let ext = c.read(GCR_EXT);
    c.write(GCR_EXT, ext | GCR_EXT_CLEAR);
    let _ = c.read(STATUS);
    c.wait_us(20);
    c.write(GCR_EXT, ext);
    c.write(HLREG0, normal);
}

fn once(c: &mut impl Card) -> Result<(), Fault> {
    c.change(CTRL, 0, CTRL_RST);
    // nobody talks to the card in the first millisecond
    c.wait_us(1_000);
    match wait(c, CTRL, CTRL_RST, 0, RESET_US) {
        Seen::Yes => Ok(()),
        Seen::No => Err(Fault::Reset),
        Seen::Gone => Err(Fault::Gone),
    }
}

/// Resets the card: afterwards no ring runs, no interrupt is on and it touches no memory.
pub fn reset(c: &mut impl Card) -> Result<(), Fault> {
    quiet(c);
    match silence(c) {
        Seen::Yes => once(c)?,
        Seen::No => {
            empty(c);
            once(c)?;
            c.wait_us(1_000);
            once(c)?;
        }
        Seen::Gone => return Err(Fault::Gone),
    }
    c.wait_us(100_000);
    // the card reads its memory (MAC address) by itself; the start looks whether there is one
    wait(c, EEC, EEC_READ, EEC_READ, 500_000);
    quiet(c);
    let _ = c.read(EICR);
    if gone(c) { Err(Fault::Gone) } else { Ok(()) }
}

/// Teardown: nothing more is received or sent, no interrupt, no access to memory, and the card's firmware has it back.
/// `Ok` only when the card confirmed the reset – or is gone: then it reaches no memory either.
pub fn stop(c: &mut impl Card) -> Result<(), Fault> {
    if gone(c) {
        return Ok(());
    }
    quiet(c);
    c.change(RXCTRL, RXCTRL_ON, 0);
    c.change(TXDCTL, QUEUE_ON, QUEUE_FLUSH);
    c.change(RXDCTL, QUEUE_ON, 0);
    // (a queue that does not end is ended by the reset)
    wait(c, RXDCTL, QUEUE_ON, 0, 10_000);
    wait(c, TXDCTL, QUEUE_ON, 0, 10_000);
    let r = reset(c);
    if r != Err(Fault::Gone) {
        c.change(CTRL_EXT, CTRL_EXT_DRV_LOAD, 0);
    }
    r.or_else(|f| if f == Fault::Gone { Ok(()) } else { Err(f) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Bad, Sim};

    fn running(bad: Bad) -> Sim {
        let mut s = Sim::new(false);
        crate::start::start(&mut s, &crate::start::Rings::at(0x10_0000, 0x20_0000, 256, 2048)).unwrap();
        s.bad = bad;
        s
    }

    #[test]
    fn a_running_card_is_silent_after_the_teardown() {
        let mut s = running(Bad::Nothing);
        assert!(s.works());
        assert_eq!(stop(&mut s), Ok(()));
        assert!(s.silent(), "{s:?}");
        assert_eq!((s.resets, s.read(CTRL_EXT) & CTRL_EXT_DRV_LOAD), (2, 0), "one at the start, one now");
        assert_eq!(s.told_too_early, 0);
    }

    #[test]
    fn requests_that_do_not_end_take_two_resets_and_an_empty_way() {
        let mut s = running(Bad::Dma);
        assert_eq!(stop(&mut s), Ok(()));
        assert!(s.silent() && s.emptied);
        assert_eq!(s.resets, 3);
        assert_eq!(s.read(HLREG0) & HLREG0_LOOP, 0);
    }

    #[test]
    fn a_reset_that_hangs_is_no_confirmation() {
        let mut s = running(Bad::Reset);
        assert_eq!(stop(&mut s), Err(Fault::Reset));
        assert!(s.waited_us < 3_000_000, "{}", s.waited_us);
        assert!(!s.interrupts_on(), "at least it says nothing more");
    }

    #[test]
    fn a_card_that_was_pulled_is_let_go_of_at_once() {
        let mut s = running(Bad::Nothing);
        s.pull();
        s.waited_us = 0;
        assert_eq!((stop(&mut s), s.waited_us), (Ok(()), 0));
    }

    #[test]
    fn pulled_at_any_moment_the_teardown_ends_soon() {
        for bad in [Bad::Nothing, Bad::Dma, Bad::Reset] {
            let mut whole = running(bad);
            let before = whole.accesses;
            let _ = stop(&mut whole);
            let all = whole.accesses - before;
            for n in 0..all.min(3_000) {
                let mut s = running(bad);
                s.pull_after(n);
                s.waited_us = 0;
                assert_eq!(stop(&mut s), Ok(()), "{bad:?} after {n} accesses");
                assert!(s.waited_us < 3_000_000);
            }
        }
    }
}
