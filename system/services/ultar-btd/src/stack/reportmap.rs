//! HID report protocol (HID 1.11 §6.2.2): the report map (report descriptor) a HOGP device
//! serves becomes a list of input fields, and its input reports become Linux input events.
//! What is understood: keyboard keys and modifiers (usage page 0x07, arrays and bitmaps), mouse
//! buttons (page 0x09, up to five), relative X, Y and wheel (page 0x01), horizontal wheel and
//! media keys (consumer page 0x0C). Absolute axes, outputs, features and everything else are
//! read past and ignored. Every count and length is bounded: a hostile map cannot make the
//! parser or the state grow.

use super::hid::{InputEvent, EV_KEY, EV_REL, EV_SYN};

/// Longest report map read (HOGP allows 512 octets).
pub const MAX_MAP: usize = 512;
/// Most input fields kept, usages per field, bits of one report.
pub const MAX_FIELDS: usize = 32;
/// Most usages one field lists.
pub const MAX_USAGES: usize = 64;
/// Most bits one input report carries.
pub const MAX_REPORT_BITS: u32 = 64 * 8;
const MAX_STACK: usize = 4;

/// One input field of the map.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Field {
    /// Report id (0: the device uses none).
    pub report: u8,
    /// Bit offset in the report (after the id octet).
    pub at: u32,
    /// Bits per value (1..=32).
    pub size: u8,
    /// Values.
    pub count: u16,
    /// Usage page.
    pub page: u16,
    /// Usages: one per value (variable), or the ones an array's values name (by index).
    pub usages: Vec<u16>,
    /// An array's usage range (Usage Minimum/Maximum): value `min + k` names usage `range.0 + k`.
    pub range: Option<(u16, u16)>,
    /// Variable (one value per usage) or array (values are usage indices).
    pub variable: bool,
    /// Relative (axes).
    pub relative: bool,
    /// Logical minimum (array index base; signed axes when below 0).
    pub min: i32,
}

/// The input fields of a report map.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReportMap {
    /// Fields in map order.
    pub fields: Vec<Field>,
}

#[derive(Clone, Copy, Default)]
struct Global {
    page: u16,
    min: i32,
    size: u32,
    count: u32,
    report: u8,
}

/// The local items and the reading position while the map is walked.
#[derive(Default)]
struct Walk {
    g: Global,
    stack: Vec<Global>,
    usages: Vec<u32>,
    range: (Option<u32>, Option<u32>),
    /// Bits used so far per report id.
    bits: Vec<(u8, u32)>,
    fields: Vec<Field>,
}

fn value(data: &[u8]) -> u32 {
    data.iter().rev().fold(0, |v, &b| v << 8 | u32::from(b))
}

fn signed(data: &[u8]) -> i32 {
    match data.len() {
        1 => i32::from(data[0] as i8),
        2 => i32::from(i16::from_le_bytes([data[0], data[1]])),
        4 => i32::from_le_bytes([data[0], data[1], data[2], data[3]]),
        _ => 0,
    }
}

impl Walk {
    fn global(&mut self, tag: u8, data: &[u8]) -> Option<()> {
        match tag {
            0x0 => self.g.page = value(data) as u16,
            0x1 => self.g.min = signed(data),
            0x7 => self.g.size = value(data),
            0x8 => self.g.report = u8::try_from(value(data)).ok().filter(|&r| r != 0)?,
            0x9 => self.g.count = value(data),
            0xA if self.stack.len() < MAX_STACK => self.stack.push(self.g),
            0xA => return None,
            0xB => self.g = self.stack.pop()?,
            _ => {}
        }
        Some(())
    }

    fn local(&mut self, tag: u8, data: &[u8]) {
        // a 4-octet usage carries its page in the upper half
        let u = if data.len() == 4 {
            value(data)
        } else {
            u32::from(self.g.page) << 16 | value(data)
        };
        match tag {
            0x0 if self.usages.len() < MAX_USAGES => self.usages.push(u),
            0x1 => self.range.0 = Some(u),
            0x2 => self.range.1 = Some(u),
            _ => {}
        }
    }

    /// The usages of the item just ended, of one page: the list (explicit usages, then the range
    /// spelled out, at most [`MAX_USAGES`]) and the range itself.
    fn usages(&mut self) -> (u16, Vec<u16>, Option<(u16, u16)>) {
        let mut all = core::mem::take(&mut self.usages);
        let range = core::mem::take(&mut self.range);
        let first = all.first().copied().or(range.0);
        let page = first.map_or(self.g.page, |u| (u >> 16) as u16);
        let range = match range {
            (Some(a), Some(b)) if a <= b && a >> 16 == b >> 16 => Some((a, b)),
            _ => None,
        };
        if let Some((a, b)) = range {
            let room = MAX_USAGES - all.len().min(MAX_USAGES);
            all.extend((a..=b).take(room));
        }
        let list = all
            .iter()
            .filter(|u| (*u >> 16) as u16 == page)
            .map(|u| *u as u16)
            .collect();
        (page, list, range.map(|(a, b)| (a as u16, b as u16)))
    }

