//! Finding what is behind a port, numbering its buses, placing its registers and writing all of it down.
//!
//! The port keeps what the firmware gave it (its range of buses and its windows); everything behind it has
//! to fit in there. What is left over is shared out among the hot-plug slots of a switch that are empty
//! now, so that something can be plugged into a dock later.

use crate::cap::{reg, Cap, Kind};
use crate::fenster::{bars, place, room, set_bar, Bar, Need, Range, Space, Windows};
use crate::{Bdf, Cfg};
use alloc::vec::Vec;

/// Most functions behind one port.
pub const MOST: usize = 128;
/// Deepest nesting of bridges behind a port.
const DEEPEST: u8 = 8;
/// How long a device may take to answer after its link came up (PCIe 6.x §6.6.1: one second).
const ANSWER_MS: u32 = 1000;

/// Why nothing behind the port was set up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fail {
    /// No device answers.
    Nothing,
    /// The firmware gave the port no bus.
    NoBuses,
    /// The windows of the port are closed or too small.
    NoRoom(Space),
    /// More than [`MOST`] functions.
    TooMany,
}

impl Fail {
    /// A short text for the kernel log.
    pub fn text(self) -> &'static str {
        match self {
            Fail::Nothing => "kein geraet antwortet",
            Fail::NoBuses => "die firmware hat dem steckplatz keinen bus gegeben",
            Fail::NoRoom(Space::Io) => "kein platz im portfenster des steckplatzes",
            Fail::NoRoom(_) => "kein platz im speicherfenster des steckplatzes",
            Fail::TooMany => "zu viele funktionen",
        }
    }
}

/// A function found behind a port.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    /// Its address.
    pub at: Bdf,
    /// It is a bridge (set up, forwarding).
    pub bridge: bool,
}

struct Node {
    at: Bdf,
    bars: Vec<Bar>,
    bridge: Option<Bridge>,
}

struct Bridge {
    /// An empty hot-plug slot: gets a share of what is left.
    spare: bool,
    below: Vec<Node>,
}

/// Whether the function `at` answers; with `expected` (something is there) it gets [`ANSWER_MS`].
fn answers(c: &mut impl Cfg, at: Bdf, expected: bool) -> bool {
    for _ in 0..ANSWER_MS / 10 {
        let vendor = c.read(at, 0) as u16;
        // 0x0001: "not ready yet" (configuration request retry status)
        if vendor != 0xffff && vendor != 0x0001 {
            return vendor != 0;
        }
        if vendor == 0xffff && !expected {
            return false;
        }
        c.wait_ms(10);
    }
    false
}

/// Whether the port sees something at the other end of its link (slot presence, link active or training).
fn occupied(c: &mut impl Cfg, port: &Cap) -> bool {
    port.slot && port.read(c, reg::SLTCTL) & 1 << 22 != 0 || port.read(c, reg::LNKCTL) & (1 << 29 | 1 << 27) != 0
}

struct Scan<'a, C: Cfg> {
    c: &'a mut C,
    /// Last bus the port forwards, the next free one, buses kept for each empty slot.
    last: u16,
    next: u16,
    keep: u16,
    count: usize,
}

