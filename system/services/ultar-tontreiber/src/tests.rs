use super::*;

#[test]
fn the_command_word_packs_codec_node_and_verb() {
    assert_eq!(command(0, 0, 0xF_0000), 0x000F_0000);
    assert_eq!(command(2, 0x14, 0x7_0700 | 0xc0), 0x2147_07c0);
    // the verb never reaches the node bits
    assert_eq!(command(0, 1, 0xfff_ffff) >> 20, 1);
}

#[test]
fn connection_lists_resolve_ranges_and_stop_at_their_length() {
    // short form: 3 entries 0x02 0x03 0x0c in one answer
    let short = connections(3, |i| (i == 0).then_some(0x000c_0302));
    assert_eq!(short, vec![2, 3, 0x0c]);
    // range: 0x02, then "up to 0x05"
    let range = connections(2, |_| Some(0x0000_8502));
    assert_eq!(range, vec![2, 3, 4, 5]);
    // long form: two 16-bit entries per answer
    let long = connections(0x80 | 3, |i| {
        Some(if i == 0 { 0x0011_0010 } else { 0x0000_0012 })
    });
    assert_eq!(long, vec![0x10, 0x11, 0x12]);
    // a codec that stops answering ends the list
    assert_eq!(
        connections(8, |i| (i == 0).then_some(0x0403_0201)),
        vec![1, 2, 3, 4]
    );
    // a range downwards or a hostile length never loops or grows without bound
    assert_eq!(connections(2, |_| Some(0x0000_8105)), vec![5, 1]);
    assert!(connections(0x7f, |_| Some(0xffff_ffff)).len() <= 64);
}

#[test]
fn output_pins_rank_speaker_headphones_line() {
    assert_eq!(output_rank(0x4010_0000), None);
    assert_eq!(output_rank(0x9017_0110), Some(0)); // speaker, fixed
    assert_eq!(output_rank(0x0221_1020), Some(1)); // headphones, jack
    assert_eq!(output_rank(0x0101_4010), Some(2)); // line out
    assert_eq!(output_rank(0x01a1_9020), Some(3)); // microphone
}

#[test]
fn ring_sizes_take_the_largest_the_controller_offers() {
    assert_eq!(ring_size(0x40), (2, 256));
    assert_eq!(ring_size(0x60), (2, 256));
    assert_eq!(ring_size(0x20), (1, 16));
    assert_eq!(ring_size(0x10), (0, 2));
}

#[test]
fn output_follows_the_card_and_never_runs_further_ahead_than_allowed() {
    let mut p = Pos::default();
    assert_eq!(p.room(), AHEAD as usize);
    p.sw = 20_000;
    assert_eq!(p.advance(8_000), (0, 8_000));
    assert_eq!(p.room(), (AHEAD - 12_000) as usize);
    // the card wraps the ring
    p.advance(1_000);
    assert_eq!(p.hw, RING as u64 + 1_000);
    // the program fell behind: silence first, at the card's place
    assert_eq!(p.behind(), Some(1_000));
    assert_eq!(p.sw, p.hw + LEAD);
    assert_eq!(p.behind(), None);
    assert_eq!(p.room(), (AHEAD - LEAD) as usize);
}

#[test]
fn input_loses_the_oldest_part_not_the_newest() {
    let mut p = Pos::default();
    p.advance(4_000);
    assert_eq!(p.ready(), 4_000);
    p.sw = 4_000;
    for lpib in [30_000u32, 60_000, 10_000, 40_000] {
        p.advance(lpib);
    }
    assert!(p.hw - 4_000 > RING as u64 - 4096);
    assert_eq!(p.ready(), LEAD as usize);
}

#[test]
fn ring_pieces_wrap_once() {
    assert_eq!(pieces(0, 100), [(0, 100), (0, 0)]);
    assert_eq!(pieces(RING - 4, 12), [(RING - 4, 4), (0, 8)]);
    assert_eq!(pieces(RING + 8, 4), [(8, 4), (0, 0)]);
}

