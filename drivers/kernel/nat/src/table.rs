//! The flows of the devices inside, and what a packet becomes on its way through.

use crate::packet::{age, clamp, quoted, readdress, sum_message, End, Error, Parts, ICMP, TCP, UDP};
use crate::V4;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// Most flows at once.
pub const MOST: usize = 4096;
/// Ports of this device that stand for one inside (it draws its own from 40000 on).
pub const PORTS: core::ops::Range<u16> = 20_000..40_000;

/// So many flows a device loses at once when the table is full.
const BATCH: usize = 64;

/// Milliseconds.
const SECOND: u64 = 1_000;

/// Address and port.
type Place = (V4, u16);
/// A flow as the device inside sees it: protocol, itself, the other side.
type Inside = (u8, Place, Place);
/// The same from outside: protocol, the port here, the other side.
type Outside = (u8, u16, Place);

/// One conversation.
#[derive(Clone, Copy, Debug)]
struct Flow {
    port: u16,
    /// The address outside it began with: it ends with it.
    out: V4,
    last: u64,
    /// TCP: both sides have spoken; which side has said goodbye (1 inside, 2 outside), or a reset (3).
    open: bool,
    closing: u8,
}

impl Flow {
    /// How long it is kept without a packet (RFC 5382 REQ-5, RFC 4787 REQ-5, RFC 5508 REQ-2).
    fn lasts(&self, proto: u8, remote: u16) -> u64 {
        match proto {
            TCP if self.closing == 3 => 10 * SECOND,
            TCP if self.open && self.closing == 0 => (2 * 3600 + 4 * 60) * SECOND,
            TCP => 240 * SECOND,
            // one question, one answer
            UDP if remote == 53 => 30 * SECOND,
            UDP => 300 * SECOND,
            _ => 60 * SECOND,
        }
    }
}

/// The table.
#[derive(Default)]
pub struct Nat {
    flows: BTreeMap<Inside, Flow>,
    outside: BTreeMap<Outside, Inside>,
}

impl Nat {
    /// An empty table.
    pub const fn new() -> Nat {
        Nat {
            flows: BTreeMap::new(),
            outside: BTreeMap::new(),
        }
    }

    /// Flows at the moment.
    pub fn len(&self) -> usize {
        self.flows.len()
    }

    /// None.
    pub fn is_empty(&self) -> bool {
        self.flows.is_empty()
    }

    /// Forgets everything (the sharing ended).
    pub fn clear(&mut self) {
        *self = Nat::new();
    }

    fn remove(&mut self, key: &Inside) {
        if let Some(f) = self.flows.remove(key) {
            self.outside.remove(&(key.0, f.port, key.2));
        }
    }

    /// Forgets what is over at `now` (ms).
    fn expire(&mut self, now: u64) {
        self.tidy(now, |_| true);
    }

    /// The same, and what left with an address this device does not have any more (`own`).
    pub fn tidy(&mut self, now: u64, own: impl Fn(V4) -> bool) {
        let old = |k: &Inside, f: &Flow| now.saturating_sub(f.last) >= f.lasts(k.0, k.2 .1);
        let over = |k: &Inside, f: &Flow| old(k, f) || !own(f.out);
        let gone: Vec<Inside> = self.flows.iter().filter(|(k, f)| over(k, f)).map(|(k, _)| *k).collect();
        gone.iter().for_each(|k| self.remove(k));
    }

    /// How many flows each device inside has.
    fn devices(&self) -> BTreeMap<V4, usize> {
        let mut n = BTreeMap::new();
        for k in self.flows.keys() {
            *n.entry(k.1 .0).or_insert(0) += 1;
        }
        n
    }

