//! What a disk says about itself, read from the bytes of the standards: NVMe Identify and the
//! health log (NVM Express Base 2.0, 5.16 and 5.17), ATA IDENTIFY and SMART (ACS-4). From it: the
//! maker's name, the judgement of its state, and how it can erase itself (OFFEN-PLAN 9.9a, 9.9c).
//! Nothing here talks to a disk.

use ultar_bus::messages::volumes_disks::{Condition, EraseWay, Health, Reason};
use ultar_hal_linux::care::SelfErase;

/// Degrees Celsius from which a disk is called hot when it names no limit of its own.
const HOT: i16 = 70;

/// Who a disk is and what it can do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    /// The maker's name of it.
    pub model: String,
    /// The ways it can erase itself, the most thorough first, with the command for each.
    pub erase: Vec<(EraseWay, SelfErase)>,
    /// It is an NVMe disk (else ATA).
    pub nvme: bool,
    /// Degrees Celsius from which it calls itself hot.
    pub hot: Option<i16>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    match b.get(at..at + 2) {
        Some(p) => u16::from_le_bytes([p[0], p[1]]),
        None => 0,
    }
}

/// The low 8 bytes of a 16-byte counter; one that does not fit is the most there is.
fn counter(b: &[u8], at: usize) -> u64 {
    let part = |from: usize| {
        let bytes = b.get(from..from + 8).and_then(|p| p.try_into().ok());
        bytes.map_or(0, u64::from_le_bytes)
    };
    match part(at + 8) {
        0 => part(at),
        _ => u64::MAX,
    }
}

