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
fn ac97_position_read_as_one() {
    use crate::{ac97_read_position, AC97_PART};
    use std::cell::Cell;
    // the bus master moves from entry 4 (nearly done) to entry 5 between the reads of CIV and
    // PICB: the PICB read belongs to entry 5, so CIV is read again and the look repeated
    let civ = Cell::new(4u8);
    let reads = Cell::new(0);
    let picb = || {
        reads.set(reads.get() + 1);
        if reads.get() == 1 {
            civ.set(5);
            (AC97_PART / 2) as u16
        } else {
            (AC97_PART / 2 - 10) as u16
        }
    };
    assert_eq!(
        ac97_read_position(|| civ.get(), picb),
        (5 * AC97_PART + 20) as u32
    );
    assert_eq!(reads.get(), 2);
    // the mixed look (CIV 4, PICB of entry 5) would have put the card a whole entry back
    assert_eq!(
        crate::ac97_position(4, (AC97_PART / 2) as u16),
        (4 * AC97_PART) as u32
    );
    // a CIV that never holds still: the start of the newest entry seen
    let n = Cell::new(0u8);
    let moving = || {
        n.set(n.get() + 1);
        n.get()
    };
    assert_eq!(ac97_read_position(moving, || 7), (9 * AC97_PART) as u32);
}
