//! The address windows of a bridge, the size of the registers behind it and where they go.

use crate::{Bdf, Cfg};
use alloc::vec::Vec;

/// Addresses from `first` up to, not including, `end`; empty when `end <= first`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Range {
    /// First address.
    pub first: u64,
    /// The address after the last one.
    pub end: u64,
}

impl Range {
    /// `len` bytes from `first`.
    pub fn new(first: u64, len: u64) -> Range {
        Range { first, end: first.saturating_add(len) }
    }

    /// Bytes in it.
    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.first)
    }

    /// Whether nothing is in it.
    pub fn is_empty(&self) -> bool {
        self.end <= self.first
    }

    /// Whether `other` lies wholly inside.
    pub fn holds(&self, other: Range) -> bool {
        other.is_empty() || (self.first <= other.first && other.end <= self.end)
    }
}

/// The three kinds of addresses a bridge forwards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Space {
    /// I/O ports.
    Io,
    /// Memory below 4 GiB.
    Mem,
    /// Prefetchable memory, 64 bits wide.
    Pref,
}

impl Space {
    /// The smallest step a window of a bridge can be set in.
    pub fn step(self) -> u64 {
        match self {
            Space::Io => 0x1000,
            Space::Mem | Space::Pref => 0x10_0000,
        }
    }
}

/// What a bridge forwards downwards.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Windows {
    /// I/O ports.
    pub io: Range,
    /// Memory below 4 GiB.
    pub mem: Range,
    /// Prefetchable memory.
    pub pref: Range,
}

fn closed(first: u64, last: u64) -> Range {
    if last < first { Range::default() } else { Range { first, end: last + 1 } }
}

impl Windows {
    /// The window of `s`.
    pub fn of(&self, s: Space) -> Range {
        match s {
            Space::Io => self.io,
            Space::Mem => self.mem,
            Space::Pref => self.pref,
        }
    }

    /// Changes the window of `s`.
    pub fn set(&mut self, s: Space, r: Range) {
        match s {
            Space::Io => self.io = r,
            Space::Mem => self.mem = r,
            Space::Pref => self.pref = r,
        }
    }

    /// The windows of the bridge `at` (header type 1).
    pub fn read(c: &mut impl Cfg, at: Bdf) -> Windows {
        let (io, up) = (c.read(at, 0x1c) as u64, c.read(at, 0x30) as u64);
        let (mem, pref) = (c.read(at, 0x20) as u64, c.read(at, 0x24) as u64);
        let (lo, hi) = if pref & 0xf == 1 { (c.read(at, 0x28) as u64, c.read(at, 0x2c) as u64) } else { (0, 0) };
        let io_wide = io & 0xf == 1;
        let port = |v: u64, up: u64| (v & 0xf0) << 8 | if io_wide { (up & 0xffff) << 16 } else { 0 };
        // (a window that starts at 0 and was never set forwards nothing: the ports and the memory there belong to the machine)
        let real = |r: Range| if r.first == 0 { Range::default() } else { r };
        Windows {
            io: real(closed(port(io, up), port(io >> 8, up >> 16) | 0xfff)),
            mem: real(closed((mem & 0xfff0) << 16, (mem >> 16 & 0xfff0) << 16 | 0xf_ffff)),
            pref: real(closed(lo << 32 | (pref & 0xfff0) << 16, hi << 32 | (pref >> 16 & 0xfff0) << 16 | 0xf_ffff)),
        }
    }

    /// Writes the windows into the bridge `at`; an empty one is closed (base above limit).
    pub fn write(&self, c: &mut impl Cfg, at: Bdf) {
        let field = |r: Range, down: u32| if r.is_empty() { (0xfff0u64, 0u64) } else { (r.first >> down & 0xfff0, (r.end - 1) >> down & 0xfff0) };
        let (b, l) = field(self.mem, 16);
        c.write(at, 0x20, (b | l << 16) as u32);
        // the upper halves first closed, so that no moment opens a window nobody asked for
        c.write(at, 0x24, 0x0000_fff0);
        let (hb, hl) = if self.pref.is_empty() { (0, 0) } else { (self.pref.first >> 32, (self.pref.end - 1) >> 32) };
        c.write(at, 0x28, hb as u32);
        c.write(at, 0x2c, hl as u32);
        let (b, l) = field(self.pref, 16);
        c.write(at, 0x24, (b | l << 16) as u32);
        let io = self.io;
        let (b, l) = if io.is_empty() { (0xf0, 0) } else { (io.first >> 8 & 0xf0, (io.end - 1) >> 8 & 0xf0) };
        c.write(at, 0x30, if io.is_empty() { 0 } else { ((io.first >> 16 & 0xffff) | (io.end - 1) >> 16 << 16) as u32 });
        // (the upper half of 0x1c is the secondary status, cleared by writing ones)
        c.write(at, 0x1c, (b | l << 8) as u32);
    }
}

