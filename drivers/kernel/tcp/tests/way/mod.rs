//! A transfer over a made-up way: a sender and a receiver put together from the crate's parts the
//! way the kernel does it (`kernel/ultar-kern/src/socket/loss.rs`), and between them a line with a
//! rate, a round trip, and a caller who decides what happens to each packet. No clock but its own:
//! the same input always gives the same run.

use std::collections::{BTreeMap, VecDeque};
use ultar_tcp::loss::{Flight, Loss};
use ultar_tcp::options::{self, Offer, Options, MAX_BLOCKS};
use ultar_tcp::ranges::{size, Block};
use ultar_tcp::report::Report;
use ultar_tcp::stamp::{RoundTrip, Stamps, RTO_MAX};
use ultar_tcp::before;

/// What happens to a packet on the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Arrives,
    Lost,
    /// it arrives this many microseconds late: later packets overtake it
    Late(u64),
    Twice,
}

/// The line and the ends.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    /// one direction, in microseconds
    pub delay: u64,
    /// microseconds a full segment takes on the line
    pub each: u64,
    /// segments that may wait in front of the line; one more is lost (0: as many as come)
    pub queue: u64,
    pub sack: bool,
    pub stamps: bool,
    /// first sequence number
    pub start: u32,
    /// the receiver throws away what it holds ahead of a gap once, at this time (RFC 2018 §8 allows
    /// it)
    pub forgets: Option<u64>,
}

impl Default for Way {
    fn default() -> Self {
        Way {
            delay: 10_000,
            each: 100,
            queue: 0,
            sack: true,
            stamps: true,
            start: 1,
            forgets: None,
        }
    }
}

/// How a transfer went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// microseconds until the last byte was acknowledged
    pub took: u64,
    pub sent: u32,
    pub lost: u32,
    /// segments sent more than once
    pub again: u32,
    pub timeouts: u32,
}

const MSS: u32 = 1460;
const WINDOW: u32 = 1 << 20;
/// Longest wait of the retransmission timer in microseconds, backed off (`RTO_BACKOFF_MAX` in the
/// kernel).
const LONGEST: u64 = 20_000_000;
/// Segments a transfer may send: one over a way that loses every packet has to come to an end too.
/// (No time says that: each lost packet may cost [`LONGEST`], and the longest input of the fuzzer
/// decides about 2^18 of them.)
const MOST: u32 = 1 << 20;

enum Packet {
    Data { seq: u32, len: u32, opts: Vec<u8> },
    Ack { ack: u32, win: u32, opts: Vec<u8> },
}

struct Sender {
    una: u32,
    end: u32,
    stop: u32,
    smss: u32,
    loss: Loss,
    stamps: Option<Stamps>,
    trip: RoundTrip,
    /// without timestamps: the segment being timed (Karn)
    timed: Option<(u32, u64)>,
    window: u32,
    tick: u64,
    tries: u32,
}

struct Receiver {
    nxt: u32,
    told: u32,
    ahead: BTreeMap<u64, u32>,
    report: Report,
    sack: bool,
    stamps: Option<Stamps>,
}

/// Sends `bytes` over `way`; `fate` is asked for every packet in the order they are sent (`true`: a
/// data segment). `None`: a stall – once the way let everything through, the transfer went on for
/// longer than what was missing then takes at most ([`Sender::patience`]), or it never ends
/// ([`MOST`]). (An hour from the start on was no measure: each packet that is lost may cost a wait
/// of the timer, and an input of the fuzzer that lost four of five came to 67 minutes.)
pub fn transfer(way: Way, bytes: u32, mut fate: impl FnMut(bool, u32) -> Fate) -> Option<Outcome> {
    let mut run = Run::new(way, bytes);
    run.fill(&mut fate);
    while run.tx.una != run.tx.stop {
        let next = run.wire.keys().next().map(|k| k.0);
        let timer = run.tx.tick + (run.tx.rto() << run.tx.tries.min(5)).min(20_000_000);
        match next {
            Some(at) if at <= timer => {
                run.now = at;
                let (_, p) = run.wire.pop_first()?;
                run.arrive(p, &mut fate);
            }
            _ => {
                run.now = timer;
                run.timeout(&mut fate);
            }
        }
        if run.now > run.until || run.out.sent > MOST {
            return None;
        }
    }
    run.out.took = run.now;
    assert_eq!(run.rx.nxt, run.tx.stop, "acknowledged what never came");
    Some(run.out)
}

struct Run {
    way: Way,
    now: u64,
    tx: Sender,
    rx: Receiver,
    wire: BTreeMap<(u64, u64), Packet>,
    count: u64,
    /// until when the line is busy
    busy: u64,
    /// when the transfer has to be over, if nothing happens to a packet any more
    until: u64,
    out: Outcome,
    /// highest byte sent so far
    high: u32,
    forget: VecDeque<u64>,
}

