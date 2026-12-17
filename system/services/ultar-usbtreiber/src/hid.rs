//! HID report descriptors, as far as a pointer with absolute coordinates needs them (graphics
//! tablets, touch panels that report as one, the pointer of a virtual machine or a KVM switch):
//! where in a report the buttons, X, Y and the wheel are. The descriptor and every report come
//! from the device, so the parser is bounded (items, usages, stack) and a report is only read
//! inside its length.

use crate::input::{BTN_LEFT, EV_KEY, EV_REL, EV_SYN, REL_WHEEL};

pub const EV_ABS: u16 = 3;
pub const ABS_X: u16 = 0;
pub const ABS_Y: u16 = 1;

/// Items looked at in one descriptor and usages remembered for one main item.
const ITEMS_MAX: usize = 512;
const USAGES_MAX: usize = 16;
/// Fields of one main item that get a usage of their own.
const FIELDS_MAX: u32 = 64;
/// Largest report (bits) and most report ids followed.
const BITS_MAX: u32 = 64 * 8;
const IDS_MAX: usize = 8;
/// Buttons passed on (left, right, middle).
const BUTTONS: usize = 3;

/// An input event `(type, code, value)`.
pub type InputEvent = (u16, u16, i32);

/// Bits of a report: `(first bit, bits)`.
type Bits = (u32, u32);

/// An axis with absolute values `min..=max`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    pub at: Bits,
    pub min: i32,
    pub max: i32,
}

/// Where a pointer's values are in its report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    /// Report id that starts every report; 0: the device has none.
    pub id: u8,
    pub buttons: [Option<u32>; BUTTONS],
    pub x: Axis,
    pub y: Axis,
    pub wheel: Option<Bits>,
}

impl Pointer {
    /// Width and height of the area the coordinates are scaled to (at most 65 535 steps).
    pub fn area(&self) -> (u16, u16) {
        let side = |a: &Axis| (a.max as i64 - a.min as i64 + 1).clamp(2, u16::MAX as i64) as u16;
        (side(&self.x), side(&self.y))
    }
}

/// The global items a main item is read with.
#[derive(Clone, Copy, Default)]
struct Global {
    page: u32,
    min: i32,
    max: i32,
    size: u32,
    count: u32,
    id: u8,
}

/// What the walk through a descriptor has found for one report id.
#[derive(Clone, Copy, Default)]
struct Found {
    id: u8,
    bits: u32,
    buttons: [Option<u32>; BUTTONS],
    x: Option<Axis>,
    y: Option<Axis>,
    wheel: Option<Bits>,
}

#[derive(Default)]
struct Walk {
    g: Global,
    stack: Vec<Global>,
    usages: Vec<u32>,
    range: Option<(u32, u32)>,
    found: Vec<Found>,
}

fn signed(data: &[u8]) -> i32 {
    match data.len() {
        1 => data[0] as i8 as i32,
        2 => i16::from_le_bytes([data[0], data[1]]) as i32,
        4 => i32::from_le_bytes([data[0], data[1], data[2], data[3]]),
        _ => 0,
    }
}

fn unsigned(data: &[u8]) -> u32 {
    data.iter().rev().fold(0, |v, b| v << 8 | *b as u32)
}

impl Walk {
    fn global(&mut self, tag: u8, data: &[u8]) {
        match tag {
            0 => self.g.page = unsigned(data),
            1 => self.g.min = signed(data),
            2 => self.g.max = signed(data),
            7 => self.g.size = unsigned(data),
            8 => self.g.id = unsigned(data) as u8,
            9 => self.g.count = unsigned(data),
            10 if self.stack.len() < 4 => self.stack.push(self.g),
            11 => self.g = self.stack.pop().unwrap_or(self.g),
            _ => {}
        }
    }

    fn local(&mut self, tag: u8, data: &[u8]) {
        let v = unsigned(data);
        match tag {
            0 if self.usages.len() < USAGES_MAX => self.usages.push(v),
            1 => self.range = Some((v, self.range.map_or(v, |r| r.1))),
            2 => self.range = Some((self.range.map_or(v, |r| r.0), v)),
            _ => {}
        }
    }

    /// The usage of field `i` of the main item.
    fn usage(&self, i: u32) -> Option<u32> {
        if let Some(u) = self.usages.get(i as usize).or(self.usages.last()) {
            return Some(*u);
        }
        let (lo, hi) = self.range?;
        lo.checked_add(i).filter(|u| *u <= hi)
    }

