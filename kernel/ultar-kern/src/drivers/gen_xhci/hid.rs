//! HID report descriptors of pointing devices (HID 1.11 §6.2.2): where buttons, X, Y and the wheel
//! sit in an input report. Enough for mice (boot or report protocol) and absolute tablets such as
//! QEMU's `usb-tablet`; anything without X and Y is not a pointer.

use alloc::vec::Vec;

/// One field of an input report.
#[derive(Clone, Copy, Debug, Default)]
pub struct Field {
    /// First bit after the report id byte.
    pub bit: u32,
    /// Size in bits (1..=32).
    pub size: u32,
    /// Logical minimum (negative: the field is signed).
    pub min: i32,
    /// Logical maximum.
    pub max: i32,
    /// Absolute (else relative).
    pub abs: bool,
}

impl Field {
    /// Its value in `data` (the report without the id byte); 0 when the report is too short.
    pub fn read(&self, data: &[u8]) -> i32 {
        let mut v: u64 = 0;
        for i in 0..self.size {
            let b = self.bit + i;
            let byte = data.get((b / 8) as usize).copied().unwrap_or(0);
            v |= u64::from(byte >> (b % 8) & 1) << i;
        }
        if self.min < 0 && self.size < 64 && v >> (self.size - 1) & 1 == 1 {
            v |= !0u64 << self.size;
        }
        v as i64 as i32
    }
}

/// The pointer fields of one report.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// Report id (0: the device uses none).
    pub id: u8,
    pub x: Field,
    pub y: Field,
    pub wheel: Option<Field>,
    /// Button 1, 2, 3 (left, right, middle).
    pub buttons: Vec<Field>,
}

/// Parser state: globals, locals, the bit position per report.
#[derive(Default)]
struct State {
    page: u32,
    min: i32,
    max: i32,
    size: u32,
    count: u32,
    id: u8,
    bits: u32,
    usages: Vec<u32>,
    range: Option<(u32, u32)>,
}

fn value(d: &[u8], signed: bool) -> i32 {
    match (d.len(), signed) {
        (1, true) => d[0] as i8 as i32,
        (2, true) => i16::from_le_bytes([d[0], d[1]]) as i32,
        (1, false) => d[0] as i32,
        (2, false) => u16::from_le_bytes([d[0], d[1]]) as i32,
        (4, _) => i32::from_le_bytes([d[0], d[1], d[2], d[3]]),
        _ => 0,
    }
}

/// Most fields one `Input` item is read for, and most bits of one report – the limits of the driver
/// process (`ultar-usbtreiber` `hid.rs`). The counts come from the device: without them a Report
/// Count of 2^32-1 kept the kernel in this loop, and the bit position wrapped (fuzz target `usb`,
/// OFFEN-PLAN 7.30).
const FIELDS_MAX: u32 = 64;
const BITS_MAX: u32 = 64 * 8;

/// Record the fields of one `Input` main item.
fn input(st: &mut State, flags: u32, found: &mut Layout, have: &mut bool) {
    // only fields of 1 to 32 bits are read (`Field::read` takes `size - 1`)
    let variable = flags & 2 != 0 && flags & 1 == 0 && (1..=32).contains(&st.size);
    let Some(end) = st.size.checked_mul(st.count).and_then(|b| b.checked_add(st.bits)).filter(|e| *e <= BITS_MAX) else {
        // larger than a report: this item and every later one of the report are not read
        st.bits = BITS_MAX + 1;
        return;
    };
    for i in 0..st.count.min(FIELDS_MAX) {
        let usage = match st.range {
            Some((lo, hi)) => lo.saturating_add(i).min(hi),
            None => st.usages.get(i as usize).or(st.usages.last()).copied().unwrap_or(0),
        };
        let usage = if usage > 0xffff { usage } else { st.page << 16 | usage };
        let f = Field { bit: st.bits + i * st.size, size: st.size, min: st.min, max: st.max, abs: flags & 4 == 0 };
        if !variable || (*have && found.id != st.id) {
            continue;
        }
        match usage {
            0x1_0030 => (found.x, *have, found.id) = (f, true, st.id),
            0x1_0031 => found.y = f,
            0x1_0038 => found.wheel = Some(f),
            0x9_0001..=0x9_0003 if found.buttons.len() < 3 => found.buttons.push(f),
            _ => {}
        }
    }
    st.bits = end;
}

/// The pointer layout described by `desc`; `None` without X and Y.
pub fn parse(desc: &[u8]) -> Option<Layout> {
    let (mut found, mut have) = (Layout::default(), false);
    walk(desc, &mut |st, flags| input(st, flags, &mut found, &mut have))?;
    (have && found.y.size > 0).then_some(found)
}

/// Report id of a keyboard whose report behind the id byte is laid out as the boot report (HID 1.11
/// appendix B.1: eight modifier bits, one byte unused, six key codes); `None`: no such report, or it has no id.
pub fn keyboard(desc: &[u8]) -> Option<u8> {
    let (mut modifiers, mut codes) = (None, None);
    walk(desc, &mut |st, flags| {
        let start = st.bits;
        st.bits = st.size.checked_mul(st.count).and_then(|b| b.checked_add(start)).filter(|e| *e <= BITS_MAX).unwrap_or(BITS_MAX + 1);
        if st.page != 7 || st.id == 0 {
            return;
        }
        match (flags & 3, st.size, st.count, start) {
            (2, 1, 8, 0) if st.range == Some((0xe0, 0xe7)) => modifiers = Some(st.id),
            (0, 8, 6.., 16) => codes = Some(st.id),
            _ => {}
        }
    })?;
    modifiers.filter(|id| codes == Some(*id))
}

/// Goes through the items of `desc` and calls `on_input` with the state and the flags of every `Input`
/// item; `None` when the descriptor ends inside an item.
fn walk(desc: &[u8], on_input: &mut dyn FnMut(&mut State, u32)) -> Option<()> {
    let mut st = State::default();
    let mut at = 0usize;
    while at < desc.len() {
        let prefix = desc[at];
        if prefix == 0xfe {
            // long item: skipped
            at += 3 + *desc.get(at + 1)? as usize;
            continue;
        }
        let len = [0usize, 1, 2, 4][(prefix & 3) as usize];
        let data = desc.get(at + 1..at + 1 + len)?;
        at += 1 + len;
        let unsigned = value(data, false) as u32;
        match prefix & 0xfc {
            0x80 => on_input(&mut st, unsigned),
            0x90 | 0xb0 | 0xa0 | 0xc0 => {}
            0x04 => st.page = unsigned,
            0x14 => st.min = value(data, true),
            0x24 => st.max = if st.min < 0 { value(data, true) } else { unsigned as i32 },
            0x74 => st.size = unsigned,
            0x94 => st.count = unsigned,
            0x84 => (st.id, st.bits) = (unsigned as u8, 0),
            0x08 => st.usages.push(unsigned),
            0x18 => st.range = Some((unsigned, st.range.map_or(unsigned, |r| r.1))),
            0x28 => st.range = Some((st.range.map_or(0, |r| r.0), unsigned)),
            _ => {}
        }
        if prefix & 0x0c == 0 {
            // a main item ends the local items
            st.usages.clear();
            st.range = None;
        }
    }
    Some(())
}