impl<C: Cfg> Scan<'_, C> {
    /// Everything on `bus`; `link`: the far end of a link, where only device 0 can be.
    fn bus(&mut self, bus: u8, link: bool, expected: bool, depth: u8) -> Result<Vec<Node>, Fail> {
        let mut out = Vec::new();
        for dev in 0..if link { 1 } else { 32 } {
            if !answers(self.c, Bdf::new(bus, dev, 0), expected) {
                continue;
            }
            let many = self.c.read(Bdf::new(bus, dev, 0), 0x0c) & 0x80_0000 != 0;
            for func in 0..if many { 8 } else { 1 } {
                let at = Bdf::new(bus, dev, func);
                if !answers(self.c, at, false) {
                    continue;
                }
                self.count += 1;
                if self.count > MOST {
                    return Err(Fail::TooMany);
                }
                out.push(self.function(at, depth)?);
            }
        }
        Ok(out)
    }

    fn function(&mut self, at: Bdf, depth: u8) -> Result<Node, Fail> {
        let typ = self.c.read(at, 0x0c) >> 16 & 0x7f;
        let bars = bars(self.c, at, match typ {
            0 => 6,
            1 => 2,
            _ => 0,
        });
        let bridge = if typ == 1 { Some(self.bridge(at, depth)?) } else { None };
        Ok(Node { at, bars, bridge })
    }

    /// Gives the bridge `at` its buses and looks behind it. Without a bus left it stays closed.
    fn bridge(&mut self, at: Bdf, depth: u8) -> Result<Bridge, Fail> {
        self.c.change(at, 0x04, 0xffff_0007, 0);
        Windows::default().write(self.c, at);
        if depth == 0 || self.next > self.last {
            self.c.write(at, 0x18, at.bus as u32);
            return Ok(Bridge { spare: false, below: Vec::new() });
        }
        let sec = self.next;
        self.next += 1;
        let numbers = |sub: u16| at.bus as u32 | (sec as u32) << 8 | (sub as u32) << 16;
        self.c.write(at, 0x18, numbers(self.last));
        let cap = Cap::of(self.c, at);
        let down = cap.is_some_and(|p| p.leads_down());
        let expected = cap.is_some_and(|p| down && occupied(self.c, &p));
        let below = self.bus(sec as u8, down, expected, depth - 1)?;
        let slot = cap.is_some_and(|p| down && p.slot && p.read(self.c, reg::SLTCAP) & 1 << 6 != 0);
        let spare = slot && below.is_empty();
        if spare {
            self.next = (self.next + self.keep).min(self.last + 1);
        }
        self.c.write(at, 0x18, numbers(self.next - 1));
        Ok(Bridge { spare, below })
    }
}

/// How many empty hot-plug slots are among `nodes`.
fn spares(nodes: &[Node]) -> u64 {
    nodes.iter().filter_map(|n| n.bridge.as_ref()).map(|b| if b.spare { 1 } else { spares(&b.below) }).sum()
}

fn scan(c: &mut impl Cfg, first: u8, last: u8, keep: u16) -> Result<(Vec<Node>, u16), Fail> {
    let mut s = Scan { c, last: last as u16, next: first as u16 + 1, keep, count: 0 };
    let nodes = s.bus(first, true, true, DEEPEST)?;
    Ok((nodes, (last as u16 + 1).saturating_sub(s.next)))
}

/// What needs room among `nodes` in the space `s`: registers, and the windows of bridges.
enum Goal<'a> {
    Bar(Bdf, Bar),
    Window(Bdf, &'a [Node]),
}

/// How a plan is made: `merge` - there is no prefetchable window, that memory goes below 4 GiB too; `extra` -
/// room for each empty slot.
#[derive(Clone, Copy)]
struct Rule {
    s: Space,
    merge: bool,
    extra: u64,
}

fn needs(nodes: &[Node], r: Rule) -> (Vec<Need>, Vec<Goal<'_>>) {
    let mine = |b: &Bar| b.space == r.s || r.merge && r.s == Space::Mem && b.space == Space::Pref;
    let (mut n, mut g) = (Vec::new(), Vec::new());
    for node in nodes {
        for b in node.bars.iter().filter(|b| mine(b)) {
            n.push(Need { size: b.size, align: b.size.max(if r.s == Space::Io { 4 } else { 4096 }) });
            g.push(Goal::Bar(node.at, *b));
        }
        if let Some(b) = &node.bridge {
            let extra = if r.extra == 0 { Need::default() } else { Need { size: r.extra, align: r.s.step() } };
            n.push(if b.spare { extra } else { room(&needs(&b.below, r).0, r.s) });
            g.push(Goal::Window(node.at, &b.below));
        }
    }
    (n, g)
}

/// One thing to write down.
enum Entry {
    Bar(Bdf, Bar, u64),
    Window(Bdf, Space, Range),
}

