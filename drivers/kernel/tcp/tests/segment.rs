//! Options, the receiver's reports, the clocks: what goes over the wire and how it is read.

use ultar_tcp::options::{segment, syn, Offer, Options, Stamp, MAX_BLOCKS};
use ultar_tcp::ranges::{Block, Ranges};
use ultar_tcp::report::Report;
use ultar_tcp::stamp::{RoundTrip, Stamps, RTO_MAX, RTO_MIN};

/// The SYN of Linux 6: MSS 1460, SACK permitted, timestamps, NOP, window scale 7.
const LINUX: [u8; 20] = [2, 4, 5, 0xb4, 4, 2, 8, 10, 0x12, 0x34, 0x56, 0x78, 0, 0, 0, 0, 1, 3, 3, 7];

#[test]
fn our_syn_is_the_one_linux_sends() {
    let offer = Offer { mss: 1460, scale: Some(7), sack: true, stamp: Some(Stamp { value: 0x1234_5678, echo: 0 }) };
    assert_eq!(syn(&offer).bytes(), LINUX);
    let o = Options::parse(&LINUX);
    assert_eq!((o.mss, o.scale, o.sack_ok, o.stamp), (Some(1460), Some(7), true, offer.stamp));
    assert!(o.blocks().is_empty());
}

#[test]
fn every_offer_reads_back() {
    let stamp = Some(Stamp { value: u32::MAX, echo: 7 });
    for (scale, sack, stamp) in [(None, false, None), (Some(5), false, None), (None, true, None), (Some(5), true, None), (None, false, stamp), (Some(0), true, stamp)] {
        let w = syn(&Offer { mss: 1220, scale, sack, stamp });
        assert_eq!(w.bytes().len() % 4, 0);
        let o = Options::parse(w.bytes());
        assert_eq!((o.mss, o.scale, o.sack_ok, o.stamp), (Some(1220), scale, sack, stamp));
    }
    assert_eq!(Options::parse(syn(&Offer { mss: 9000, ..Offer::default() }).bytes()).mss, Some(1460));
}

#[test]
fn as_many_blocks_as_fit() {
    let blocks: [Block; MAX_BLOCKS] = [(10, 20), (30, 40), (u32::MAX - 5, 5), (70, 80)];
    let stamp = Some(Stamp { value: 1, echo: 2 });
    for (stamp, room, want) in [(None, 1460, 4), (stamp, 1460, 3), (stamp, 12, 0), (stamp, 23, 0), (stamp, 24, 1), (None, 0, 0), (None, 28, 3)] {
        let w = segment(stamp, &blocks, room);
        let o = Options::parse(w.bytes());
        assert_eq!((o.blocks(), o.stamp), (&blocks[..want], stamp), "room {room}");
        assert!(w.bytes().len() <= room.max(if stamp.is_some() { 12 } else { 0 }) && w.bytes().len() <= 40);
        assert_eq!(w.bytes().len() % 4, 0);
    }
    assert!(segment(None, &[], 1460).bytes().is_empty());
}

#[test]
fn malformed_options_end_the_list() {
    let parse = Options::parse;
    assert_eq!(parse(&[]), Options::default());
    for bad in [&[8, 0, 3, 3, 7][..], &[8, 1, 3, 3, 7], &[8, 40, 3, 3, 7], &[0, 3, 3, 7], &[3], &[5, 10, 0, 0]] {
        assert_eq!(parse(bad), Options::default(), "{bad:?}");
    }
    // wrong lengths are skipped, what follows is read; of each kind the first counts
    let o = parse(&[8, 6, 0, 0, 0, 0, 5, 6, 1, 2, 3, 4, 3, 4, 7, 7, 3, 3, 9, 3, 3, 2, 4, 2]);
    assert_eq!((o.stamp, o.blocks().len(), o.scale, o.sack_ok), (None, 0, Some(9), true));
}

#[test]
fn ranges_join_and_stay_in_order() {
    let mut r: Ranges<4> = Ranges::new();
    let base = u32::MAX - 100;
    let at = |n: u32| base.wrapping_add(n);
    assert_eq!(r.add(base, (at(50), at(60))), 10);
    assert_eq!(r.add(base, (at(200), at(210))), 10, "behind the wrap");
    assert_eq!(r.add(base, (at(90), at(100))), 10);
    assert_eq!(r.all(), &[(at(50), at(60)), (at(90), at(100)), (at(200), at(210))]);
    assert_eq!(r.add(base, (at(55), at(95))), 30, "joins two");
    assert_eq!(r.add(base, (at(100), at(120))), 20, "touches");
    assert_eq!(r.add(base, (at(60), at(70))), 0, "nothing new");
    assert_eq!(r.all(), &[(at(50), at(120)), (at(200), at(210))]);
    assert_eq!((r.find(at(119)), r.find(at(120)), r.bytes()), (Some((at(50), at(120))), None, 80));
    assert_eq!((r.add(base, (at(1), at(2))), r.add(base, (at(5), at(6))), r.add(base, (at(8), at(9)))), (1, 1, 0), "full");
    assert_eq!(r.add(base, (at(0), at(300))), 218, "one range over all");
    r.drop_below(at(100));
    assert_eq!(r.all(), &[(at(100), at(300))]);
    r.drop_below(at(300));
    assert!(r.is_empty());
}

