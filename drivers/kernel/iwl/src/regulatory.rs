//! The rules of the country the card is in: which channels it may use, where it may speak first,
//! how wide.
//!
//! The firmware knows the country (it hears the country element of the access points around and
//! holds the tables of every country) and keeps to its rules by itself. It tells them in the
//! answer to `MCC_UPDATE` – one word per channel – and says with `MCC_CHUB_UPDATE` that the
//! country has changed; the driver then asks again with the code and the source the firmware
//! named. Layouts: `fw/api/nvm-reg.h` of the open Linux driver, version 8 of the answer (the only
//! one `iwlmld` takes); order of the channels and meaning of the bits: its `iwl-nvm-parse.c`.
//!
//! What an access point says of its country in the beacon ([`Country`]) can only narrow what the
//! firmware allows, never widen it: anybody can send a beacon.

use crate::cmd::Id;
use crate::frame::{element, Bss};
use crate::vht::CENTRES_80;
use crate::{get16, get32, put16, Band, SCAN_CHANNELS};
use alloc::vec;
use alloc::vec::Vec;

/// `MCC_CHUB_UPDATE_CMD`: the firmware is in another country now.
pub const CHANGED: Id = (0x0, 0xc9);
/// `MCC_SOURCE_WIFI`: the firmware heard it from access points.
pub const FROM_AIR: u8 = 5;
/// `MCC_SOURCE_GET_CURRENT`: the driver only asks what holds.
pub const ASK: u8 = 0x10;
/// The code that goes with [`ASK`]: whatever holds.
pub const WHATEVER: [u8; 2] = *b"ZZ";
/// Element id: Country.
pub const EID_COUNTRY: u8 = 7;

/// Bits of a channel's word (`NVM_CHANNEL_*`).
mod bit {
    pub const VALID: u32 = 1 << 0;
    pub const ACTIVE: u32 = 1 << 3;
    pub const RADAR: u32 = 1 << 4;
    pub const INDOOR: u32 = 1 << 5;
    pub const W40: u32 = 1 << 9;
    pub const W80: u32 = 1 << 10;
}

/// The 2.4 and 5 GHz channels in the order of the answer; the 6 GHz channels follow (their numbers
/// start again at 1).
const ORDER: [u8; 51] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, // 2.4 GHz
    36, 40, 44, 48, 52, 56, 60, 64, 68, 72, 76, 80, 84, 88, 92, 96, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140,
    144, 149, 153, 157, 161, 165, 169, 173, 177, 181,
];
/// Most channels an answer holds (with the 59 of the 6 GHz band).
const MOST: usize = 110;

/// What the country allows on one channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Channel {
    /// Its number (2.4 and 5 GHz).
    pub number: u8,
    /// The card may speak here before it heard anybody: probe while it searches, open a network.
    pub speaks: bool,
    /// Radar has the right of way: whoever opens a network must listen for it first.
    pub radar: bool,
    /// Only inside buildings.
    pub indoor: bool,
    /// 40 MHz are allowed.
    pub wide: bool,
    /// 80 MHz are allowed.
    pub wider: bool,
}

/// The rules of a country.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Its two letters; `ZZ` and `00` are the rules for everywhere.
    pub country: [u8; 2],
    /// Where the firmware has it from (`MCC_SOURCE_*`).
    pub source: u8,
    /// The channels it allows, in rising order; what is missing is forbidden.
    pub channels: Vec<Channel>,
}

/// `MCC_UPDATE` with a code and where it comes from.
pub fn ask(country: [u8; 2], source: u8) -> Vec<u8> {
    let mut b = vec![0u8; 28];
    put16(&mut b, 0, u16::from_be_bytes(country));
    b[2] = source;
    b
}

/// What [`CHANGED`] says: code and source, to ask with. `None`: not a code.
pub fn changed(b: &[u8]) -> Option<([u8; 2], u8)> {
    let country = code(get16(b, 0))?;
    Some((country, *b.get(2)?))
}

/// Two letters or digits out of the firmware's number (the first letter is the high byte).
fn code(number: u16) -> Option<[u8; 2]> {
    let c = number.to_be_bytes();
    c.iter().all(|x| x.is_ascii_uppercase() || x.is_ascii_digit()).then_some(c)
}

impl Rules {
    /// Reads the answer to `MCC_UPDATE` (version 8). `None`: it is another version, damaged, or
    /// allows nothing – then the driver keeps to what is allowed everywhere in the world.
    pub fn parse(b: &[u8]) -> Option<Rules> {
        let n = get32(b, 20) as usize;
        if !(ORDER.len()..=MOST).contains(&n) || b.len() != 24 + 4 * n {
            return None;
        }
        let word = |i: usize| get32(b, 24 + 4 * i);
        let all = ORDER.iter().enumerate().map(|(i, &number)| (number, word(i)));
        let channels: Vec<Channel> = all.filter(|(_, w)| w & bit::VALID != 0).map(|(number, w)| channel(number, w)).collect();
        let country = code(get16(b, 4))?;
        (!channels.is_empty()).then_some(Rules { country, source: b[16], channels })
    }

    /// What holds on a channel; `None`: it is forbidden.
    pub fn on(&self, number: u8) -> Option<&Channel> {
        self.channels.iter().find(|c| c.number == number)
    }