/// Places everything of `nodes` in `window`; `false`: it does not fit.
fn plan(nodes: &[Node], r: Rule, window: Range, out: &mut Vec<Entry>) -> bool {
    let (n, g) = needs(nodes, r);
    let Some(at) = place(&n, window) else { return false };
    n.iter().zip(g).zip(at).all(|((n, g), at)| match g {
        Goal::Bar(f, b) => {
            out.push(Entry::Bar(f, b, at));
            true
        }
        Goal::Window(f, below) => {
            let w = if n.size == 0 { Range::default() } else { Range::new(at, n.size) };
            out.push(Entry::Window(f, r.s, w));
            plan(below, r, w, out)
        }
    })
}

/// The best plan for the space `s`: what the devices need, and what is left shared out among empty slots.
fn best(nodes: &[Node], s: Space, merge: bool, window: Range) -> Option<Vec<Entry>> {
    let need = room(&needs(nodes, Rule { s, merge, extra: 0 }).0, s).size;
    let share = window.len().saturating_sub(need).checked_div(spares(nodes)).unwrap_or(0);
    let mut extra = if s == Space::Io { 0 } else { share & !(s.step() - 1) };
    loop {
        let mut out = Vec::new();
        if plan(nodes, Rule { s, merge, extra }, window, &mut out) {
            return Some(out);
        }
        if extra == 0 {
            return None;
        }
        // (alignment ate some of it)
        extra = extra / 2 & !(s.step() - 1);
    }
}

fn each<'a>(nodes: &'a [Node], f: &mut impl FnMut(&'a Node)) {
    for n in nodes {
        f(n);
        if let Some(b) = &n.bridge {
            each(&b.below, f);
        }
    }
}

/// Every function on both sides of a link must take the same payload: the smallest of what the port uses
/// now and what each function behind it can take. A port that sends more than its device takes ends in a fatal
/// error of the link.
fn payload(c: &mut impl Cfg, port: &Cap, all: &[Found]) {
    let caps: Vec<Cap> = all.iter().filter_map(|f| Cap::of(c, f.at)).collect();
    let now = port.payload(c);
    let code = caps.iter().fold(now, |least, p| least.min(p.payload_most(c)));
    if code < now {
        port.set_payload(c, code);
    }
    for p in &caps {
        p.set_payload(c, code);
    }
}

/// A bridge passes errors of what is behind it on (SERR# of its bridge control).
pub fn pass_errors_on(c: &mut impl Cfg, bridge: Bdf) {
    c.change(bridge, 0x3c, 1 << 17, 1 << 17);
}

/// Sets up everything behind `port`: finds it, numbers the buses, places and writes the registers and
/// windows, opens the bridges. The functions found, a bridge before what is behind it. Endpoints stay off (no
/// decoding, no bus mastering) until a driver takes them; on failure everything behind the port stays off.
pub fn bring_up(c: &mut impl Cfg, port: &Cap) -> Result<Vec<Found>, Fail> {
    let numbers = c.read(port.at, 0x18);
    let (sec, sub) = ((numbers >> 8) as u8, (numbers >> 16) as u8);
    if sec <= port.at.bus || sub < sec {
        return Err(Fail::NoBuses);
    }
    let (mut nodes, left) = scan(c, sec, sub, 0)?;
    if nodes.is_empty() {
        return Err(Fail::Nothing);
    }
    let empty = spares(&nodes) as u16;
    if empty > 0 && left / empty > 0 {
        // again, now with buses kept for each empty slot (nobody uses the numbers of the first pass yet)
        nodes = scan(c, sec, sub, left / empty)?.0;
    }
    let windows = Windows::read(c, port.at);
    let merge = windows.pref.is_empty();
    let mut entries = Vec::new();
    for s in [Space::Mem, Space::Pref, Space::Io] {
        match best(&nodes, s, merge, windows.of(s)) {
            Some(e) => entries.extend(e),
            // ports: old drivers only; the registers stay at 0
            None if s == Space::Io => {}
            None if s == Space::Pref && merge => {}
            None => return Err(Fail::NoRoom(s)),
        }
    }
    let mut all = Vec::new();
    each(&nodes, &mut |n| all.push(Found { at: n.at, bridge: n.bridge.is_some() }));
    write_down(c, &all, &entries);
    payload(c, port, &all);
    Ok(all)
}