impl Sender {
    fn flight(&self) -> Flight {
        Flight { una: self.una, end: self.end, smss: self.smss }
    }

    fn rto(&self) -> u64 {
        self.trip.timeout() * 1000
    }

    /// Until when the transfer is over at the latest if every packet from `now` on arrives (a full
    /// queue in front of the line aside): the timer that runs may be the longest, and after that
    /// each wait brings a missing segment across and is the first one of the next.
    fn patience(&self, now: u64) -> u64 {
        let missing = size((self.una, self.stop)).div_ceil(self.smss);
        now + LONGEST + u64::from(missing) * RTO_MAX * 1000
    }
}

impl Run {
    fn new(way: Way, bytes: u32) -> Run {
        // the handshake: what both offer holds, through the options as they go over the wire
        let stamps = way.stamps.then(|| Stamps::new(0xffff_ff00));
        let offer = Offer {
            mss: MSS,
            scale: Some(5),
            sack: way.sack,
            stamp: stamps.map(|s| s.out(0)),
        };
        let heard = Options::parse(options::syn(&offer).bytes());
        let mut loss = Loss::new(WINDOW);
        loss.agree(heard.sack_ok);
        let start = |v: Option<options::Stamp>| {
            v.map(|v| {
                let mut s = Stamps::new(0xffff_ff00);
                s.start(v.value, 0);
                s
            })
        };
        let smss = MSS - heard.stamp.map_or(0, |_| options::STAMP_LEN);
        let (una, stop) = (way.start, way.start.wrapping_add(bytes));
        let tx = Sender {
            una,
            end: una,
            stop,
            smss,
            loss,
            stamps: start(heard.stamp),
            trip: RoundTrip::default(),
            timed: None,
            window: WINDOW,
            tick: 0,
            tries: 0,
        };
        Run {
            way,
            now: 0,
            until: tx.patience(0),
            tx,
            rx: Receiver {
                nxt: una,
                told: una,
                ahead: BTreeMap::new(),
                report: Report::default(),
                sack: heard.sack_ok,
                stamps: start(heard.stamp),
            },
            wire: BTreeMap::new(),
            count: 0,
            busy: 0,
            out: Outcome::default(),
            high: una,
            forget: way.forgets.into_iter().collect(),
        }
    }

    fn ms(&self) -> u64 {
        self.now / 1000
    }

    /// Puts a packet on the line.
    fn put(
        &mut self,
        data: bool,
        p: impl Fn() -> Packet,
        seq: u32,
        fate: &mut impl FnMut(bool, u32) -> Fate,
    ) {
        let mut at = self.now;
        if data {
            // (one line for the data: segments wait for each other, acknowledgements are small)
            let waiting = self.busy.saturating_sub(self.now) / self.way.each.max(1);
            if self.way.queue > 0 && waiting >= self.way.queue {
                self.out.lost += 1;
                return;
            }
            self.busy = self.busy.max(self.now) + self.way.each;
            at = self.busy;
        }
        let what = fate(data, seq);
        if what != Fate::Arrives {
            self.until = self.tx.patience(self.now);
        }
        let mut arrive = |late: u64| {
            self.count += 1;
            self.wire.insert((at + self.way.delay + late, self.count), p());
        };
        match what {
            Fate::Arrives => arrive(0),
            Fate::Late(us) => arrive(us),
            Fate::Twice => {
                arrive(0);
                arrive(0);
            }
            Fate::Lost => self.out.lost += data as u32,
        }
    }

    fn data(&mut self, (seq, to): Block, fate: &mut impl FnMut(bool, u32) -> Fate) {
        let opts = options::segment(self.tx.stamps.map(|s| s.out(self.ms())), &[], 0);
        self.out.sent += 1;
        if before(seq, self.high) {
            self.out.again += 1;
            self.tx.timed = None;
        } else {
            self.high = to;
            if self.tx.timed.is_none() {
                self.tx.timed = Some((to, self.now / 1000));
            }
        }
        let len = size((seq, to));
        self.put(true, || Packet::Data { seq, len, opts: opts.bytes().to_vec() }, seq, fate);
    }

    /// New data as far as there is room, whole segments only while something is in flight.
    fn fill(&mut self, fate: &mut impl FnMut(bool, u32) -> Fate) {
        loop {
            let f = self.tx.flight();
            let left = size((self.tx.end, self.tx.stop));
            let mut n = self.tx.loss.room(&f, self.tx.window).min(self.tx.smss);
            if f.una != f.end && n < self.tx.smss.min(left) {
                n = 0;
            }
            let n = n.min(left);
            if n == 0 {
                return;
            }
            if f.una == f.end {
                self.tx.tick = self.now;
            }
            self.tx.end = self.tx.end.wrapping_add(n);
            self.data((f.end, self.tx.end), fate);
        }
    }