    /// Whether the card may send on this channel before it heard anybody: probe while it
    /// searches, start a network of its own. (Not where radar may be: this driver cannot listen
    /// for it.)
    pub fn may_start(&self, number: u8) -> bool {
        self.on(number).is_some_and(|c| c.speaks && !c.radar)
    }

    /// The channels a search goes through, and whether it may probe there.
    pub fn search(&self) -> Vec<(u8, bool)> {
        let known = SCAN_CHANNELS.iter().filter(|n| self.on(**n).is_some());
        known.map(|&n| (n, self.may_start(n))).collect()
    }

    /// Whether a link may be 40 MHz wide with its other half above (1) or below (-1) the primary
    /// channel: both must allow it, and at 5 GHz the two must belong together.
    pub fn wide(&self, primary: u8, secondary: i8) -> bool {
        let other = primary.checked_add_signed(4 * secondary);
        let allows = |n: u8| self.on(n).is_some_and(|c| c.wide);
        let pair = primary <= 14 || upper(primary) == (secondary < 0);
        secondary != 0 && pair && allows(primary) && other.is_some_and(allows)
    }

    /// Whether a link may be 80 MHz wide: all four parts around the centre must allow it.
    pub fn wider(&self, centre: u8) -> bool {
        let parts = [-6i8, -2, 2, 6].map(|d| centre.checked_add_signed(d));
        parts.iter().all(|n| n.is_some_and(|n| self.on(n).is_some_and(|c| c.wider)))
    }

    /// The widest link a channel can be part of, in MHz.
    pub fn widest(&self, number: u8) -> u16 {
        let block = CENTRES_80.iter().find(|c| matches!(number.abs_diff(**c), 2 | 6));
        match block.is_some_and(|&c| self.wider(c)) {
            true => 80,
            false if self.wide(number, 1) || self.wide(number, -1) => 40,
            false => 20,
        }
    }

    /// The rules after what the access points around say of the country: where the one most of
    /// them name does not list a channel, no network of one's own starts there. Joining a network
    /// that is there stays as it was.
    pub fn narrowed(mut self, around: &[Bss]) -> Rules {
        let Some(country) = Country::of_most(around) else { return self };
        for c in &mut self.channels {
            c.speaks &= country.lists(c.number) || !country.knows(Band::of_channel(c.number));
        }
        self
    }
}

/// Whether a 5 GHz channel is the upper one of its pair (36 and 40, 44 and 48 … 149 and 153 …).
fn upper(number: u8) -> bool {
    let first = if number < 149 { 36 } else { 149 };
    number.saturating_sub(first) / 4 % 2 == 1
}

fn channel(number: u8, word: u32) -> Channel {
    let has = |b: u32| word & b != 0;
    Channel { number, speaks: has(bit::ACTIVE), radar: has(bit::RADAR), indoor: has(bit::INDOOR), wide: has(bit::W40), wider: has(bit::W80) }
}

/// The country element of a beacon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Country {
    /// Two letters.
    pub code: [u8; 2],
    /// First channel, how many, highest power in dBm.
    pub parts: Vec<(u8, u8, i8)>,
}

impl Country {
    /// Reads the element. `None`: there is none, or it names no country.
    pub fn parse(ies: &[u8]) -> Option<Country> {
        let e = element(ies, EID_COUNTRY).filter(|e| e.len() >= 6)?;
        let code = [e[0], e[1]];
        if !code.iter().all(u8::is_ascii_uppercase) {
            return None;
        }
        // (a first number from 201 on is an operating class, not a channel)
        let parts: Vec<_> = e[3..].chunks_exact(3).filter(|t| t[0] < 201 && t[1] > 0).map(|t| (t[0], t[1], t[2] as i8)).collect();
        (!parts.is_empty()).then_some(Country { code, parts })
    }

    /// The country most of the access points name, with everything they list for it. A tie counts
    /// for none.
    fn of_most(around: &[Bss]) -> Option<Country> {
        let all: Vec<Country> = around.iter().filter_map(|b| Country::parse(&b.ies)).collect();
        let votes = |code: [u8; 2]| all.iter().filter(|c| c.code == code).count();
        let most = all.iter().map(|c| c.code).max_by_key(|&c| votes(c))?;
        if all.iter().any(|c| c.code != most && votes(c.code) == votes(most)) {
            return None;
        }
        let parts = all.iter().filter(|c| c.code == most).flat_map(|c| c.parts.clone()).collect();
        Some(Country { code: most, parts })
    }

    /// Whether the element lists a channel (above 14 the numbers go in steps of four).
    pub fn lists(&self, number: u8) -> bool {
        self.parts.iter().any(|&(first, count, _)| {
            let step = if first <= 14 { 1 } else { 4 };
            let far = u16::from(number).checked_sub(u16::from(first));
            (first <= 14) == (number <= 14) && far.is_some_and(|d| d % step == 0 && d / step < u16::from(count))
        })
    }

    /// Whether it says anything about a band.
    fn knows(&self, band: Band) -> bool {
        self.parts.iter().any(|p| Band::of_channel(p.0) == band)
    }
}

#[cfg(test)]
#[path = "tests_regulatory.rs"]
mod tests;