fn write_down(c: &mut impl Cfg, all: &[Found], entries: &[Entry]) {
    for e in entries {
        if let Entry::Bar(f, b, at) = e {
            set_bar(c, *f, b, *at);
        }
    }
    for f in all.iter().filter(|f| f.bridge) {
        let mut w = Windows::default();
        for e in entries {
            if let Entry::Window(at, s, r) = e {
                if *at == f.at {
                    w.set(*s, *r);
                }
            }
        }
        w.write(c, f.at);
        pass_errors_on(c, f.at);
        // decoding of both kinds and bus mastering: what the bridge passes on
        c.change(f.at, 0x04, 0xffff_0007, 0x7);
    }
}

/// The functions behind `port` as they are numbered now, without changing anything (what the firmware set up).
pub fn behind(c: &mut impl Cfg, port: Bdf) -> Vec<Found> {
    fn go(c: &mut impl Cfg, bridge: Bdf, depth: u8, out: &mut Vec<Found>) {
        let numbers = c.read(bridge, 0x18);
        let (sec, sub) = ((numbers >> 8) as u8, (numbers >> 16) as u8);
        if depth == 0 || sec <= bridge.bus || sub < sec {
            return;
        }
        let down = Cap::of(c, bridge).is_some_and(|p| p.leads_down());
        for dev in 0..if down { 1 } else { 32 } {
            for func in 0..8 {
                let at = Bdf::new(sec, dev, func);
                if !answers(c, at, false) || out.len() >= MOST {
                    if func == 0 {
                        break;
                    }
                    continue;
                }
                let head = c.read(at, 0x0c) >> 16;
                let is_bridge = head & 0x7f == 1;
                out.push(Found { at, bridge: is_bridge });
                if is_bridge {
                    go(c, at, depth - 1, out);
                }
                if func == 0 && head & 0x80 == 0 {
                    break;
                }
            }
        }
    }
    let mut out = Vec::new();
    go(c, port, DEEPEST, &mut out);
    out
}