    /// Room for one more flow of `device`. In a full table the device with the most gives up those it
    /// has not used for the longest time, an open connection last. `false`: `device` is that one, and
    /// has nothing but open connections.
    fn room(&mut self, device: V4, now: u64) -> bool {
        if self.flows.len() < MOST {
            return true;
        }
        self.expire(now);
        if self.flows.len() < MOST {
            return true;
        }
        let most = self.devices().into_iter().max_by_key(|(a, n)| (*n, *a == device));
        let Some((loser, _)) = most else { return false };
        let its = self.flows.iter().filter(|(k, _)| k.1 .0 == loser);
        let mut its: Vec<_> = its.map(|(k, f)| (k.0 == TCP && f.open && f.closing == 0, f.last, *k)).collect();
        its.sort_unstable();
        // (several at once: a flood does not cost a look at the whole table for each)
        let idle = its.iter().take_while(|f| !f.0).take(BATCH).count();
        let gone = if loser == device { idle } else { idle.max(1) };
        its.iter().take(gone).for_each(|f| self.remove(&f.2));
        gone > 0
    }

    /// The port outside for the device at `inside`: the one it has already, else a new one at random.
    fn port(&self, proto: u8, inside: Place, remote: Place, random: &mut dyn FnMut() -> u16) -> Option<u16> {
        let first = (proto, inside, ([0; 4], 0));
        let last = (proto, inside, ([255; 4], u16::MAX));
        let free = |p: &u16| !self.outside.contains_key(&(proto, *p, remote));
        if let Some(p) = self.flows.range(first..=last).map(|(_, f)| f.port).next().filter(|p| free(p)) {
            return Some(p);
        }
        let taken = |p: u16| {
            let (a, b) = ((proto, p, ([0; 4], 0)), (proto, p, ([255; 4], u16::MAX)));
            self.outside.range(a..=b).next().is_some()
        };
        let count = PORTS.end - PORTS.start;
        let start = random() % count;
        // (nobody else's; when every one is taken, one that is free towards this side)
        let all = || (0..count).map(|i| PORTS.start + (start + i) % count);
        all().take(64).find(|p| !taken(*p)).or_else(|| all().find(free))
    }

    /// A packet of a device inside: afterwards it is one of this device, leaving over a card with
    /// address `out`; `mss`: the largest segment that fits through both cards. `random`: any number.
    pub fn out(
        &mut self,
        p: &mut [u8],
        (out, mss): (V4, u16),
        now: u64,
        random: &mut dyn FnMut() -> u16,
    ) -> Result<(), Error> {
        if let Some((at, inner)) = quoted(p) {
            return self.out_message(p, at, inner);
        }
        let parts = Parts::read(p, false).ok_or(Error::Odd)?;
        let answer = parts.proto == ICMP && p.get(parts.body) == Some(&0);
        if answer {
            return Err(Error::Odd); // nobody outside was let in to ask
        }
        let key = flow_of(&parts);
        let remote = key.2;
        if !self.flows.contains_key(&key) && !self.room(parts.source.0, now) {
            return Err(Error::Full);
        }
        if !age(p) {
            return Err(Error::Old);
        }
        let flow = match self.flows.get(&key) {
            Some(f) => *f,
            None => {
                let port = self.port(parts.proto, parts.source, remote, random).ok_or(Error::Full)?;
                self.outside.insert((parts.proto, port, remote), key);
                Flow {
                    port,
                    out,
                    last: now,
                    open: false,
                    closing: 0,
                }
            }
        };
        self.flows.insert(key, seen(flow, parts.flags(p), 1, now));
        parts.change(p, End::Source, (flow.out, flow.port));
        clamp(p, &parts, mss);
        Ok(())
    }

    /// The address the flow of packet `p` of a device inside leaves with, if it began before: it
    /// stays on its card.
    pub fn leaves_with(&self, p: &[u8]) -> Option<V4> {
        let key = flow_of(&Parts::read(p, false)?);
        self.flows.get(&key).map(|f| f.out)
    }