    fn input(&mut self, flags: u32) -> Option<()> {
        let (page, usages, range) = self.usages();
        let g = self.g;
        if g.size == 0 || g.size > 32 || g.count == 0 || g.count > 256 {
            return None;
        }
        let used = match self.bits.iter_mut().find(|b| b.0 == g.report) {
            Some(b) => b,
            None => {
                self.bits.push((g.report, 0));
                self.bits.last_mut()?
            }
        };
        let at = used.1;
        used.1 = at
            .checked_add(g.size * g.count)
            .filter(|&e| e <= MAX_REPORT_BITS)?;
        // constant fields (padding) and fields without usages carry nothing
        if flags & 1 != 0 || usages.is_empty() || self.fields.len() >= MAX_FIELDS {
            return Some(());
        }
        self.fields.push(Field {
            report: g.report,
            at,
            size: g.size as u8,
            count: g.count as u16,
            page,
            usages,
            range,
            variable: flags & 2 != 0,
            relative: flags & 4 != 0,
            min: g.min,
        });
        Some(())
    }
}

impl ReportMap {
    /// Parses a report map; `None` if it is longer than [`MAX_MAP`], an input field is out of
    /// bounds, or no field this stack understands is in it.
    pub fn parse(map: &[u8]) -> Option<ReportMap> {
        if map.len() > MAX_MAP {
            return None;
        }
        let mut w = Walk::default();
        let mut i = 0usize;
        while i < map.len() {
            let prefix = map[i];
            if prefix == 0xFE {
                // long item: skipped by its length
                i += 3 + usize::from(*map.get(i + 1)?);
                continue;
            }
            let n = [0, 1, 2, 4][usize::from(prefix & 3)];
            let data = map.get(i + 1..i + 1 + n)?;
            let tag = prefix >> 4;
            match (prefix >> 2) & 3 {
                0 if tag == 0x8 => w.input(value(data))?,
                // output, feature, collections: the locals end here
                0 => {
                    w.usages();
                }
                1 => w.global(tag, data)?,
                2 => w.local(tag, data),
                _ => {}
            }
            i += 1 + n;
        }
        let known = |f: &Field| matches!(f.page, 0x01 | 0x07 | 0x09 | 0x0C);
        w.fields.retain(known);
        (!w.fields.is_empty()).then_some(ReportMap { fields: w.fields })
    }

    /// Whether the device has keys (keyboard page or media keys) / a pointer (buttons, axes).
    pub fn kinds(&self) -> (bool, bool) {
        let media_in = |f: &Field| {
            let in_range = |u: u16| f.range.is_some_and(|(a, b)| (a..=b).contains(&u));
            MEDIA
                .iter()
                .any(|&(u, _)| f.usages.contains(&u) || in_range(u))
        };
        let keys = self
            .fields
            .iter()
            .any(|f| f.page == 0x07 || (f.page == 0x0C && media_in(f)));
        let pointer = self
            .fields
            .iter()
            .any(|f| f.page == 0x09 || (f.page == 0x01 && f.relative));
        (keys, pointer)
    }

    /// The report ids that carry input.
    pub fn reports(&self) -> Vec<u8> {
        let mut r: Vec<u8> = self.fields.iter().map(|f| f.report).collect();
        r.sort_unstable();
        r.dedup();
        r
    }
}

/// Consumer usages → Linux keys (mute, volume down/up, play/pause, next, previous, stop).
const MEDIA: [(u16, u16); 7] = [
    (0xE2, 113),
    (0xEA, 114),
    (0xE9, 115),
    (0xCD, 164),
    (0xB5, 163),
    (0xB6, 165),
    (0xB7, 166),
];

fn media(usage: u16) -> Option<u16> {
    MEDIA.iter().find(|m| m.0 == usage).map(|m| m.1)
}

/// A usage → (event kind, code) for keys and buttons; axes are separate.
fn key_of(page: u16, usage: u16) -> Option<u16> {
    match page {
        0x07 if (0xE0..=0xE7).contains(&usage) => Some(super::hid::modifier(usage - 0xE0)),
        0x07 => u8::try_from(usage)
            .ok()
            .filter(|&u| u > 3)
            .and_then(super::hid::key_code),
        0x09 if (1..=5).contains(&usage) => Some(0x110 + usage - 1),
        0x0C => media(usage),
        _ => None,
    }
}

fn axis(page: u16, usage: u16) -> Option<u16> {
    match (page, usage) {
        (0x01, 0x30) => Some(0),
        (0x01, 0x31) => Some(1),
        (0x01, 0x38) => Some(8),
        (0x0C, 0x238) => Some(6),
        _ => None,
    }
}

