//! A card made of registers for the tests: it does what the datasheet says, or fails in one chosen way.

use crate::aci;
use crate::regs::*;
use crate::Card;
use std::collections::BTreeMap;
use std::vec::Vec;

/// The address in its memory.
pub const MAC: [u8; 6] = [0x02, 0x4b, 0x4d, 0x10, 0x20, 0x30];

/// What it does wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bad {
    /// Nothing.
    Nothing,
    /// Its requests never end.
    Dma,
    /// A reset never ends.
    Reset,
    /// The receive ring stays off.
    ReceiveRing,
    /// The send ring stays off.
    SendRing,
    /// Its memory is empty.
    NoAddress,
    /// The firmware never answers.
    FirmwareSilent,
    /// The firmware says that the answer comes later, and it does.
    FirmwareLater,
    /// The interface is off.
    FirmwareOff,
    /// Every command is refused.
    FirmwareRefuses,
    /// The answer names another command.
    FirmwareConfused,
}

/// The card.
#[derive(Debug)]
pub struct Sim {
    regs: BTreeMap<u32, u32>,
    /// What it does wrong.
    pub bad: Bad,
    e610: bool,
    /// Time waited, accesses made.
    pub waited_us: u64,
    /// Accesses to registers.
    pub accesses: u64,
    gone_at: Option<u64>,
    /// Resets that ended.
    pub resets: u32,
    /// Accesses within the first millisecond of a reset.
    pub told_too_early: u32,
    /// The way to PCI Express was emptied.
    pub emptied: bool,
    reset_since: Option<u64>,
    link_up: bool,
    later: Option<u64>,
    /// Data and flags of the last command with data for the firmware.
    pub taken: Vec<u8>,
    /// Flags of the last command.
    pub flags: u32,
}

impl Sim {
    /// A card after power-on; `e610`: with the firmware interface and no link yet.
    pub fn new(e610: bool) -> Sim {
        let mut s = Sim {
            regs: BTreeMap::new(),
            bad: Bad::Nothing,
            e610,
            waited_us: 0,
            accesses: 0,
            gone_at: None,
            resets: 0,
            told_too_early: 0,
            emptied: false,
            reset_since: None,
            link_up: !e610,
            later: None,
            taken: Vec::new(),
            flags: 0,
        };
        s.defaults();
        s
    }

    fn defaults(&mut self) {
        self.regs.clear();
        self.regs.insert(STATUS, 0x0008_0000);
        self.regs.insert(EEC, EEC_READ);
        self.regs.insert(PF_HICR, 1);
        if self.bad != Bad::NoAddress {
            self.regs.insert(RAL0, u32::from_le_bytes([MAC[0], MAC[1], MAC[2], MAC[3]]));
            self.regs.insert(RAH0, 1 << 31 | u32::from_le_bytes([MAC[4], MAC[5], 0, 0]));
        }
    }

    /// Taken out of its slot now.
    pub fn pull(&mut self) {
        self.gone_at = Some(0);
    }

    /// Taken out after `n` more accesses.
    pub fn pull_after(&mut self, n: u64) {
        self.gone_at = Some(self.accesses + n);
    }

    fn get(&self, r: u32) -> u32 {
        self.regs.get(&r).copied().unwrap_or(0)
    }

    /// It receives and sends: both rings on, addresses known, no loop.
    pub fn works(&self) -> bool {
        let on = |r| self.get(r) & QUEUE_ON != 0;
        on(RXDCTL) && on(TXDCTL) && self.get(RXCTRL) & RXCTRL_ON != 0 && self.get(DMATXCTL) & 1 != 0 && self.get(RDLEN) != 0 && self.get(HLREG0) & HLREG0_LOOP == 0
            && self.get(CTRL_EXT) & CTRL_EXT_DRV_LOAD != 0 && self.get(CTRL) & CTRL_GIO_DIS == 0
    }

    /// Any source of interrupts is on.
    pub fn interrupts_on(&self) -> bool {
        self.get(EIMS) != 0
    }

    /// It neither receives nor sends nor interrupts, and its firmware has it back.
    pub fn silent(&self) -> bool {
        let off = |r| self.get(r) & QUEUE_ON == 0;
        off(RXDCTL) && off(TXDCTL) && self.get(RXCTRL) & RXCTRL_ON == 0 && !self.interrupts_on() && self.get(CTRL_EXT) & CTRL_EXT_DRV_LOAD == 0
    }