    /// Ends the flow of packet `p` of a device inside: its card has no way there any more. What is
    /// sent next begins a new one, and the other side says at once that it knows nothing of it.
    pub fn forget(&mut self, p: &[u8]) {
        if let Some(parts) = Parts::read(p, false) {
            self.remove(&flow_of(&parts));
        }
    }

    /// A device inside says that a packet it got could not be delivered.
    fn out_message(&mut self, p: &mut [u8], at: usize, inner: Parts) -> Result<(), Error> {
        let source = p.get(12..16).and_then(|a| V4::try_from(a).ok()).ok_or(Error::Odd)?;
        let key = (inner.proto, inner.target, inner.source);
        let flow = *self.flows.get(&key).filter(|_| inner.target.0 == source).ok_or(Error::Odd)?;
        if !age(p) {
            return Err(Error::Old);
        }
        readdress(p, End::Source, flow.out);
        inner.change(&mut p[at..], End::Target, (flow.out, flow.port));
        sum_message(p);
        Ok(())
    }

    /// A packet from outside to this device: if it answers a flow, it is afterwards one to the
    /// device inside. `Ok(None)`: it is this device's own.
    pub fn back(&mut self, p: &mut [u8], mss: u16, now: u64) -> Result<Option<V4>, Error> {
        if let Some((at, inner)) = quoted(p) {
            return self.back_message(p, at, inner);
        }
        let Some(parts) = Parts::read(p, false) else {
            return Ok(None);
        };
        let remote = match parts.proto {
            ICMP => (parts.source.0, 0),
            _ => parts.source,
        };
        let Some(key) = self.outside.get(&(parts.proto, parts.target.1, remote)).copied() else {
            return Ok(None);
        };
        let ours = |f: &&mut Flow| f.out == parts.target.0;
        let Some(flow) = self.flows.get_mut(&key).filter(ours) else {
            return Ok(None);
        };
        // (only the answer to an echo comes back, not a question)
        if parts.proto == ICMP && p.get(parts.body) != Some(&0) {
            return Ok(None);
        }
        *flow = seen(*flow, parts.flags(p), 2, now);
        if !age(p) {
            return Err(Error::Old);
        }
        parts.change(p, End::Target, key.1);
        clamp(p, &parts, mss);
        Ok(Some(key.1 .0))
    }

    /// A message from outside about a packet that left translated.
    fn back_message(&self, p: &mut [u8], at: usize, inner: Parts) -> Result<Option<V4>, Error> {
        let remote = match inner.proto {
            ICMP => (inner.target.0, 0),
            _ => inner.target,
        };
        let Some(key) = self.outside.get(&(inner.proto, inner.source.1, remote)) else {
            return Ok(None);
        };
        if !self.flows.get(key).is_some_and(|f| f.out == inner.source.0) {
            return Ok(None);
        }
        if !age(p) {
            return Err(Error::Old);
        }
        readdress(p, End::Target, key.1 .0);
        inner.change(&mut p[at..], End::Source, key.1);
        sum_message(p);
        Ok(Some(key.1 .0))
    }
}

/// The flow a packet of a device inside belongs to (an echo's: by its number and the other side).
fn flow_of(parts: &Parts) -> Inside {
    let remote = match parts.proto {
        ICMP => (parts.target.0, 0),
        _ => parts.target,
    };
    (parts.proto, parts.source, remote)
}

/// The state after a segment with `flags` of `side` (1 inside, 2 outside).
fn seen(mut f: Flow, flags: u8, side: u8, now: u64) -> Flow {
    const FIN: u8 = 1;
    const SYN: u8 = 2;
    const RST: u8 = 4;
    f.last = now;
    if flags & RST != 0 {
        f.closing = 3;
    } else if flags & (SYN | FIN) == SYN && side == 1 {
        (f.open, f.closing) = (false, 0); // the same ports once more
    } else if flags & FIN != 0 {
        f.closing |= side;
    }
    f.open |= side == 2 && flags & RST == 0;
    f
}