fn bits(data: &[u8], at: u32, size: u8) -> Option<u32> {
    let end = at.checked_add(u32::from(size))?;
    if end > data.len() as u32 * 8 {
        return None;
    }
    let mut v = 0u64;
    for b in 0..u32::from(size) {
        let bit = at + b;
        v |= u64::from(data[(bit / 8) as usize] >> (bit % 8) & 1) << b;
    }
    Some(v as u32)
}

fn sign(v: u32, size: u8) -> i32 {
    if size >= 32 {
        return v as i32;
    }
    let shift = 32 - u32::from(size);
    ((v << shift) as i32) >> shift
}

/// The input state of one device in report protocol: which keys and buttons are held, by the
/// report that said so (each input report states all of its own keys).
pub struct Reports {
    map: ReportMap,
    held: Vec<(u8, u16)>,
}

fn event(kind: u16, code: u16, value: i32) -> InputEvent {
    InputEvent { kind, code, value }
}

/// The usage an array value names.
fn array_usage(f: &Field, raw: u32) -> Option<u16> {
    let index = u32::try_from(i64::from(raw) - i64::from(f.min)).ok()?;
    match f.range {
        Some((lo, hi)) => u16::try_from(u32::from(lo) + index)
            .ok()
            .filter(|u| *u <= hi),
        None => f.usages.get(index as usize).copied(),
    }
}

impl Reports {
    /// The state for `map`, nothing held.
    pub fn new(map: ReportMap) -> Self {
        Self {
            map,
            held: Vec::new(),
        }
    }

    /// What the map says the device is (keys, pointer).
    pub fn kinds(&self) -> (bool, bool) {
        self.map.kinds()
    }

    /// Keys and buttons down and relative motion in report `id`.
    fn read(&self, id: u8, data: &[u8]) -> (Vec<u16>, Vec<InputEvent>) {
        let (mut down, mut rel) = (Vec::new(), Vec::new());
        for f in self.map.fields.iter().filter(|f| f.report == id) {
            for i in 0..u32::from(f.count) {
                let Some(raw) = bits(data, f.at + i * u32::from(f.size), f.size) else {
                    break;
                };
                if !f.variable {
                    down.extend(array_usage(f, raw).and_then(|u| key_of(f.page, u)));
                    continue;
                }
                let Some(&u) = f.usages.get(i as usize).or(f.usages.last()) else {
                    continue;
                };
                match (axis(f.page, u), f.relative) {
                    (Some(code), true) => {
                        let v = if f.min < 0 {
                            sign(raw, f.size)
                        } else {
                            raw as i32
                        };
                        if v != 0 {
                            rel.push(event(EV_REL, code, v));
                        }
                    }
                    _ if raw != 0 => down.extend(key_of(f.page, u)),
                    _ => {}
                }
            }
        }
        // in map order (modifiers before the keys they modify), each once
        let mut once: Vec<u16> = Vec::new();
        for k in down {
            if !once.contains(&k) {
                once.push(k);
            }
        }
        (once, rel)
    }

    /// One input report `data` (without the id octet) of report `id` → (key events, pointer
    /// events), each ending with `SYN_REPORT` when not empty.
    pub fn report(&mut self, id: u8, data: &[u8]) -> (Vec<InputEvent>, Vec<InputEvent>) {
        if !self.map.fields.iter().any(|f| f.report == id) {
            return (Vec::new(), Vec::new());
        }
        let (down, rel) = self.read(id, data);
        let mut changes = Vec::new();
        for &(r, k) in &self.held {
            if r == id && !down.contains(&k) {
                changes.push(event(EV_KEY, k, 0));
            }
        }
        for &k in &down {
            if !self.held.contains(&(id, k)) {
                changes.push(event(EV_KEY, k, 1));
            }
        }
        self.held.retain(|h| h.0 != id);
        self.held.extend(down.iter().map(|&k| (id, k)));
        // buttons go with the pointer
        let (mut pointer, mut keys): (Vec<InputEvent>, Vec<InputEvent>) =
            changes.into_iter().partition(|e| e.code >= 0x110);
        pointer.extend(rel);
        for list in [&mut keys, &mut pointer] {
            if !list.is_empty() {
                list.push(event(EV_SYN, 0, 0));
            }
        }
        (keys, pointer)
    }

    /// Key and button up events for everything held (the device went).
    pub fn release(&mut self) -> Vec<InputEvent> {
        let mut ev: Vec<InputEvent> = self
            .held
            .drain(..)
            .map(|(_, code)| event(EV_KEY, code, 0))
            .collect();
        if !ev.is_empty() {
            ev.push(event(EV_SYN, 0, 0));
        }
        ev
    }
}

#[cfg(test)]
#[path = "reportmap_tests.rs"]
pub(crate) mod tests;
