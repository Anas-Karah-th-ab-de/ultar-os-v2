//! Whole transfers over lossy ways ([`way`]): that they end, how fast, and how much is sent
//! needlessly.

mod way;

use ultar_tcp::before;
use way::{transfer, Dice, Fate, Outcome, Way};

const SEG: u32 = 1448;

fn random(way: Way, bytes: u32, seed: u64, per_mille: u64) -> Outcome {
    let mut d = Dice(seed);
    let o = transfer(way, bytes, |data, _| if data && d.hits(per_mille) { Fate::Lost } else { Fate::Arrives });
    o.unwrap_or_else(|| panic!("stall: {way:?} seed {seed}"))
}

/// Each of the segments `which` (numbers within the transfer) is lost the first time it is sent.
fn drops(way: Way, bytes: u32, which: &[u32]) -> Outcome {
    let mut left: Vec<u32> = which.iter().map(|n| way.start.wrapping_add(n * SEG)).collect();
    transfer(way, bytes, |data, seq| match left.iter().position(|&s| data && s == seq) {
        Some(i) => {
            left.remove(i);
            Fate::Lost
        }
        None => Fate::Arrives,
    })
    .expect("ends")
}

#[test]
fn a_clean_way_repeats_nothing() {
    for (sack, stamps) in [(true, true), (true, false), (false, true), (false, false)] {
        let o = transfer(Way { sack, stamps, ..Way::default() }, 8 << 20, |_, _| Fate::Arrives).expect("ends");
        assert_eq!((o.again, o.timeouts, o.lost), (0, 0, 0), "{o:?}");
    }
}

/// Eight holes in the last window, 50 ms round trip: with the reports they are filled within one
/// round trip, without them each costs one.
#[test]
fn many_holes_in_one_window_cost_one_round_trip() {
    let way = Way { delay: 25_000, ..Way::default() };
    let clean = drops(way, 300 * SEG, &[]);
    let holes: Vec<u32> = (0..8).map(|i| 200 + 2 * i).collect();
    let with = drops(way, 300 * SEG, &holes);
    assert_eq!((with.again, with.timeouts), (8, 0), "exactly what was lost: {with:?}");
    let without = drops(Way { sack: false, ..way }, 300 * SEG, &holes);
    let cost = |o: Outcome| (o.took - clean.took) / 50_000;
    println!("8 holes: {} round trips with, {} without reports", cost(with), cost(without));
    assert!(cost(with) <= 1 && cost(without) >= 7, "{with:?} {without:?} {clean:?}");
}

/// One percent loss on a way of 20 ms: faster than without reports, and hardly a segment too many.
#[test]
fn one_percent_loss() {
    let (mut with, mut without) = (0, 0);
    for seed in 0..6 {
        let way = Way::default();
        let o = random(way, 16 << 20, seed, 10);
        assert!(o.again <= o.lost + o.lost / 10 + 2, "{o:?}");
        with += o.took;
        without += random(Way { sack: false, stamps: false, ..way }, 16 << 20, seed, 10).took;
    }
    println!("1 %: {} ms with, {} ms without reports", with / 6000, without / 6000);
    assert!(with * 10 < without * 9, "{with} {without}");
}

/// A repetition that is lost too is noticed by what was sent after it, not by the timeout.
#[test]
fn a_lost_repetition_needs_no_timeout() {
    let way = Way::default();
    let hole = way.start.wrapping_add(300 * SEG);
    let mut times = 0;
    let o = transfer(way, 4 << 20, |data, seq| {
        times += (data && seq == hole) as u32;
        if data && seq == hole && times <= 2 { Fate::Lost } else { Fate::Arrives }
    });
    let o = o.expect("ends");
    assert_eq!((times, o.timeouts, o.again), (3, 0, 2), "{o:?}");
}

/// A whole window is gone: after the timeout it comes back in slow start (some round trips), not
/// one segment each round.
#[test]
fn a_lost_window_comes_back_in_slow_start() {
    for sack in [true, false] {
        let way = Way { sack, ..Way::default() };
        let gone: Vec<u32> = (300..400).collect();
        let clean = drops(way, 700 * SEG, &[]);
        let o = drops(way, 700 * SEG, &gone);
        assert!(o.took - clean.took < 400_000 + 14 * 20_000, "{sack}: {} ms more", (o.took - clean.took) / 1000);
    }
}

