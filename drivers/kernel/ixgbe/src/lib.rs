//! # ultar-ixgbe - what the Intel 10-gigabit cards are told, apart from the memory they use
//!
//! **Area:** drivers, kernel part (OFFEN-PLAN 3.20, 7.18). 82599, X540, X550 family and E610: reset, the start of one
//! receive and one send ring, interrupts, the teardown while the system runs, the link – for the E610 through the
//! commands its firmware takes ([`aci`]). QEMU has no model of these cards; therefore every step is a function over
//! [`Card`] and runs in the tests against a card made of registers ([`sim`]), which can also refuse, be late, lose its
//! firmware or vanish at any access.
//!
//! Sources: the public Intel datasheets of the 82599, X550 and E610; numbers of the E610's firmware commands from
//! FreeBSD's ix(4) (BSD-3-Clause).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod aci;
pub mod halt;
pub mod regs;
pub mod start;

#[cfg(test)]
pub mod sim;

/// The card's registers and time, as the place provides them where the driver runs.
pub trait Card {
    /// Reads the register at byte offset `reg` of BAR 0.
    fn read(&mut self, reg: u32) -> u32;
    /// Writes it.
    fn write(&mut self, reg: u32, v: u32);
    /// Waits that long.
    fn wait_us(&mut self, us: u32);

    /// Changes the bits `off` to 0 and `on` to 1.
    fn change(&mut self, reg: u32, off: u32, on: u32) {
        let v = self.read(reg);
        self.write(reg, v & !off | on);
    }
}

/// What a card did not do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// It answers no more (pulled out, or its link is down).
    Gone,
    /// The reset did not end.
    Reset,
    /// The receive ring did not start.
    Receive,
    /// The send ring did not start.
    Send,
    /// No MAC address in its memory.
    Address,
}

impl Fault {
    /// For the log.
    pub fn text(self) -> &'static str {
        match self {
            Fault::Gone => "karte antwortet nicht",
            Fault::Reset => "ruecksetzen haengt",
            Fault::Receive => "empfangsring startet nicht",
            Fault::Send => "sendering startet nicht",
            Fault::Address => "keine MAC-Adresse im NVM",
        }
    }
}

/// Outcome of waiting for bits of a register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Seen {
    Yes,
    No,
    Gone,
}

/// Whether the card answers no more: a register that never reads all ones does.
pub fn gone(c: &mut impl Card) -> bool {
    c.read(regs::STATUS) == u32::MAX
}

/// Waits until the bits `mask` of `reg` read `want`, at most `us` microseconds.
fn wait(c: &mut impl Card, reg: u32, mask: u32, want: u32, us: u32) -> Seen {
    const STEP_US: u32 = 50;
    let mut left = us;
    loop {
        let v = c.read(reg);
        if v == u32::MAX && gone(c) {
            return Seen::Gone;
        }
        if v & mask == want {
            return Seen::Yes;
        }
        if left == 0 {
            return Seen::No;
        }
        let step = left.min(STEP_US);
        c.wait_us(step);
        left -= step;
    }
}