    /// An input item: notes the fields a pointer has and moves on by the bits it takes.
    fn input(&mut self, flags: u32) {
        let g = self.g;
        let known = self.found.iter().position(|f| f.id == g.id);
        let Some(at) = known.or_else(|| {
            (self.found.len() < IDS_MAX).then(|| {
                self.found.push(Found {
                    id: g.id,
                    ..Found::default()
                });
                self.found.len() - 1
            })
        }) else {
            return;
        };
        let start = self.found[at].bits;
        let Some(end) = g
            .size
            .checked_mul(g.count)
            .and_then(|b| b.checked_add(start))
        else {
            return;
        };
        if end > BITS_MAX {
            return;
        }
        let (constant, variable, relative) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
        for i in 0..g.count.min(FIELDS_MAX) {
            let (Some(usage), false, true) = (self.usage(i), constant, variable) else {
                break;
            };
            let bits = (start + i * g.size, g.size);
            let axis = Axis {
                at: bits,
                min: g.min,
                max: g.max,
            };
            let ok = (1..=32).contains(&g.size) && g.max > g.min;
            let f = &mut self.found[at];
            match (g.page, usage) {
                (9, 1..=3) if g.size == 1 => f.buttons[usage as usize - 1] = Some(bits.0),
                (1, 0x30) if !relative && ok => f.x = f.x.or(Some(axis)),
                (1, 0x31) if !relative && ok => f.y = f.y.or(Some(axis)),
                (1, 0x38) if relative && (1..=16).contains(&g.size) => f.wheel = Some(bits),
                _ => {}
            }
        }
        self.found[at].bits = end;
    }
}

/// The pointer with absolute coordinates a report descriptor describes, if it describes one.
pub fn pointer(desc: &[u8]) -> Option<Pointer> {
    let mut w = Walk::default();
    let mut o = 0;
    for _ in 0..ITEMS_MAX {
        let Some(&head) = desc.get(o) else { break };
        if head == 0xfe {
            // a long item: skipped by its length
            o += 3 + *desc.get(o + 1)? as usize;
            continue;
        }
        let len = [0, 1, 2, 4][(head & 3) as usize];
        let data = desc.get(o + 1..o + 1 + len)?;
        match ((head >> 2) & 3, head >> 4) {
            (0, 8) => w.input(unsigned(data)),
            (1, tag) => w.global(tag, data),
            (2, tag) => w.local(tag, data),
            _ => {}
        }
        if (head >> 2) & 3 == 0 {
            // a main item ends what the local items before it said
            w.usages.clear();
            w.range = None;
        }
        o += 1 + len;
    }
    let f = w.found.iter().find(|f| f.x.is_some() && f.y.is_some())?;
    Some(Pointer {
        id: f.id,
        buttons: f.buttons,
        x: f.x?,
        y: f.y?,
        wheel: f.wheel,
    })
}

/// The bits `at` of `data`, lowest first; `None` if the report is too short.
fn field(data: &[u8], (first, bits): Bits) -> Option<u32> {
    let mut v = 0u64;
    for i in 0..bits.min(32) {
        let bit = first + i;
        let byte = *data.get((bit / 8) as usize)?;
        v |= (((byte >> (bit % 8)) & 1) as u64) << i;
    }
    Some(v as u32)
}

/// A value of `bits` bits with its sign.
fn extend(v: u32, bits: u32) -> i32 {
    let shift = 32 - bits.clamp(1, 32);
    ((v << shift) as i32) >> shift
}

/// The position on an axis, scaled to `0..side`.
fn place(data: &[u8], a: &Axis, side: u16) -> Option<i32> {
    let raw = field(data, a.at)?;
    let v = if a.min < 0 {
        extend(raw, a.at.1) as i64
    } else {
        raw as i64
    };
    let span = a.max as i64 - a.min as i64;
    let v = v.clamp(a.min as i64, a.max as i64) - a.min as i64;
    Some((v * (side as i64 - 1) / span.max(1)) as i32)
}

