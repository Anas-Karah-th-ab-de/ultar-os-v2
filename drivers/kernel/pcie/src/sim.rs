//! A simulated PCI Express tree for the tests: functions with their configuration space behind bridges that
//! route by the bus numbers written into them, as real ones do.
#![cfg(test)]

use crate::{Bdf, Cfg};
use std::collections::BTreeMap;

/// One function.
#[derive(Clone, Default, Debug)]
pub struct Fn {
    words: BTreeMap<u16, u32>,
    /// Bits a write reaches (others keep their value); registers without an entry take every bit.
    masks: BTreeMap<u16, u32>,
    /// Upper halves that are cleared by writing ones.
    clears: Vec<u16>,
    /// What hangs below a bridge: device, function.
    below: Vec<(u8, u8, Fn)>,
    /// Answers "not ready yet" (vendor 0x0001) for this many milliseconds.
    pub busy_ms: u32,
}

impl Fn {
    /// A word as the device was made.
    pub fn set(&mut self, off: u16, v: u32) {
        self.words.insert(off, v);
    }

    /// A base address register that answers with `v` when all ones are written.
    pub fn mask(&mut self, off: u16, v: u32) {
        self.masks.insert(off, v & !0xf);
        self.words.insert(off, v & 0xf);
    }

    fn pcie(mut self, kind: u32, slot: bool) -> Fn {
        self.set(0x04, 0x10 << 16);
        self.set(0x34, 0x40);
        self.set(0x40, 0x10 | (kind << 4 | 2 | (slot as u32) << 8) << 16);
        self.set(0x44, 2); // up to 512 bytes of payload
        self.clears.extend([0x04, 0x48, 0x58]);
        self.set(0x100, 0x0001 | 2 << 16);
        self
    }

    /// An endpoint without registers.
    pub fn endpoint(vendor: u16, device: u16) -> Fn {
        let mut f = Fn::default();
        f.set(0x00, vendor as u32 | (device as u32) << 16);
        f.set(0x08, 0x0200_0000);
        for i in 0..6 {
            f.masks.insert(0x10 + i * 4, 0);
        }
        f.pcie(0, false)
    }

    fn bridge(kind: u32, slot: bool, sec: u8, sub: u8) -> Fn {
        let mut f = Fn::default();
        f.set(0x00, 0x1b36 | 0x000c << 16);
        f.set(0x08, 0x0604_0000);
        f.set(0x0c, 0x0001_0000);
        f.set(0x18, (sec as u32) << 8 | (sub as u32) << 16);
        f.set(0x1c, 0x0101);
        f.set(0x24, 0x0001_0001);
        f.masks.insert(0x1c, 0xffff_f0f0);
        f.clears.push(0x1c);
        f.masks.insert(0x24, 0xfff0_fff0);
        for i in 0..2 {
            f.masks.insert(0x10 + i * 4, 0);
        }
        f.pcie(kind, slot)
    }

    /// A root port with a hot-plug slot, forwarding the buses `sec..=sub`.
    pub fn root_port(sec: u8, sub: u8) -> Fn {
        let mut f = Fn::bridge(4, true, sec, sub);
        f.set(0x54, 1 << 6 | 1 << 5);
        f
    }

    /// A switch with `n` lower ports, the last `slots` of them hot-plug slots.
    pub fn switch(n: u8, slots: u8) -> Fn {
        let mut up = Fn::bridge(5, false, 0, 0);
        for i in 0..n {
            let mut p = Fn::bridge(6, i >= n - slots, 0, 0);
            if i >= n - slots {
                p.set(0x54, 1 << 6 | 1 << 5);
            }
            up.below.push((i, 0, p));
        }
        up
    }

    /// A 32-bit memory register.
    pub fn bar32(mut self, i: u16, size: u32, pref: bool) -> Fn {
        self.mask(0x10 + i * 4, !(size - 1) | (pref as u32) << 3);
        self
    }

    /// A 64-bit memory register.
    pub fn bar64(mut self, i: u16, size: u64, pref: bool) -> Fn {
        self.mask(0x10 + i * 4, !(size - 1) as u32 | 4 | (pref as u32) << 3);
        self.masks.insert(0x14 + i * 4, (!(size - 1) >> 32) as u32);
        self
    }

    /// A port register.
    pub fn io(mut self, i: u16, size: u32) -> Fn {
        self.masks.insert(0x10 + i * 4, !(size - 1) & 0xffff_fffc);
        self.set(0x10 + i * 4, 1);
        self
    }