/// Text of a disk: printable ASCII only, single spaces.
fn text(bytes: impl Iterator<Item = u8>) -> String {
    let all: String = bytes
        .map(|b| match b {
            0x21..=0x7E => char::from(b),
            _ => ' ',
        })
        .collect();
    all.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn kelvin(k: u16) -> Option<i16> {
    (k > 0).then(|| (i32::from(k) - 273).clamp(-273, 1000) as i16)
}

/// Reads the answer to "who are you": 4096 bytes of an NVMe disk, 512 of an ATA one.
pub fn identity(raw: &[u8]) -> Identity {
    match raw.len() {
        4096 => nvme_identity(raw),
        512 => ata_identity(raw),
        _ => Identity::default(),
    }
}

fn nvme_identity(b: &[u8]) -> Identity {
    let (oacs, fna) = (u16_at(b, 256), b[524]);
    let sanitize = u16_at(b, 328);
    let (format, format_key) = (oacs & 2 != 0, fna & 4 != 0);
    let blocks = match (sanitize & 2 != 0, format) {
        (true, _) => Some(SelfErase::SanitizeBlocks),
        (_, true) => Some(SelfErase::FormatData),
        _ => None,
    };
    let key = match (sanitize & 1 != 0, format && format_key) {
        (true, _) => Some(SelfErase::SanitizeKey),
        (_, true) => Some(SelfErase::FormatKey),
        _ => None,
    };
    let blocks = blocks.map(|how| (EraseWay::Blocks, how));
    let key = key.map(|how| (EraseWay::Key, how));
    Identity {
        model: text(b[24..64].iter().copied()),
        erase: blocks.into_iter().chain(key).collect(),
        nvme: true,
        hot: kelvin(u16_at(b, 266)),
    }
}

fn ata_identity(b: &[u8]) -> Identity {
    let word = |n: usize| u16_at(b, n * 2);
    // supported, and neither in use (a password), locked nor frozen by the firmware
    let (features, security) = (word(82), word(128));
    let can = features & 2 != 0 && security & 1 != 0 && security & 0b1_1110 == 0;
    let how = match security & 0x20 != 0 {
        true => SelfErase::AtaEnhanced,
        false => SelfErase::AtaErase,
    };
    let model = b[54..94].chunks_exact(2).flat_map(|w| [w[1], w[0]]);
    Identity {
        model: text(model),
        erase: can.then_some((EraseWay::Blocks, how)).into_iter().collect(),
        nvme: false,
        hot: None,
    }
}

/// Reads what the disk says about its state.
pub fn health(who: &Identity, raw: &[u8]) -> Health {
    match (who.nvme, raw.len()) {
        (true, 512) => nvme_health(who, raw),
        (false, 514) => ata_health(raw),
        _ => Health::default(),
    }
}

/// The judgement: `bad` reasons mean failure, `watch` that something should be watched.
fn judged(bad: Vec<Reason>, watch: Vec<Reason>, facts: Health) -> Health {
    let condition = match (bad.is_empty(), watch.is_empty()) {
        (false, _) => Condition::Failing,
        (true, false) => Condition::Watch,
        (true, true) => Condition::Good,
    };
    Health {
        condition,
        reasons: bad.into_iter().chain(watch).collect(),
        ..facts
    }
}

/// The reasons of `all` that hold.
fn those(all: &[(bool, Reason)]) -> Vec<Reason> {
    let holds = all.iter().filter(|(holds, _)| *holds);
    holds.map(|(_, reason)| *reason).collect()
}

fn nvme_health(who: &Identity, b: &[u8]) -> Health {
    let warned = |bit: u8| b[0] >> bit & 1 != 0;
    let celsius = kelvin(u16_at(b, 1));
    let hot = celsius.is_some_and(|c| c >= who.hot.unwrap_or(HOT));
    let (worn, errors) = (b[5], counter(b, 160));
    let bad = those(&[
        (warned(3), Reason::ReadOnly),
        (warned(2), Reason::OwnVerdict),
        (warned(0), Reason::Spare),
    ]);
    let watch = those(&[
        (worn >= 100, Reason::Worn),
        (errors > 0, Reason::BadSectors),
        (warned(1) || hot, Reason::Hot),
    ]);
    let facts = Health {
        celsius,
        worn_percent: Some(worn),
        hours: Some(counter(b, 128)),
        // units of 1000 sectors of 512 bytes
        written_bytes: Some(counter(b, 48).saturating_mul(512_000)),
        bad_sectors: Some(errors),
        ..Health::default()
    };
    judged(bad, watch, facts)
}

/// One of the 30 attributes: its value (100 is new, falling) and its raw number.
fn attribute(b: &[u8], id: u8) -> Option<(u8, u64)> {
    let all = b[2..362].chunks_exact(12);
    let found = all.into_iter().find(|a| a[0] == id)?;
    let raw = found[5..11].iter().rev();
    Some((found[3], raw.fold(0, |n, byte| n << 8 | u64::from(*byte))))
}

fn ata_health(b: &[u8]) -> Health {
    let raw = |id| attribute(b, id).map(|(_, raw)| raw & 0xFFFF_FFFF);
    // replaced, waiting to be replaced, not readable
    let bad_sectors: Vec<u64> = [5, 197, 198].into_iter().filter_map(raw).collect();
    let known = !bad_sectors.is_empty();
    let bad_sectors: u64 = bad_sectors.into_iter().sum();
    // the makers count the life of an SSD in one of these: its value falls from 100
    let life = [231, 233, 202, 177].into_iter();
    let left = life.filter_map(|id| attribute(b, id)).map(|(v, _)| v);
    let left = left.into_iter().find(|v| (1..=100).contains(v));
    let worn_percent = left.map(|v| 100 - v);
    let degrees = [194, 190].into_iter().filter_map(raw).next();
    let celsius = degrees.map(|raw| i16::from(raw as u8 as i8));
    let verdict = (b[512], b[513]) == (0xF4, 0x2C);
    let bad = those(&[(verdict, Reason::OwnVerdict)]);
    let watch = those(&[
        (worn_percent.is_some_and(|w| w >= 95), Reason::Worn),
        (bad_sectors > 0, Reason::BadSectors),
        (celsius.is_some_and(|c| c >= HOT), Reason::Hot),
    ]);
    let facts = Health {
        celsius,
        worn_percent,
        hours: raw(9),
        bad_sectors: known.then_some(bad_sectors),
        ..Health::default()
    };
    judged(bad, watch, facts)
}

/// How far a Sanitize is, by the status log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sanitizing {
    /// It goes on, with the per cent done.
    Running(u8),
    /// It ended well.
    Done,
    /// It failed, or the disk knows of none.
    Failed,
}

/// Reads the Sanitize status log.
pub fn sanitizing(raw: &[u8]) -> Sanitizing {
    if raw.len() < 4 {
        return Sanitizing::Failed;
    }
    match u16_at(raw, 2) & 7 {
        1 | 4 => Sanitizing::Done,
        2 => Sanitizing::Running((u32::from(u16_at(raw, 0)) * 100 / 65_536) as u8),
        _ => Sanitizing::Failed,
    }
}

#[cfg(test)]
#[path = "health_tests.rs"]
mod tests;