    fn repeat(&mut self, fate: &mut impl FnMut(bool, u32) -> Fate) {
        let f = self.tx.flight();
        while let Some(b) = self.tx.loss.next(&f) {
            let within = !before(b.0, f.una) && !before(f.end, b.1);
            assert!(within && size(b) <= f.smss && b.0 != b.1, "{b:?} of {f:?}");
            if b.0 == f.una {
                self.tx.tick = self.now;
            }
            self.data(b, fate);
        }
    }

    fn timeout(&mut self, fate: &mut impl FnMut(bool, u32) -> Fate) {
        self.out.timeouts += 1;
        self.tx.tries += 1;
        self.tx.tick = self.now;
        self.tx.timed = None;
        let f = self.tx.flight();
        self.tx.loss.timeout(&f);
        self.repeat(fate);
    }

    fn arrive(&mut self, p: Packet, fate: &mut impl FnMut(bool, u32) -> Fate) {
        match p {
            Packet::Data { seq, len, opts } => {
                if !self.received(seq, len, &Options::parse(&opts)) {
                    return;
                }
                let mut blocks = [(0, 0); MAX_BLOCKS];
                let n = if self.rx.sack { self.rx.report.blocks(&mut blocks) } else { 0 };
                let stamp = self.rx.stamps.map(|s| s.out(self.ms()));
                let opts = options::segment(stamp, &blocks[..n], MSS as usize);
                let held: u32 = self.rx.ahead.values().sum();
                let (ack, win) = (self.rx.nxt, WINDOW - held);
                self.rx.told = ack;
                let opts = opts.bytes().to_vec();
                let packet = || Packet::Ack {
                    ack,
                    win,
                    opts: opts.clone(),
                };
                self.put(false, packet, ack, fate);
            }
            Packet::Ack { ack, win, opts } => {
                self.acknowledged(ack, win, &Options::parse(&opts));
                self.repeat(fate);
                self.fill(fate);
            }
        }
    }

    /// The receiver takes a segment; `false`: an old one (PAWS), not answered here.
    fn received(&mut self, seq: u32, len: u32, o: &Options) -> bool {
        let now = self.ms();
        let rx = &mut self.rx;
        if let (Some(s), Some(v)) = (&mut rx.stamps, o.stamp) {
            if s.old(v.value, now) {
                return false;
            }
            s.take(v.value, (seq, seq.wrapping_add(len)), rx.told, now);
        }
        if self.forget.front().is_some_and(|&t| self.now >= t) {
            self.forget.pop_front();
            rx.ahead.clear();
            rx.report = Report::default();
            self.until = self.tx.patience(self.now);
        }
        // positions as 64-bit numbers, so that the map stays in order across the wrap
        let base = self.way.start;
        let at = |s: u32| u64::from(s.wrapping_sub(base));
        let (from, to) = (at(seq), at(seq) + u64::from(len));
        if to <= at(rx.nxt) || rx.ahead.contains_key(&from) {
            rx.report.twice((seq, seq.wrapping_add(len)));
            return true;
        }
        if from > at(rx.nxt) {
            rx.ahead.insert(from, len);
            rx.report.kept(rx.nxt, (seq, seq.wrapping_add(len)));
            return true;
        }
        let mut reach = to;
        while let Some(e) = rx.ahead.first_entry().filter(|e| *e.key() <= reach) {
            reach = reach.max(e.key() + u64::from(*e.get()));
            e.remove();
        }
        rx.nxt = base.wrapping_add(reach as u32);
        rx.report.upto(rx.nxt);
        true
    }

    fn acknowledged(&mut self, ack: u32, win: u32, o: &Options) {
        let now = self.ms();
        let tx = &mut self.tx;
        let (acked, flight) = (size((tx.una, ack)), size((tx.una, tx.end)));
        if acked > flight {
            return; // an acknowledgement that was overtaken
        }
        let was = core::mem::replace(&mut tx.window, win);
        if acked > 0 {
            tx.una = ack;
            (tx.tries, tx.tick) = (0, self.now);
            if let (Some(s), Some(v)) = (&tx.stamps, o.stamp) {
                if let Some(ms) = s.round_trip(v.echo, now) {
                    tx.trip.sample(ms, flight / (2 * tx.smss));
                }
            } else if let Some((_, at)) = tx.timed.filter(|t| !before(ack, t.0)) {
                tx.timed = None;
                tx.trip.sample((now - at) as u32, 1);
            }
        }
        let duplicate = acked == 0 && flight > 0 && was == win;
        tx.loss.ack(&tx.flight(), acked, duplicate, o.blocks());
    }
}

/// Numbers that look random and are the same in every run (splitmix64).
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let x = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    /// True in `per_mille` of 1000 cases.
    pub fn hits(&mut self, per_mille: u64) -> bool {
        self.roll() % 1000 < per_mille
    }
}