/// Segments that overtake each other a little are no loss.
#[test]
fn a_little_disorder_repeats_nothing() {
    let mut n = 0;
    let way = Way::default();
    let o = transfer(way, 4 << 20, |data, _| {
        n += data as u32;
        if data && n % 10 == 0 { Fate::Late(150) } else { Fate::Arrives }
    });
    assert_eq!(o.map(|o| (o.again, o.timeouts)), Some((0, 0)));
}

/// A receiver that forgets what it reported gets it again.
#[test]
fn a_receiver_that_forgets() {
    for at in [30_000u64, 45_000, 60_000, 75_000] {
        for seed in 0..20 {
            let way = Way { forgets: Some(at), ..Way::default() };
            random(way, 2 << 20, seed, 30);
        }
    }
}

/// Four of five packets are lost, data and acknowledgements alike, 430 packets long: a wait of the
/// timer brings one segment across at best. The whole takes more than an hour, and still it is no
/// stall (CI run 51788015667, `tools/fuzz/regressions/tcp/four-of-five-packets-lost`).
#[test]
fn a_way_that_loses_four_of_five_is_slow_and_ends() {
    let mut n = 0;
    let way = Way { delay: 628, each: 441, sack: false, stamps: false, ..Way::default() };
    let o = transfer(way, 59_625, |_, _| {
        n += 1;
        if n <= 430 && n % 5 != 0 { Fate::Lost } else { Fate::Arrives }
    });
    assert!(o.is_some_and(|o| o.took > 3_600_000_000), "{o:?}");
}

/// What a transfer that never ends is: a stall, also while the way goes on losing packets.
#[test]
fn a_way_that_lets_nothing_through_is_a_stall() {
    assert_eq!(transfer(Way::default(), 10_000, |_, _| Fate::Lost), None);
    let deaf = |data, _| if data { Fate::Arrives } else { Fate::Lost };
    assert_eq!(transfer(Way::default(), 10_000, deaf), None, "no acknowledgement arrives");
}

/// Everything at once, across the wrap of the sequence numbers and of the clock, with every mix of
/// options: it ends.
#[test]
fn every_transfer_ends() {
    for seed in 0..400u64 {
        let mut d = Dice(seed);
        let way = Way {
            delay: 200 + d.roll() % 60_000,
            each: 10 + d.roll() % 1500,
            queue: if d.hits(500) { 5 + d.roll() % 200 } else { 0 },
            sack: d.hits(700),
            stamps: d.hits(700),
            start: if d.hits(500) { (d.roll() as u32) | 0xfff0_0000 } else { d.roll() as u32 },
            forgets: d.hits(200).then_some(50_000),
        };
        let (lost, late, twice, acks) = (d.roll() % 250, d.roll() % 100, d.roll() % 50, d.roll() % 250);
        let bytes = 1 + (d.roll() % (600 << 10)) as u32;
        let o = transfer(way, bytes, |data, _| {
            if d.hits(if data { lost } else { acks }) {
                Fate::Lost
            } else if d.hits(late) {
                Fate::Late(d.roll() % 30_000)
            } else if d.hits(twice) {
                Fate::Twice
            } else {
                Fate::Arrives
            }
        });
        assert!(o.is_some(), "stall: seed {seed} {way:?} {bytes}");
    }
}

/// A line with a short queue: the sender finds its rate, and overflows are repeated without
/// timeouts.
#[test]
fn a_short_queue_is_found_out() {
    let way = Way { delay: 10_000, each: 120, queue: 60, ..Way::default() };
    let o = transfer(way, 32 << 20, |_, _| Fate::Arrives).expect("ends");
    let best = u64::from((32u32 << 20) / SEG) * way.each;
    println!("queue 60: {o:?}, the line alone {best} us");
    assert!(o.timeouts == 0 && o.took < best * 2, "{o:?}");
    assert!(o.again <= o.lost + o.lost / 10 + 2, "{o:?}");
}

#[test]
fn the_dice_do_not_stick() {
    let mut d = Dice(1);
    let hits = (0..10_000).filter(|_| d.hits(100)).count();
    assert!((800..1200).contains(&hits), "{hits}");
    assert!(before(u32::MAX, 0));
}