/// Whether `at` is one of the ports a hot-plug slot can belong to.
pub fn slot_port(c: &mut impl Cfg, at: Bdf) -> Option<Cap> {
    let p = Cap::of(c, at)?;
    let hot = matches!(p.kind, Kind::RootPort | Kind::Downstream) && p.slot && p.read(c, reg::SLTCAP) & 1 << 6 != 0;
    hot.then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Fabric, Fn};

    const M: u64 = 1 << 20;
    const PORT: Bdf = Bdf::new(0, 2, 0);

    fn fabric(sec: u8, sub: u8, mem: u64, pref: u64) -> (Fabric, Cap) {
        let mut f = Fabric::default();
        f.add(PORT, Fn::root_port(sec, sub));
        let w = Windows {
            io: Range::new(0x2000, 0x1000),
            mem: if mem == 0 { Range::default() } else { Range::new(0xc000_0000, mem) },
            pref: if pref == 0 { Range::default() } else { Range::new(0x40_0000_0000, pref) },
        };
        w.write(&mut f, PORT);
        let port = Cap::of(&mut f, PORT).unwrap();
        (f, port)
    }

    fn bar(f: &mut Fabric, at: Bdf, i: u16, wide: bool) -> u64 {
        let lo = f.read(at, 0x10 + i * 4) as u64 & !0xf;
        if wide { lo | (f.read(at, 0x14 + i * 4) as u64) << 32 } else { lo }
    }

    fn nvme() -> Fn {
        Fn::endpoint(0x1b36, 0x0010).bar64(0, 16 * 1024, false)
    }

    #[test]
    fn a_disk_in_a_slot_gets_an_address_and_stays_off() {
        let (mut f, port) = fabric(4, 4, 2 * M, 0);
        let mut d = nvme();
        d.busy_ms = 250;
        f.add(Bdf::new(4, 0, 0), d);
        let found = bring_up(&mut f, &port).unwrap();
        let at = Bdf::new(4, 0, 0);
        assert_eq!(found, [Found { at, bridge: false }]);
        assert_eq!(bar(&mut f, at, 0, true), 0xc000_0000);
        assert_eq!(f.read(at, 0x04) & 7, 0, "off until a driver takes it");
        assert!((250..=300).contains(&f.waited), "waited {} ms", f.waited);
    }

    #[test]
    fn an_empty_slot_a_port_without_buses_and_one_without_room() {
        let (mut f, port) = fabric(4, 4, 2 * M, 0);
        assert_eq!(bring_up(&mut f, &port), Err(Fail::Nothing));
        assert!(f.waited <= ANSWER_MS);
        let (mut f, port) = fabric(0, 0, 2 * M, 0);
        assert_eq!(bring_up(&mut f, &port), Err(Fail::NoBuses));
        let (mut f, port) = fabric(4, 4, 0, 0);
        f.add(Bdf::new(4, 0, 0), nvme());
        assert_eq!(bring_up(&mut f, &port), Err(Fail::NoRoom(Space::Mem)));
        assert_eq!(f.read(Bdf::new(4, 0, 0), 0x04) & 7, 0);
        let (mut f, port) = fabric(4, 4, 2 * M, 0);
        f.add(Bdf::new(4, 0, 0), Fn::endpoint(0x8086, 2).bar32(0, 4 << 20, false));
        assert_eq!(bring_up(&mut f, &port), Err(Fail::NoRoom(Space::Mem)));
    }

    #[test]
    fn prefetchable_registers_use_their_window_or_the_one_below_4_gib() {
        let card = || Fn::endpoint(0x1af4, 0x1042).bar32(1, 4096, false).bar64(4, 16 * 1024, true);
        let at = Bdf::new(4, 0, 0);
        let (mut f, port) = fabric(4, 4, 2 * M, 2 * M);
        f.add(at, card());
        bring_up(&mut f, &port).unwrap();
        assert_eq!((bar(&mut f, at, 1, false), bar(&mut f, at, 4, true)), (0xc000_0000, 0x40_0000_0000));
        let (mut f, port) = fabric(4, 4, 2 * M, 0);
        f.add(at, card());
        bring_up(&mut f, &port).unwrap();
        assert_eq!((bar(&mut f, at, 1, false), bar(&mut f, at, 4, true)), (0xc000_4000, 0xc000_0000));
    }

    #[test]
    fn every_function_of_a_card_is_found() {
        let (mut f, port) = fabric(4, 4, 2 * M, 0);
        let mut first = nvme();
        first.set(0x0c, 0x80_0000);
        f.add(Bdf::new(4, 0, 0), first);
        f.add(Bdf::new(4, 0, 3), nvme());
        let found = bring_up(&mut f, &port).unwrap();
        assert_eq!(found.iter().map(|x| x.at.func).collect::<Vec<_>>(), [0, 3]);
        assert_ne!(bar(&mut f, Bdf::new(4, 0, 0), 0, true), bar(&mut f, Bdf::new(4, 0, 3), 0, true));
    }

    /// A dock: a switch whose lower ports lead to a USB controller, a network card and two empty slots.
    fn dock() -> Fn {
        Fn::switch(4, 2)
            .with(Some(0), 0, 0, Fn::endpoint(0x8086, 0x15e9).bar32(0, 64 << 10, false))
            .with(Some(1), 0, 0, Fn::endpoint(0x8086, 0x1539).bar32(0, 128 << 10, false).bar32(3, 16 << 10, false))
    }

    #[test]
    fn a_dock_gets_buses_and_windows_and_its_empty_slots_the_rest() {
        let (mut f, port) = fabric(4, 40, 64 * M, 256 * M);
        f.add(Bdf::new(4, 0, 0), dock());
        let found = bring_up(&mut f, &port).unwrap();
        assert_eq!(found.len(), 7, "{found:?}");
        assert!(found[0].bridge && found[0].at == Bdf::new(4, 0, 0));
        // every window lies inside the one above it, and lower ports do not share buses
        let up = Windows::read(&mut f, Bdf::new(4, 0, 0));
        let ports: Vec<Bdf> = found.iter().filter(|x| x.bridge).skip(1).map(|x| x.at).collect();
        assert_eq!(ports.len(), 4);
        let mut buses = Vec::new();
        for &p in &ports {
            let w = Windows::read(&mut f, p);
            assert!(up.mem.holds(w.mem) && up.pref.holds(w.pref), "{p:?}: {w:?} in {up:?}");
            let n = f.read(p, 0x18);
            buses.push(((n >> 8) as u8, (n >> 16) as u8));
            assert_eq!(f.read(p, 0x04) & 7, 7);
        }
        assert!(buses.windows(2).all(|b| b[0].0 <= b[0].1 && b[0].1 < b[1].0), "{buses:?}");
        // the two empty slots: several buses and more than one megabyte each
        for &p in &ports[2..] {
            let (n, w) = (f.read(p, 0x18), Windows::read(&mut f, p));
            assert!((n >> 16 & 0xff) - (n >> 8 & 0xff) >= 10, "buses {n:#x}");
            assert!(w.mem.len() >= 16 * M && w.pref.len() >= 64 * M, "{w:?}");
        }
        // the devices behind the full ports lie in the windows of their ports
        let nic = Bdf::new(buses[1].0, 0, 0);
        let w = Windows::read(&mut f, ports[1]);
        for i in [0, 3] {
            let at = bar(&mut f, nic, i, false);
            assert!(w.mem.holds(Range::new(at, 16 << 10)), "{at:#x} in {w:?}");
        }
    }

    #[test]
    fn something_plugged_into_a_slot_of_the_dock_later_fits() {
        let (mut f, port) = fabric(4, 40, 64 * M, 256 * M);
        f.add(Bdf::new(4, 0, 0), dock());
        let found = bring_up(&mut f, &port).unwrap();
        let slot = found.iter().filter(|x| x.bridge).last().unwrap().at;
        let hot = slot_port(&mut f, slot).unwrap();
        let bus = (f.read(slot, 0x18) >> 8) as u8;
        f.add(Bdf::new(bus, 0, 0), dock());
        let more = bring_up(&mut f, &hot).unwrap();
        assert_eq!(more.len(), 7);
        assert!(more.iter().all(|x| x.at.bus >= bus));
        assert_eq!(behind(&mut f, PORT).len(), 14, "the whole tree is reachable");
    }

    #[test]
    fn too_few_buses_leave_the_far_end_closed() {
        let (mut f, port) = fabric(4, 6, 64 * M, 0);
        f.add(Bdf::new(4, 0, 0), dock());
        let found = bring_up(&mut f, &port).unwrap();
        // bus 4: the switch, 5: its inside, 6: the first lower port - nothing left for the others
        assert_eq!(found.iter().filter(|x| !x.bridge).count(), 1);
        assert!(found.iter().all(|x| x.at.bus <= 6));
        for p in found.iter().filter(|x| x.bridge).skip(2) {
            assert_eq!(f.read(p.at, 0x18) >> 8, 0, "{:?} forwards nothing", p.at);
        }
    }

    #[test]
    fn an_endless_chain_of_bridges_ends() {
        let mut chain = Fn::switch(1, 0);
        for _ in 0..40 {
            chain = Fn::switch(1, 0).with(Some(0), 0, 0, chain);
        }
        let (mut f, port) = fabric(1, 255, 64 * M, 0);
        f.add(Bdf::new(1, 0, 0), chain);
        let found = bring_up(&mut f, &port).unwrap();
        assert!(found.len() <= 2 * DEEPEST as usize + 2, "{}", found.len());
    }

    #[test]
    fn the_payload_is_what_the_weakest_takes() {
        let (mut f, port) = fabric(4, 4, 2 * M, 0);
        port.set_payload(&mut f, 1);
        let mut d = nvme();
        d.set(0x44, 0); // 128 bytes at most
        f.add(Bdf::new(4, 0, 0), d);
        bring_up(&mut f, &port).unwrap();
        assert_eq!(port.payload(&mut f), 0, "the port sends no more than its device takes");
        let (mut f, port) = fabric(4, 4, 2 * M, 0);
        port.set_payload(&mut f, 1);
        f.add(Bdf::new(4, 0, 0), nvme());
        bring_up(&mut f, &port).unwrap();
        let end = Cap::of(&mut f, Bdf::new(4, 0, 0)).unwrap();
        assert_eq!((port.payload(&mut f), end.payload(&mut f)), (1, 1));
    }
}