/// A register block of a device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bar {
    /// Number of the base address register (the lower one of a 64-bit pair).
    pub index: u8,
    /// Where it may go.
    pub space: Space,
    /// 64 bits: takes two registers.
    pub wide: bool,
    /// Bytes, a power of two.
    pub size: u64,
}

/// Largest register block taken from a device in a slot (a graphics card asks for 32 GiB).
pub const BAR_MOST: u64 = 1 << 38;

/// Asks the function `at` for the size of its `n` base address registers. Its decoding is off meanwhile and
/// stays off; what the registers held is written back.
pub fn bars(c: &mut impl Cfg, at: Bdf, n: u8) -> Vec<Bar> {
    c.change(at, 0x04, 0xffff_0003, 0);
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let off = 0x10 + i as u16 * 4;
        let old = c.read(at, off);
        c.write(at, off, u32::MAX);
        let lo = c.read(at, off);
        c.write(at, off, old);
        if lo == 0 || lo == u32::MAX {
            i += 1;
            continue;
        }
        if lo & 1 != 0 {
            let size = (!(lo & !3)).wrapping_add(1) as u64 & 0xffff;
            if size.is_power_of_two() {
                out.push(Bar { index: i, space: Space::Io, wide: false, size });
            }
            i += 1;
            continue;
        }
        let wide = lo >> 1 & 3 == 2 && i + 1 < n;
        let mut mask = lo as u64 & !0xf | 0xffff_ffff_0000_0000;
        if wide {
            let old = c.read(at, off + 4);
            c.write(at, off + 4, u32::MAX);
            mask = lo as u64 & !0xf | (c.read(at, off + 4) as u64) << 32;
            c.write(at, off + 4, old);
        }
        let size = (!mask).wrapping_add(1);
        if size.is_power_of_two() && size <= BAR_MOST {
            // prefetchable but 32 bits wide: the prefetchable window may lie above 4 GiB
            let space = if lo & 8 != 0 && wide { Space::Pref } else { Space::Mem };
            out.push(Bar { index: i, space, wide, size });
        }
        i += 1 + wide as u8;
    }
    out
}

/// Writes the address `addr` into the register `b` of the function `at`.
pub fn set_bar(c: &mut impl Cfg, at: Bdf, b: &Bar, addr: u64) {
    c.write(at, 0x10 + b.index as u16 * 4, addr as u32);
    if b.wide {
        c.write(at, 0x14 + b.index as u16 * 4, (addr >> 32) as u32);
    }
}

/// Something that needs room: `size` bytes at a multiple of `align` (a power of two).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Need {
    /// Bytes.
    pub size: u64,
    /// Alignment.
    pub align: u64,
}

/// The needs in the order they are placed: the largest alignment first (then blocks that are as large as
/// their alignment leave no holes).
fn order(needs: &[Need]) -> Vec<usize> {
    let mut o: Vec<usize> = (0..needs.len()).collect();
    o.sort_by(|&a, &b| (needs[b].align, needs[b].size).cmp(&(needs[a].align, needs[a].size)));
    o
}

/// Places `needs` one after the other in `window`; their addresses in the order given. `None`: no room.
pub fn place(needs: &[Need], window: Range) -> Option<Vec<u64>> {
    let mut out = alloc::vec![0; needs.len()];
    let mut next = window.first;
    for i in order(needs) {
        let n = needs[i];
        if n.size == 0 {
            continue;
        }
        let at = next.checked_next_multiple_of(n.align.max(1))?;
        let end = at.checked_add(n.size)?;
        if window.is_empty() || end > window.end {
            return None;
        }
        out[i] = at;
        next = end;
    }
    Some(out)
}

