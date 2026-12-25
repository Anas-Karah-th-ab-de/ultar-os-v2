//! Target `tcp`: `drivers/kernel/tcp` as `kernel/ultar-kern/src/socket/way.rs` uses it (OFFEN-PLAN
//! 8.3) – the options of every segment, the sender's picture of what is lost, the receiver's
//! report, the clocks. The first byte says what the rest is:
//!
//! * 0 – the options of a segment, as they come from the network; what is read is written and read
//!   again;
//! * 1 – acknowledgements of a peer that says whatever it likes: the sender only ever repeats bytes
//!   that are in flight, in order, and finds an end;
//! * 2 – a whole transfer (`drivers/kernel/tcp/tests/way`): the bytes decide what happens to each
//!   packet; once they are used up everything arrives, so the transfer has to end, in the time that
//!   what was missing then takes at most;
//! * 3 – segments at a receiver: what it reports are ranges it holds.

#[cfg_attr(not(test), allow(dead_code))] // its `Dice` serves only the tests below
#[path = "../../../drivers/kernel/tcp/tests/way/mod.rs"]
pub(crate) mod way;

use ultar_tcp::loss::{Flight, Loss};
use ultar_tcp::options::{segment, syn, Offer, Options, MAX_BLOCKS};
use ultar_tcp::ranges::{size, Block};
use ultar_tcp::report::Report;
use way::{transfer, Fate, Way};

/// The bytes of the input as numbers; 0 once they are used up.
struct Input<'a>(&'a [u8]);

impl Input<'_> {
    fn byte(&mut self) -> u8 {
        let b = self.0.first().copied().unwrap_or(0);
        self.0 = self.0.get(1..).unwrap_or_default();
        b
    }

    fn half(&mut self) -> u32 {
        u32::from(self.byte()) << 8 | u32::from(self.byte())
    }

    fn word(&mut self) -> u32 {
        self.half() << 16 | self.half()
    }
}

pub fn run(data: &[u8]) {
    let Some((&kind, rest)) = data.split_first() else {
        return;
    };
    match kind % 4 {
        0 => options(rest),
        1 => sender(Input(rest)),
        2 => whole(Input(rest)),
        _ => receiver(Input(rest)),
    }
}

fn options(raw: &[u8]) {
    let o = Options::parse(&raw[..raw.len().min(40)]);
    let w = segment(o.stamp, o.blocks(), 1460);
    let again = Options::parse(w.bytes());
    assert_eq!(again.stamp, o.stamp);
    let fit = if o.stamp.is_some() { MAX_BLOCKS - 1 } else { MAX_BLOCKS };
    assert_eq!(again.blocks(), &o.blocks()[..o.blocks().len().min(fit)]);
    let offer = Offer {
        mss: u32::from(o.mss.unwrap_or(536)),
        scale: o.scale,
        sack: o.sack_ok,
        stamp: o.stamp,
    };
    let w = syn(&offer);
    let again = Options::parse(w.bytes());
    assert!(w.bytes().len().is_multiple_of(4) && w.bytes().len() <= 40);
    assert_eq!(
        (again.scale, again.sack_ok, again.stamp),
        (o.scale, o.sack_ok, o.stamp)
    );
}

/// The pieces that go out again now: within the flight, each behind the one before, and not without
/// end.
fn repeats(loss: &mut Loss, f: &Flight) {
    let (mut last, mut n) = (f.una, 0);
    while let Some(b) = loss.next(f) {
        let (from, to) = (size((f.una, b.0)), size((f.una, b.1)));
        assert!(from < to && to <= size((f.una, f.end)), "{b:?} of {f:?}");
        assert!(size(b) <= f.smss && size((f.una, last)) <= from, "{b:?}");
        last = b.1;
        n += 1;
        assert!(
            n <= size((f.una, f.end)) / f.smss + 260,
            "{n} pieces of {f:?}"
        );
    }
    let flight = size((f.una, f.end));
    assert!(loss.pipe(f) <= 2 * flight, "{} of {flight}", loss.pipe(f));
}

fn sender(mut i: Input) {
    const MAX: u32 = 1 << 20;
    let mut loss = Loss::new(MAX);
    loss.agree(!i.byte().is_multiple_of(4));
    let una = i.word();
    let mut f = Flight {
        una,
        end: una,
        smss: 1448,
    };
    while !i.0.is_empty() {
        let (what, flight) = (i.byte(), size((f.una, f.end)));
        match what % 8 {
            // new data, as much as there is room for
            0 | 1 => {
                let room = loss.room(&f, i.half() << 5);
                assert!(room + flight <= MAX.max(flight), "{room} beside {flight}");
                f.end = f.end.wrapping_add(room.min(i.half() * 16));
            }
            2 => loss.timeout(&f),
            3 => {
                f.smss = (f.smss - i.half() % 200).max(536);
                loss.too_big(&f);
            }
            _ => {
                let acked = if what & 8 == 0 {
                    0
                } else {
                    (i.half() * 16).min(flight)
                };
                f.una = f.una.wrapping_add(acked);
                let mut blocks = [(0, 0); MAX_BLOCKS];
                let n = usize::from(what >> 4) % (MAX_BLOCKS + 1);
                for b in &mut blocks[..n] {
                    // mostly near the flight, sometimes anywhere
                    let from = if i.byte() < 250 {
                        f.una.wrapping_add(i.half() * 16)
                    } else {
                        i.word()
                    };
                    *b = (from, from.wrapping_add(i.half() % 5000));
                }
                loss.ack(&f, acked, acked == 0, &blocks[..n]);
            }
        }
        if f.una != f.end || what % 8 > 3 {
            repeats(&mut loss, &f);
        }
    }
}