#[test]
fn ac97_position_and_last_entry() {
    use crate::{ac97_last, ac97_position, AC97_PART};
    // entry 0, nothing played yet
    assert_eq!(ac97_position(0, (AC97_PART / 2) as u16), 0);
    // entry 3, a quarter of it played
    assert_eq!(
        ac97_position(3, (AC97_PART * 3 / 8) as u16),
        (3 * AC97_PART + AC97_PART / 4) as u32
    );
    // the last entry, all of it played: back at the start of the ring
    assert_eq!(ac97_position(31, 0), 0);
    // broken values stay in the ring
    assert!(ac97_position(200, u16::MAX) < crate::RING as u32);
    assert_eq!(ac97_last(0), 31);
    assert_eq!(ac97_last(5), 4);
    assert_eq!(ac97_last(37), 4);
}

#[test]
fn a_stream_that_stands_still_is_noticed() {
    use crate::{Progress, STILL};
    use std::time::{Duration, Instant};
    let t = Instant::now();
    let ms = |n| t + Duration::from_millis(n);
    let mut p = Progress::started(t);
    // looked at once a part (85 ms), then not at all for a while, then again with progress
    for i in 1..20u64 {
        assert!(p.look(i * 16384, ms(i * 85)));
    }
    assert!(p.look(40 * 16384, ms(9_000)));
    assert!(p.look(40 * 16384, ms(9_999)));
    assert!(!p.look(40 * 16384, t + Duration::from_millis(9_000) + STILL));
    // from its start on without a single byte
    let mut p = Progress::started(t);
    assert!(p.look(0, ms(500)) && !p.look(0, ms(1_000)));
}

#[test]
fn a_card_that_begins_again_lets_the_places_count_on() {
    use crate::{Pos, LEAD, RING};
    let ring = RING as u64;
    let mut p = Pos::default();
    p.advance(40_000);
    // output: the program was ahead; its sound goes on behind the silence, where the card is in the ring
    p.sw = 50_000;
    let mut out = p.again();
    assert_eq!((out.hw, out.sw), (ring, 50_000));
    assert_eq!(out.advance(4_096), (0, 4_096));
    assert_eq!(out.behind(), Some(4_096));
    assert_eq!(out.sw, ring + 4_096 + LEAD);
    // input: what was not recorded comes as silence, at most what the ring holds
    p.sw = 20_000;
    let mut inn = p.again();
    assert_eq!(inn.ready(), RING - 20_000);
    p.sw = 0;
    assert_eq!(p.again().ready(), LEAD as usize);
    // at the very end of the ring nothing is skipped
    let mut full = Pos::default();
    full.advance(40_000);
    full.advance(0);
    assert_eq!(full.again().hw, ring);
}

#[test]
fn ac97_change_of_entry_between_the_two_registers() {
    use crate::{ac97_look, AC97_PART};
    use std::cell::Cell;
    let full = (AC97_PART / 2) as u16;
    // entry 3 is played to the end; the controller goes on to entry 4 after `at` register reads
    for at in 0..6 {
        let reads = Cell::new(0);
        let next = || {
            reads.set(reads.get() + 1);
            reads.get() > at
        };
        let seen = ac97_look(
            || if next() { 4 } else { 3 },
            || if next() { full } else { 0 },
        );
        // both looks mean the same place: the end of entry 3 is the start of entry 4
        assert_eq!(seen, (4 * AC97_PART) as u32, "change after {at} reads");
    }
    // registers that never agree: still inside the ring
    let n = Cell::new(0u8);
    let civ = || {
        n.set(n.get().wrapping_add(1));
        n.get()
    };
    assert!(ac97_look(civ, || full) < crate::RING as u32);
}

#[test]
fn the_place_of_the_streams_is_told_in_frames_and_a_late_writer_lands_behind_the_silence() {
    use crate::{place, Pos, LEAD};
    let at = |hw, sw| {
        let mut p = Pos::default();
        (p.hw, p.sw) = (hw, sw);
        p
    };
    // 60 ms queued; 10 ms of the microphone wait
    assert_eq!(
        place(at(19_200, 30_720), at(19_200, 17_280)),
        [7_680, 4_800, 4_800, 4_320]
    );
    // the writer fell behind: what comes next sounds after the silence put in front of it
    let [next, played, ..] = place(at(19_200, 9_600), Pos::default());
    assert_eq!((next - played, played), (LEAD / 4, 4_800));
}