/// The input events of one report and the buttons held after it (bit 0: left); `None` for a
/// report of another id or one that is too short.
pub fn events(p: &Pointer, held: u8, report: &[u8]) -> Option<(Vec<InputEvent>, u8)> {
    let data = match p.id {
        0 => report,
        id => report.split_first().filter(|(first, _)| **first == id)?.1,
    };
    let (width, height) = p.area();
    let mut out = vec![
        (EV_ABS, ABS_X, place(data, &p.x, width)?),
        (EV_ABS, ABS_Y, place(data, &p.y, height)?),
    ];
    let mut now = 0u8;
    for (i, b) in p.buttons.iter().enumerate() {
        let down = b.and_then(|at| field(data, (at, 1))) == Some(1);
        now |= (down as u8) << i;
        if down != (held >> i & 1 != 0) {
            out.push((EV_KEY, BTN_LEFT + i as u16, down as i32));
        }
    }
    if let Some(w) = p.wheel.and_then(|at| Some(extend(field(data, at)?, at.1))) {
        if w != 0 {
            out.push((EV_REL, REL_WHEEL, w));
        }
    }
    out.push((EV_SYN, 0, 0));
    Some((out, now))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The report descriptor of QEMU's `usb-tablet`.
    const QEMU: [u8; 74] = [
        0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, 0x09, 0x01, 0xa1, 0x00, 0x05, 0x09, 0x19, 0x01, 0x29,
        0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x05,
        0x81, 0x01, 0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x15, 0x00, 0x26, 0xff, 0x7f, 0x35, 0x00,
        0x46, 0xff, 0x7f, 0x75, 0x10, 0x95, 0x02, 0x81, 0x02, 0x05, 0x01, 0x09, 0x38, 0x15, 0x81,
        0x25, 0x7f, 0x35, 0x00, 0x45, 0x00, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06, 0xc0, 0xc0,
    ];

    #[test]
    fn tablet_of_a_virtual_machine_is_understood() {
        let p = pointer(&QEMU).expect("pointer");
        assert_eq!((p.id, p.buttons), (0, [Some(0), Some(1), Some(2)]));
        assert_eq!(
            (p.x.at, p.y.at, p.wheel),
            ((8, 16), (24, 16), Some((40, 8)))
        );
        assert_eq!((p.x.min, p.x.max, p.area()), (0, 0x7fff, (32768, 32768)));
        // left button, x = 0x1234, y = 0x7fff, wheel -1
        let r = [1, 0x34, 0x12, 0xff, 0x7f, 0xff];
        let (ev, held) = events(&p, 0, &r).expect("events");
        assert_eq!(held, 1);
        assert_eq!(
            ev,
            vec![
                (EV_ABS, ABS_X, 0x1234),
                (EV_ABS, ABS_Y, 0x7fff),
                (EV_KEY, BTN_LEFT, 1),
                (EV_REL, REL_WHEEL, -1),
                (EV_SYN, 0, 0)
            ]
        );
        // held on: no key event; released: one
        assert_eq!(events(&p, 1, &r).map(|e| e.0.len()), Some(4));
        let up = events(&p, 1, &[0, 0, 0, 0, 0, 0]).expect("events");
        assert_eq!((up.0[2], up.1), ((EV_KEY, BTN_LEFT, 0), 0));
        assert_eq!(events(&p, 0, &r[..4]), None);
    }

    #[test]
    fn report_ids_and_wide_ranges() {
        // report 1: a keyboard-like byte; report 2: x and y of 12 bits in 0..=4095, then one button
        let d = [
            0x85, 1, 0x05, 7, 0x09, 4, 0x15, 0, 0x25, 1, 0x75, 8, 0x95, 1, 0x81,
            2, // report 1
            0x85, 2, 0x05, 1, 0x09, 0x30, 0x09, 0x31, 0x15, 0, 0x26, 0xff, 0x0f, 0x75, 12, 0x95, 2,
            0x81, 2, 0x05, 9, 0x09, 1, 0x25, 1, 0x75, 1, 0x95, 1, 0x81, 2,
        ];
        let p = pointer(&d).expect("pointer");
        assert_eq!(
            (p.id, p.x.at, p.y.at, p.buttons[0]),
            (2, (0, 12), (12, 12), Some(24))
        );
        assert_eq!(p.area(), (4096, 4096));
        let (ev, held) = events(&p, 0, &[2, 0xff, 0x0f, 0x00, 1]).expect("events");
        assert_eq!(
            (ev[0], ev[1], held),
            ((EV_ABS, ABS_X, 4095), (EV_ABS, ABS_Y, 0), 1)
        );
        assert_eq!(events(&p, 0, &[1, 0xff, 0x0f, 0x00, 1]), None);
    }

    #[test]
    fn descriptors_without_a_pointer_or_out_of_bounds_give_nothing() {
        // a mouse: relative x and y
        let mut mouse = QEMU;
        mouse[53] = 0x06;
        assert_eq!(pointer(&mouse), None);
        for cut in 0..54 {
            assert_eq!(pointer(&QEMU[..cut]), None, "cut at {cut}");
        }
        // a report of 255 × 255 bits and a count that overflows: no field is taken from it
        let huge = [
            0x05, 1, 0x09, 0x30, 0x09, 0x31, 0x25, 1, 0x75, 0xff, 0x95, 0xff, 0x81, 2,
        ];
        assert_eq!(pointer(&huge), None);
        let wrap = [
            0x05, 1, 0x09, 0x30, 0x25, 1, 0x77, 0xff, 0xff, 0xff, 0xff, 0x97, 2, 0, 0, 0, 0x81, 2,
        ];
        assert_eq!(pointer(&wrap), None);
        // a long item whose length points behind the end
        assert_eq!(pointer(&[0xfe, 0xff, 0]), None);
        assert_eq!(pointer(&[]), None);
    }
}