fn whole(mut i: Input) {
    let flags = i.byte();
    let way = Way {
        delay: 100 + u64::from(i.half()),
        each: 1 + u64::from(i.byte()) * 8,
        queue: u64::from(i.byte()),
        sack: flags & 1 != 0,
        stamps: flags & 2 != 0,
        start: i.word(),
        forgets: (flags & 4 != 0).then(|| u64::from(i.half()) * 100),
    };
    let bytes = 1 + i.half() * 8;
    let mut late = 0;
    let end = transfer(way, bytes, |_, _| match i.byte() {
        // (a loss after four others in a row would only measure the timeout)
        1..=60 if late < 4 => {
            late += 1;
            Fate::Lost
        }
        b @ 61..=90 => Fate::Late(u64::from(b) * 300),
        91..=100 => Fate::Twice,
        _ => {
            late = 0;
            Fate::Arrives
        }
    });
    assert!(end.is_some(), "stall: {way:?}, {bytes} bytes");
}

fn receiver(mut i: Input) {
    let mut r = Report::default();
    let mut nxt = i.word();
    let mut held: Vec<Block> = Vec::new();
    while !i.0.is_empty() {
        let (what, at) = (i.byte(), nxt.wrapping_add(1 + i.half()));
        let b = (at, at.wrapping_add(1 + i.half() % 1448));
        match what % 4 {
            0 => {
                nxt = at;
                r.upto(nxt);
                held.retain(|h| size((nxt, h.1)) < 1 << 31 && h.1 != nxt);
            }
            1 => r.twice(b),
            _ => {
                r.kept(nxt, b);
                held.push(b);
            }
        }
        let mut out = [(0, 0); MAX_BLOCKS];
        let n = r.blocks(&mut out);
        let first = usize::from(what % 4 == 1);
        for (k, t) in out[..n].iter().enumerate().skip(first) {
            assert!(size(*t) > 0 && !out[..k].contains(t));
            assert!(size((nxt, t.0)) < 1 << 31, "{t:?} below {nxt}");
            // each end of a report is the end of something that came (the front may be cut off)
            assert!(held.iter().any(|h| h.1 == t.1), "{t:?} was never held");
        }
    }
}

/// One input per kind.
pub fn seeds() -> Vec<Vec<u8>> {
    let linux = [
        0, 2, 4, 5, 0xb4, 4, 2, 8, 10, 0x12, 0x34, 0x56, 0x78, 0, 0, 0, 0, 1, 3, 3, 7,
    ];
    let report = [
        0, 1, 1, 8, 10, 0, 0, 0, 1, 0, 0, 0, 2, 1, 1, 5, 18, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0,
        0, 4, 0,
    ];
    let mut hostile = vec![1, 1, 0xff, 0xff, 0xf0, 0, 0, 0x7f, 0xff, 0xff, 0xff];
    for k in 0..24u8 {
        hostile.extend([0x24, 1, 0, 100 + k, 5, 168]);
    }
    hostile.extend([2, 0x0c, 0, 90, 0, 0x7f, 0xff, 0xff, 0xff]);
    let mut lossy = vec![2, 3, 0x27, 0x10, 12, 0, 0xff, 0xff, 0xff, 0, 0xff, 0xff];
    lossy.extend((0..200u8).map(|k| if k % 9 == 4 { 30 } else { 255 }));
    let ahead = (0..20u8).flat_map(|k| [2 + (k % 5 == 4) as u8 * 2, k * 6, 0, 5, 167]);
    let ahead = [3, 0xff, 0xff, 0xff, 0]
        .into_iter()
        .chain(ahead)
        .collect();
    vec![linux.to_vec(), report.to_vec(), hostile, lossy, ahead]
}

#[cfg(test)]
mod tests {
    use super::way::Dice;

    #[test]
    fn the_seeds_run() {
        for s in super::seeds() {
            super::run(&s);
        }
    }

    /// Without a fuzzer at hand: seeds with changed bytes, and noise. `ULTAR_FUZZ_ROUNDS` for more.
    #[test]
    fn many_inputs_run() {
        let rounds = std::env::var("ULTAR_FUZZ_ROUNDS")
            .ok()
            .and_then(|r| r.parse().ok())
            .unwrap_or(4000u64);
        let seeds = super::seeds();
        for round in 0..rounds {
            let mut d = Dice(round);
            let mut s = seeds[d.roll() as usize % seeds.len()].clone();
            if d.hits(300) {
                s.extend((0..d.roll() % 600).map(|_| d.roll() as u8));
            }
            for _ in 0..d.roll() % 24 {
                let at = 1 + d.roll() as usize % (s.len() - 1);
                s[at] = d.roll() as u8;
            }
            let run = std::panic::catch_unwind(|| super::run(&s));
            assert!(run.is_ok(), "round {round}: {s:?}");
        }
    }
}