fn told(r: &mut Report) -> Vec<Block> {
    let mut out = [(0, 0); MAX_BLOCKS];
    let n = r.blocks(&mut out);
    out[..n].to_vec()
}

#[test]
fn the_range_that_grew_last_comes_first() {
    let mut r = Report::default();
    assert!(r.is_empty() && told(&mut r).is_empty());
    for b in [(200, 300), (400, 500), (600, 700), (800, 900), (1000, 1100)] {
        r.kept(100, b);
    }
    assert_eq!(told(&mut r), [(1000, 1100), (800, 900), (600, 700), (400, 500)]);
    r.kept(100, (300, 350));
    assert_eq!(told(&mut r)[..2], [(200, 350), (1000, 1100)], "RFC 2018 §4: the block with the segment that came last");
    // the gap closes: what is in the stream is not reported any more
    r.upto(500);
    assert_eq!(told(&mut r), [(1000, 1100), (800, 900), (600, 700)]);
    r.upto(1100);
    assert!(r.is_empty());
}

#[test]
fn what_came_twice_is_told_once() {
    let mut r = Report::default();
    r.kept(100, (200, 300));
    r.twice((50, 100));
    assert_eq!(told(&mut r), [(50, 100), (200, 300)], "RFC 2883 §4");
    assert_eq!(told(&mut r), [(200, 300)]);
    r.twice((200, 300));
    assert_eq!(told(&mut r), [(200, 300)]);
}

#[test]
fn clocks() {
    let mut s = Stamps::new(0xffff_fff0);
    assert_eq!(s.out(5), Stamp { value: 0xffff_fff5, echo: 0 });
    assert_eq!(s.out(20).value, 4, "wraps");
    s.start(1000, 20);
    assert_eq!(s.out(21).echo, 1000);
    // a later segment, not behind what was acknowledged: its time is echoed; one behind a gap or
    // not yet due is not
    s.take(1010, (500, 500), 500, 30);
    assert_eq!(s.out(30).echo, 1010);
    s.take(1020, (501, 600), 500, 31);
    assert_eq!(s.out(31).echo, 1010, "the first one not acknowledged yet counts (RFC 7323 §4.3)");
    // a forged segment behind what was acknowledged, its time far ahead: the real ones stay current
    s.take(1_000_000, (0, 100), 500, 32);
    assert_eq!(s.out(32).echo, 1010);
    assert!(!s.old(1020, 32), "one segment from nowhere stopped the connection");
    // an old segment, also across the wrap of the peer's clock
    assert!(s.old(1009, 40) && !s.old(1010, 40) && !s.old(1011, 40));
    let day = 24 * 3600 * 1000;
    assert!(!s.old(1009, 25 * day), "after 24 days of silence the time heard says nothing");
    s.start(5, 40);
    assert!(s.old(u32::MAX, 41));
    // round trips from the echo
    assert_eq!(s.round_trip(s.out(100).value, 130), Some(30));
    assert_eq!(s.round_trip(s.out(200).value, 130), None, "from the future");
    assert_eq!(s.round_trip(s.out(100).value, 100 + 61_000), None, "too long ago");
}

#[test]
fn round_trips() {
    let mut t = RoundTrip::default();
    assert_eq!((t.ms(), t.timeout()), (0, RTO_MIN));
    t.sample(600, 1);
    assert_eq!((t.ms(), t.timeout()), (600, 1800), "RFC 6298 (2.2): SRTT + 4 * R/2");
    for _ in 0..200 {
        t.sample(600, 1);
    }
    assert_eq!(t.ms(), 600);
    assert!((600..700).contains(&t.timeout()), "{}", t.timeout());
    // many samples in one round trip count as much as one
    let (mut one, mut many) = (t, t);
    one.sample(1000, 1);
    (0..50).for_each(|_| many.sample(1000, 50));
    assert!(one.ms().abs_diff(many.ms()) <= 5, "{} {}", one.ms(), many.ms());
    for _ in 0..100 {
        t.sample(u32::MAX, 1);
    }
    assert_eq!(t.timeout(), RTO_MAX);
    let mut quick = RoundTrip::default();
    quick.sample(0, 1);
    assert_eq!(quick.timeout(), RTO_MIN);
}