    /// One access: `true` when nobody is there any more.
    fn access(&mut self, reg: u32) -> bool {
        let gone = self.gone_at.is_some_and(|n| self.accesses >= n);
        self.accesses += 1;
        if let Some(t) = self.reset_since {
            self.told_too_early += u32::from(self.waited_us < t + 1_000 && reg != CTRL);
            if self.waited_us >= t + 1_500 && self.bad != Bad::Reset {
                self.reset_since = None;
                self.resets += 1;
                self.defaults();
            }
        }
        gone
    }

    fn firmware(&mut self) {
        let words: Vec<u32> = (0..8).map(|i| self.get(PF_HIDA + i * 4)).collect();
        let (op, len) = ((words[0] >> 16) as u16, words[1] as usize);
        self.flags = words[0] & 0xffff;
        if words[0] & 0x400 != 0 {
            self.taken = (0..len).map(|i| self.get(PF_HIBA + i as u32 / 4 * 4).to_le_bytes()[i % 4]).collect();
        }
        let mut answer = [words[0] & 0xffff_1fff, words[1], 0, 0, 0, 0, 0, 0];
        match op {
            aci::GET_VER => answer[6] = u32::from_le_bytes([0, 1, 2, 3]),
            aci::RESTART_AN => self.link_up = true,
            aci::GET_LINK => {
                let mut b = [0u8; aci::LINK_LEN];
                (b[2], b[10]) = if self.link_up { (1, 1 << 5) } else { (0, 0) };
                for (i, w) in b.chunks(4).enumerate() {
                    self.regs.insert(PF_HIBA + i as u32 * 4, u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
                }
            }
            _ => {}
        }
        match self.bad {
            Bad::FirmwareSilent => return,
            Bad::FirmwareRefuses => answer[1] |= 9 << 16,
            Bad::FirmwareConfused => answer[0] ^= 1 << 16,
            _ => {}
        }
        if self.bad == Bad::FirmwareLater {
            self.regs.insert(PF_HICR, 1 | 1 << 1 | 1 << 2);
            (0..8).for_each(|i| _ = self.regs.insert(PF_HIDA_2 + i * 4, answer[i as usize]));
            self.later = Some(self.waited_us + 5_000);
            return;
        }
        (0..8).for_each(|i| _ = self.regs.insert(PF_HIDA + i * 4, answer[i as usize]));
        self.regs.insert(PF_HICR, 1 | 1 << 2);
    }
}

impl Card for Sim {
    fn read(&mut self, reg: u32) -> u32 {
        if self.access(reg) {
            return u32::MAX;
        }
        if self.later.is_some_and(|t| self.waited_us >= t) {
            self.later = None;
            self.regs.insert(PF_HICR, 1 | 1 << 3);
        }
        match reg {
            PF_HICR if !self.e610 || self.bad == Bad::FirmwareOff => 0,
            // it asks for memory as long as a ring runs and nobody told it to be silent
            STATUS => self.get(STATUS) & !STATUS_GIO | if self.bad == Bad::Dma && !self.emptied || self.get(CTRL) & CTRL_GIO_DIS == 0 { STATUS_GIO } else { 0 },
            LINKS if self.link_up => 1 << 30 | 3 << 28,
            _ => self.get(reg),
        }
    }

    fn write(&mut self, reg: u32, v: u32) {
        if self.access(reg) {
            return;
        }
        match reg {
            EIMC => _ = self.regs.insert(EIMS, self.get(EIMS) & !v),
            EIMS => _ = self.regs.insert(EIMS, self.get(EIMS) | v),
            CTRL if v & CTRL_RST != 0 => {
                self.regs.insert(CTRL, v);
                self.reset_since = Some(self.waited_us);
            }
            RXDCTL if self.bad == Bad::ReceiveRing => _ = self.regs.insert(reg, v & !QUEUE_ON),
            TXDCTL if self.bad == Bad::SendRing => _ = self.regs.insert(reg, v & !QUEUE_ON),
            GCR_EXT if v & GCR_EXT_CLEAR != 0 => {
                assert_ne!(self.get(HLREG0) & HLREG0_LOOP, 0, "emptied while frames go out");
                self.emptied = true;
            }
            PF_HICR if v & 1 << 1 != 0 => {
                self.regs.insert(reg, v);
                self.firmware();
            }
            _ => _ = self.regs.insert(reg, v),
        }
    }

    fn wait_us(&mut self, us: u32) {
        self.waited_us += us as u64;
    }
}