    /// Hangs `f` below the lower port number `port` of this switch (or below this bridge, `None`).
    pub fn with(mut self, port: Option<u8>, dev: u8, func: u8, f: Fn) -> Fn {
        match port {
            None => self.below.push((dev, func, f)),
            Some(p) => self.below[p as usize].2.below.push((dev, func, f)),
        }
        if func != 0 {
            let list = match port {
                None => &mut self.below,
                Some(p) => &mut self.below[p as usize].2.below,
            };
            if let Some(first) = list.iter_mut().find(|x| (x.0, x.1) == (dev, 0)) {
                let old = first.2.words.get(&0x0c).copied().unwrap_or(0);
                first.2.set(0x0c, old | 0x80_0000);
            }
        }
        self
    }

    fn buses(&self) -> (u8, u8) {
        let v = self.words.get(&0x18).copied().unwrap_or(0);
        ((v >> 8) as u8, (v >> 16) as u8)
    }

    fn at(&mut self, bus: u8, dev: u8, func: u8) -> Option<&mut Fn> {
        let (sec, sub) = self.buses();
        if sec == 0 || bus < sec || bus > sub {
            return None;
        }
        if bus == sec {
            return self.below.iter_mut().find(|b| (b.0, b.1) == (dev, func)).map(|b| &mut b.2);
        }
        self.below.iter_mut().find_map(|b| b.2.at(bus, dev, func))
    }
}

/// The tree.
#[derive(Default)]
pub struct Fabric {
    root: Vec<(u8, u8, Fn)>,
    /// Milliseconds waited so far.
    pub waited: u32,
}

impl Fabric {
    /// Puts `f` at `at`: on the root bus, or behind the bridge whose secondary bus it is.
    pub fn add(&mut self, at: Bdf, f: Fn) {
        if at.bus == 0 {
            self.root.push((at.dev, at.func, f));
            return;
        }
        fn find(list: &mut [(u8, u8, Fn)], bus: u8) -> Option<&mut Fn> {
            for (_, _, f) in list {
                if f.buses().0 == bus {
                    return Some(f);
                }
                if let Some(x) = find(&mut f.below, bus) {
                    return Some(x);
                }
            }
            None
        }
        find(&mut self.root, at.bus).expect("no bridge leads there").below.push((at.dev, at.func, f));
    }

    fn get(&mut self, at: Bdf) -> Option<&mut Fn> {
        if at.bus == 0 {
            return self.root.iter_mut().find(|b| (b.0, b.1) == (at.dev, at.func)).map(|b| &mut b.2);
        }
        self.root.iter_mut().find_map(|b| b.2.at(at.bus, at.dev, at.func))
    }

    /// Sets bits of the word at `off` of the function at `at`, as the hardware does.
    pub fn raise(&mut self, at: Bdf, off: u16, bits: u32) {
        let f = self.get(at).expect("no such function");
        let old = f.words.get(&off).copied().unwrap_or(0);
        f.words.insert(off, old | bits);
    }
}

impl Cfg for Fabric {
    fn read(&mut self, at: Bdf, off: u16) -> u32 {
        let Some(f) = self.get(at) else { return u32::MAX };
        if f.busy_ms > 0 {
            return if off == 0 { 0xffff_0001 } else { u32::MAX };
        }
        f.words.get(&off).copied().unwrap_or(0)
    }

    fn write(&mut self, at: Bdf, off: u16, v: u32) {
        let Some(f) = self.get(at) else { return };
        let old = f.words.get(&off).copied().unwrap_or(0);
        let new = if f.clears.contains(&off) {
            let m = f.masks.get(&off).copied().unwrap_or(0xffff);
            // like QEMU: enable bits written along with the status half count as status bits that are not set, and then
            // nothing is cleared
            let kept = if v & 0x1f & !(old >> 16) != 0 { 0 } else { v & 0xffff_0000 };
            (old & 0xffff_0000 & !kept) | (old & !m & 0xffff) | (v & m & 0xffff)
        } else {
            let m = f.masks.get(&off).copied().unwrap_or(u32::MAX);
            old & !m | v & m
        };
        f.words.insert(off, new);
    }

    fn write16(&mut self, at: Bdf, off: u16, v: u16) {
        let word = off & !3;
        let Some(f) = self.get(at) else { return };
        let old = f.words.get(&word).copied().unwrap_or(0);
        let (v, up) = (v as u32, off & 2 != 0);
        let new = if up && f.clears.contains(&word) {
            old & !(v << 16)
        } else {
            let m = f.masks.get(&word).copied().unwrap_or(if f.clears.contains(&word) { 0xffff } else { u32::MAX });
            let (m, v) = if up { (m & 0xffff_0000, v << 16) } else { (m & 0xffff, v) };
            old & !m | v & m
        };
        f.words.insert(word, new);
    }

    fn wait_ms(&mut self, ms: u32) {
        self.waited += ms;
        fn go(list: &mut [(u8, u8, Fn)], ms: u32) {
            for (_, _, f) in list {
                f.busy_ms = f.busy_ms.saturating_sub(ms);
                go(&mut f.below, ms);
            }
        }
        go(&mut self.root, ms);
    }
}