/// The room a window of kind `s` needs for `needs`: whole steps, aligned for the largest of them.
pub fn room(needs: &[Need], s: Space) -> Need {
    let align = needs.iter().filter(|n| n.size != 0).map(|n| n.align).max().unwrap_or(0);
    let mut next = 0u64;
    for i in order(needs) {
        if needs[i].size != 0 {
            next = next.next_multiple_of(needs[i].align.max(1)).saturating_add(needs[i].size);
        }
    }
    if next == 0 {
        return Need::default();
    }
    Need { size: next.checked_next_multiple_of(s.step()).unwrap_or(u64::MAX), align: align.max(s.step()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Fabric, Fn};

    const K: u64 = 1024;
    const M: u64 = 1024 * K;

    fn need(size: u64) -> Need {
        Need { size, align: size }
    }

    #[test]
    fn a_window_is_read_as_it_was_written() {
        let mut f = Fabric::default();
        let at = Bdf::new(0, 2, 0);
        f.add(at, Fn::root_port(1, 1));
        let w = Windows {
            io: Range { first: 0x2000, end: 0x3000 },
            mem: Range::new(0xc010_0000, 3 * M),
            pref: Range::new(0x38_0000_0000, 64 * M),
        };
        w.write(&mut f, at);
        assert_eq!(Windows::read(&mut f, at), w);
        let empty = Windows::default();
        empty.write(&mut f, at);
        assert_eq!(Windows::read(&mut f, at), empty);
        // ports above 64 KiB
        let w = Windows { io: Range { first: 0x1_2000, end: 0x1_4000 }, ..empty };
        w.write(&mut f, at);
        assert_eq!(Windows::read(&mut f, at), w);
    }

    #[test]
    fn sizes_come_from_the_device_and_its_registers_stay() {
        let mut f = Fabric::default();
        let at = Bdf::new(0, 3, 0);
        let d = Fn::endpoint(0x8086, 0x10d3).bar32(0, 128 * K as u32, false).io(2, 32).bar64(4, 1 << 34, true);
        f.add(at, d);
        f.write(at, 0x10, 0xfebc_0000);
        let b = bars(&mut f, at, 6);
        assert_eq!(b, [
            Bar { index: 0, space: Space::Mem, wide: false, size: 128 * K },
            Bar { index: 2, space: Space::Io, wide: false, size: 32 },
            Bar { index: 4, space: Space::Pref, wide: true, size: 1 << 34 },
        ]);
        assert_eq!(f.read(at, 0x10), 0xfebc_0000);
        assert_eq!(f.read(at, 0x04) & 3, 0, "decoding off");
        set_bar(&mut f, at, &b[2], 0x38_0000_0000);
        assert_eq!((f.read(at, 0x20) & !0xf, f.read(at, 0x24)), (0, 0x38));
    }

    #[test]
    fn a_device_that_lies_about_its_registers_gets_none() {
        let mut f = Fabric::default();
        let at = Bdf::new(0, 3, 0);
        // a size that is no power of two, one far too large, and a 64-bit register without its second half
        let mut d = Fn::endpoint(1, 2);
        d.mask(0x10, 0xffff_5000);
        d.mask(0x14, 0x0000_0004);
        d.mask(0x18, 0x8000_0000);
        d.mask(0x24, 0xffff_0004);
        f.add(at, d);
        assert_eq!(bars(&mut f, at, 6), [Bar { index: 5, space: Space::Mem, wide: false, size: 64 * K }]);
    }

    #[test]
    fn everything_is_placed_aligned_inside_and_apart() {
        let needs = [need(16 * K), need(4 * K), need(M), Need { size: 3 * M, align: M }, need(128 * K), need(0)];
        let w = Range::new(0xc000_0000, 5 * M);
        let at = place(&needs, w).unwrap();
        for (i, n) in needs.iter().enumerate().filter(|(_, n)| n.size != 0) {
            assert_eq!(at[i] % n.align, 0);
            assert!(w.holds(Range::new(at[i], n.size)));
            for (j, m) in needs.iter().enumerate().filter(|(j, m)| *j != i && m.size != 0) {
                assert!(at[i] + n.size <= at[j] || at[j] + m.size <= at[i], "{i} and {j} overlap");
            }
        }
        assert!(place(&needs, Range::new(0xc000_0000, 4 * M)).is_none());
        assert!(place(&[need(4 * K)], Range::default()).is_none(), "nothing goes into a closed window");
        assert_eq!(place(&[], Range::default()), Some(Vec::new()));
    }

    #[test]
    fn the_room_asked_for_is_enough() {
        // xorshift: any mix of register sizes fits into the window `room` asks for
        let mut x = 0x5eed_u64;
        for _ in 0..2000 {
            let mut needs = Vec::new();
            for _ in 0..1 + x % 9 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                needs.push(need(1 << (12 + x % 14)));
            }
            let r = room(&needs, Space::Mem);
            assert_eq!(r.size % M, 0);
            let base = 0xc000_0000u64.next_multiple_of(r.align);
            assert!(place(&needs, Range::new(base, r.size)).is_some(), "{needs:?}");
        }
        assert_eq!(room(&[], Space::Mem), Need::default());
        assert_eq!(room(&[need(32)], Space::Io), Need { size: 0x1000, align: 0x1000 });
    }
}
