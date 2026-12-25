use crate::checksum;
use crate::congestion::{Act, Congestion, INITIAL};
use crate::window::{mss_option, scale_option, send_mss, syn_options, Scale, DEFAULT_MSS, MAX_SHIFT, MIN_MSS};
use crate::{before, MSS};

#[test]
fn syn_options_with_and_without_scale() {
    let (o, n) = syn_options(Some(5));
    assert_eq!(&o[..n], &[2, 4, 0x05, 0xb4, 1, 3, 3, 5]);
    let (o, n) = syn_options(None);
    assert_eq!(&o[..n], &[2, 4, 0x05, 0xb4]);
    let (o, _) = syn_options(Some(20));
    assert_eq!(o[7], MAX_SHIFT);
}

#[test]
fn scale_option_found_among_others() {
    // Linux' SYN: MSS, SACK permitted, timestamps, NOP, window scale 7
    let linux = [
        2, 4, 5, 0xb4, 4, 2, 8, 10, 0, 0, 0, 1, 0, 0, 0, 0, 1, 3, 3, 7,
    ];
    assert_eq!(scale_option(&linux), Some(7));
    assert_eq!(scale_option(&syn_options(Some(5)).0), Some(5));
    assert_eq!(scale_option(&[2, 4, 5, 0xb4]), None);
    assert_eq!(scale_option(&[1, 1, 3, 3, 30]), Some(MAX_SHIFT));
}

#[test]
fn scale_option_malformed_is_none() {
    assert_eq!(scale_option(&[]), None);
    assert_eq!(
        scale_option(&[0, 3, 3, 7]),
        None,
        "after the end of the list"
    );
    assert_eq!(scale_option(&[2, 0, 3, 3, 7]), None, "length 0 would loop");
    assert_eq!(scale_option(&[2, 1, 3, 3, 7]), None, "length 1");
    assert_eq!(scale_option(&[3, 3]), None, "cut off");
    assert_eq!(scale_option(&[8, 40, 3, 3, 7]), None, "length past the end");
    assert_eq!(scale_option(&[3, 4, 7, 0]), None, "wrong length");
    assert_eq!(scale_option(&[2]), None);
}

#[test]
fn agreed_only_when_both_offer() {
    assert_eq!(Scale::agreed(Some(5), Some(7)), Scale { rcv: 5, snd: 7 });
    assert_eq!(Scale::agreed(Some(5), None), Scale::default());
    assert_eq!(Scale::agreed(None, Some(7)), Scale::default());
    assert_eq!(
        Scale::agreed(Some(5), Some(99)),
        Scale {
            rcv: 5,
            snd: MAX_SHIFT
        }
    );
}

#[test]
fn windows_shift_except_in_syn() {
    let s = Scale { rcv: 5, snd: 7 };
    assert_eq!(s.announce(1 << 20, false), (1 << 15) as u16);
    assert_eq!(
        s.announce(1 << 20, true),
        65535,
        "a SYN is unshifted and capped"
    );
    assert_eq!(
        s.announce(31, false),
        0,
        "rounded down: never more than fits"
    );
    assert_eq!(s.announce(usize::MAX, false), 65535);
    assert_eq!(s.peer_window(1000, false), 128_000);
    assert_eq!(s.peer_window(1000, true), 1000);
    let max = Scale {
        rcv: 0,
        snd: MAX_SHIFT,
    }
    .peer_window(65535, false);
    assert_eq!(max, 65535 << 14, "fits in u32");
    let none = Scale::default();
    assert_eq!(none.announce(1 << 20, false), 65535);
    assert_eq!(none.peer_window(65535, false), 65535);
}

#[test]
fn sequence_order_wraps() {
    assert!(before(1, 2));
    assert!(!before(2, 1));
    assert!(!before(5, 5));
    assert!(before(u32::MAX - 10, 5), "across the wrap");
}

#[test]
fn slow_start_then_avoidance() {
    let mut c = Congestion::new(1 << 20);
    assert_eq!(c.cwnd, INITIAL);
    // slow start: an acknowledgement of four segments adds at most two
    assert_eq!(c.acked(4 * MSS, 4 * MSS), Act::Nothing);
    assert_eq!(c.cwnd, INITIAL + 2 * MSS);
    assert_eq!(c.acked(MSS, 5 * MSS), Act::Nothing);
    assert_eq!(c.cwnd, INITIAL + 3 * MSS);
    // above the threshold: one segment per window of acknowledged bytes
    c.ssthresh = c.cwnd;
    let w = c.cwnd;
    let mut una = 0u32;
    let mut sent = 0;
    while sent < w {
        una = una.wrapping_add(MSS);
        c.acked(MSS, una);
        sent += MSS;
    }
    // about one segment more (a little less: every step divides by the grown window)
    assert!(
        c.cwnd > w + MSS * 9 / 10 && c.cwnd <= w + MSS,
        "cwnd {} after one window from {}",
        c.cwnd,
        w
    );
}

#[test]
fn window_never_passes_send_buffer() {
    let mut c = Congestion::new(64 * 1024);
    for i in 0..10_000u32 {
        c.acked(2 * MSS, i.wrapping_mul(2 * MSS));
    }
    assert_eq!(c.cwnd, 64 * 1024);
    assert_eq!(c.limit(u32::MAX), 64 * 1024);
    assert_eq!(c.limit(1000), 1000, "the peer's window limits too");
    assert_eq!(
        Congestion::new(10).limit(u32::MAX),
        MSS,
        "at least one segment"
    );
}

#[test]
fn three_duplicates_resend_once_and_halve() {
    let mut c = Congestion::new(1 << 20);
    c.cwnd = 100 * MSS;
    let flight = 80 * MSS;
    let nxt = 1_000_000;
    assert_eq!(c.duplicate(flight, nxt), Act::Nothing);
    assert_eq!(c.duplicate(flight, nxt), Act::Nothing);
    assert_eq!(c.duplicate(flight, nxt), Act::Resend);
    assert_eq!((c.cwnd, c.ssthresh), (40 * MSS, 40 * MSS));
    assert!(c.recovering());
    // more duplicates during recovery: no second retransmission, no second halving
    for _ in 0..10 {
        assert_eq!(c.duplicate(flight, nxt), Act::Nothing);
    }
    assert_eq!(c.cwnd, 40 * MSS);
    // a partial acknowledgement: the next hole goes out now
    assert_eq!(c.acked(MSS, nxt - 10 * MSS), Act::Resend);
    assert_eq!(c.cwnd, 40 * MSS);
    // the full acknowledgement ends the recovery; the window stays halved
    assert_eq!(c.acked(10 * MSS, nxt), Act::Nothing);
    assert!(!c.recovering());
    assert_eq!(c.cwnd, 40 * MSS);
    // a new acknowledgement in congestion avoidance grows it a little
    c.acked(MSS, nxt + MSS);
    assert!(c.cwnd > 40 * MSS && c.cwnd < 41 * MSS);
}

#[test]
fn new_data_resets_the_duplicate_count() {
    let mut c = Congestion::new(1 << 20);
    c.duplicate(10 * MSS, 500);
    c.duplicate(10 * MSS, 500);
    c.acked(MSS, 100);
    assert_eq!(c.duplicate(10 * MSS, 500), Act::Nothing);
    assert_eq!(c.duplicate(10 * MSS, 500), Act::Nothing);
    assert_eq!(c.duplicate(10 * MSS, 500), Act::Resend);
}

#[test]
fn timeout_restarts_at_one_segment() {
    let mut c = Congestion::new(1 << 20);
    c.cwnd = 100 * MSS;
    c.timeout(60 * MSS, 9000);
    assert_eq!((c.cwnd, c.ssthresh), (MSS, 30 * MSS));
    // a second timeout of the same data keeps the threshold
    c.timeout(MSS, 9000);
    assert_eq!(c.ssthresh, 30 * MSS);
    // partial acknowledgements after a timeout: resend the next hole and keep growing
    assert_eq!(c.acked(MSS, 5000), Act::Resend);
    assert_eq!(c.cwnd, 2 * MSS);
    // the full acknowledgement: slow start goes on from where it is (no deflation to ssthresh)
    assert_eq!(c.acked(MSS, 9000), Act::Nothing);
    assert_eq!(c.cwnd, 3 * MSS);
    assert!(!c.recovering());
}

#[test]
fn timeout_threshold_at_least_two_segments() {
    let mut c = Congestion::new(1 << 20);
    c.timeout(100, 1);
    assert_eq!(c.ssthresh, 2 * MSS);
}

#[test]
fn recovery_end_across_sequence_wrap() {
    let mut c = Congestion::new(1 << 20);
    let nxt = 5u32; // wrapped past 2^32
    for _ in 0..3 {
        c.duplicate(20 * MSS, nxt);
    }
    assert_eq!(
        c.acked(MSS, u32::MAX - 100),
        Act::Resend,
        "before the wrap: partial"
    );
    assert_eq!(c.acked(MSS, 5), Act::Nothing, "reaches the end: full");
}

#[test]
fn mss_option_and_send_mss() {
    let linux = [
        2, 4, 5, 0xb4, 4, 2, 8, 10, 0, 0, 0, 1, 0, 0, 0, 0, 1, 3, 3, 7,
    ];
    assert_eq!(mss_option(&linux), Some(1460));
    assert_eq!(send_mss(&linux), MSS);
    // a router clamping for PPPoE or a tunnel
    assert_eq!(send_mss(&[1, 1, 2, 4, 0x05, 0x50]), 1360);
    assert_eq!(send_mss(&[2, 4, 0x23, 0x28]), MSS, "jumbo option: never more than our own");
    assert_eq!(send_mss(&[2, 4, 0, 10]), MIN_MSS);
    assert_eq!(send_mss(&[1, 3, 3, 7]), DEFAULT_MSS, "no option");
    assert_eq!(send_mss(&[2, 3, 5, 0xb4]), DEFAULT_MSS, "wrong length");
    assert_eq!(mss_option(&[2, 4, 5]), None, "cut off");
}

#[test]
fn only_the_acknowledgement_of_our_syn_ends_the_handshake() {
    assert!(crate::completes_handshake(true, 1001, 1001));
    assert!(crate::completes_handshake(true, 0, 0), "wrapped");
    for ack in [0, 1000, 1002, u32::MAX] {
        assert!(!crate::completes_handshake(true, ack, 1001), "{ack}");
    }
    assert!(!crate::completes_handshake(false, 1001, 1001), "no ACK bit");
}

#[test]
fn a_window_counts_only_with_an_acknowledgement_of_what_is_in_flight() {
    let (una, nxt) = (u32::MAX - 10, 20);
    assert!([una, u32::MAX, 0, 20].iter().all(|&a| crate::ack_fits(a, una, nxt)));
    assert!([una - 1, 21, 1 << 31, 1 << 30].iter().all(|&a| !crate::ack_fits(a, una, nxt)));
    assert!(crate::ack_fits(7, 7, 7) && !crate::ack_fits(8, 7, 7), "nothing in flight");
}

#[test]
fn an_acknowledgement_nobody_can_make_is_found_out() {
    let (una, nxt) = (u32::MAX - 10, 20);
    let known = |ack| crate::ack_known(ack, una, nxt, 100);
    assert!([una, 0, 20, una - 100].iter().all(|&a| known(a)));
    assert!([21, una - 101, 1 << 30, 1 << 31, 3 << 30].iter().all(|&a| !known(a)));
}

/// Half a megabyte was acknowledged while the window of the peer closed: a segment it sent before, with
/// data, is overtaken and comes now. It is a real one.
#[test]
fn an_overtaken_acknowledgement_counts_while_the_window_closes() {
    let (mut widest, una, nxt) = (crate::Widest::default(), 500_000, 500_001);
    assert!(!widest.knows(una - 100_000, una, nxt, 0), "never had such a window");
    assert!(widest.knows(una, una, nxt, 1 << 20) && widest.knows(0, una, nxt, 0));
    assert!(!widest.knows(una.wrapping_sub((1 << 20) + 1), una, nxt, 0));
}

#[test]
fn a_question_whether_we_live_stands_one_before_what_comes_next() {
    assert!(crate::asks_again(999, 1000) && crate::asks_again(u32::MAX, 0));
    assert!(!crate::asks_again(1000, 1000) && !crate::asks_again(998, 1000));
}

/// The checksum as RFC 1071 describes it, word by word: what [`checksum`] must agree with.
fn slow_sum(bytes: &[u8]) -> u16 {
    let mut s = 0u32;
    for w in bytes.chunks(2) {
        s += u32::from(w[0]) << 8 | u32::from(*w.get(1).unwrap_or(&0));
        s = (s & 0xffff) + (s >> 16);
    }
    !(s as u16)
}

const A: [u8; 4] = [192, 0, 2, 1];
const B: [u8; 4] = [198, 51, 100, 7];

fn pseudo(proto: u8, seg: &[u8]) -> Vec<u8> {
    [&A[..], &B, &[0, proto], &(seg.len() as u16).to_be_bytes(), seg].concat()
}

fn datagram(data: &[u8], sum: Option<u16>) -> Vec<u8> {
    let mut d = [&[0x12, 0x34, 0, 53][..], &(8 + data.len() as u16).to_be_bytes(), &[0, 0], data].concat();
    let c = sum.unwrap_or_else(|| slow_sum(&pseudo(17, &d)));
    d[6..8].copy_from_slice(&c.to_be_bytes());
    d
}

#[test]
fn checksum_agrees_with_the_rfc_for_every_length() {
    // the example of RFC 1071 §3
    assert_eq!(checksum::of(&[0, 1, 0xf2, 3, 0xf4, 0xf5, 0xf6, 0xf7]), !0xddf2);
    let all: Vec<u8> = (0..1500u32).map(|i| (i * 37 + 11) as u8).collect();
    for n in 0..all.len() {
        assert_eq!(checksum::of(&all[..n]), slow_sum(&all[..n]), "{n}");
        assert_eq!(checksum::tcp(A, B, &all[..n]), slow_sum(&pseudo(6, &all[..n])), "{n}");
    }
    assert_eq!(checksum::of(&[0xff; 65535]), slow_sum(&[0xff; 65535]), "carries of the largest packet");
}

#[test]
fn a_damaged_tcp_segment_is_found() {
    let mut seg = [&[0u8; 20][..], b"GET / HTTP/1.1\r\n\r\nx"].concat();
    seg[12] = 5 << 4;
    assert!(!checksum::tcp_ok(A, B, &seg), "a zero field is no \"unchecked\" for TCP");
    let c = checksum::tcp(A, B, &seg);
    seg[16..18].copy_from_slice(&c.to_be_bytes());
    assert!(checksum::tcp_ok(A, B, &seg));
    for i in 0..seg.len() * 8 {
        seg[i / 8] ^= 1 << (i % 8);
        assert!(!checksum::tcp_ok(A, B, &seg), "bit {i}");
        seg[i / 8] ^= 1 << (i % 8);
    }
    // delivered to another address, cut off
    assert!(!checksum::tcp_ok(A, [198, 51, 100, 8], &seg));
    assert!(!checksum::tcp_ok(A, B, &seg[..seg.len() - 1]));
}

#[test]
fn udp_with_right_no_and_wrong_checksum() {
    let good = datagram(b"hello", None);
    assert_eq!(checksum::udp(A, B, &good), Some(&good[..]));
    // bytes behind the datagram (its length field ends before the packet) are not part of it
    let padded = [&good[..], &[9; 7]].concat();
    assert_eq!(checksum::udp(A, B, &padded), Some(&good[..]));
    let none = datagram(b"hello", Some(0));
    assert_eq!(checksum::udp(A, B, &none), Some(&none[..]), "RFC 768: zero means none was made");
    let sum = u16::from_be_bytes([good[6], good[7]]);
    for wrong in [1, 0xffff, sum ^ 1, sum.swap_bytes()] {
        assert_eq!(checksum::udp(A, B, &datagram(b"hello", Some(wrong))), None, "{wrong:04x}");
    }
    // a sum that comes out as zero is sent as ffff (RFC 768) and is right
    let filler = (0..=u16::MAX)
        .find(|f| slow_sum(&pseudo(17, &datagram(&f.to_be_bytes(), Some(0)))) == 0)
        .map(|f| datagram(&f.to_be_bytes(), Some(0xffff)));
    assert!(filler.is_some_and(|d| checksum::udp(A, B, &d).is_some()));
}

#[test]
fn udp_length_field_that_does_not_fit() {
    for len in [0u16, 7, 14, 65535] {
        let mut d = datagram(b"hello", Some(0));
        d[4..6].copy_from_slice(&len.to_be_bytes());
        assert_eq!(checksum::udp(A, B, &d), None, "{len}");
    }
    assert_eq!(checksum::udp(A, B, &[0; 7]), None);
    assert!(checksum::udp(A, B, &datagram(b"", None)).is_some(), "an empty datagram is one");
}

#[test]
fn udp_over_ipv6_needs_its_checksum() {
    let (a, b) = ([0x20u8; 16], [0x21u8; 16]);
    let mut d = [0x9c, 0x40, 0, 53, 0, 13, 0, 0, b'h', b'e', b'l', b'l', b'o'];
    assert_eq!(checksum::udp6(a, b, &d), None, "none is not allowed");
    checksum::seal_udp6(a, b, &mut d);
    assert_ne!(d[6..8], [0, 0]);
    assert_eq!(checksum::udp6(a, b, &d), Some(&d[..]));
    assert_eq!(checksum::udp6(b, b, &d), None);
    d[9] ^= 4;
    assert_eq!(checksum::udp6(a, b, &d), None);
    // a segment of TCP: the same sum over the longer addresses
    let mut s = [7u8; 25];
    s[16..18].fill(0);
    let c = checksum::tcp(a, b, &s);
    s[16..18].copy_from_slice(&c.to_be_bytes());
    assert!(checksum::tcp_ok(a, b, &s) && !checksum::tcp_ok(a, a, &s));
}

#[test]
fn the_segment_size_for_ipv6_is_announced() {
    assert_eq!(crate::window::syn_options_for(None, 1440).0[..4], [2, 4, 5, 0xa0]);
    assert_eq!(crate::window::syn_options_for(None, 9000), crate::window::syn_options(None));
}

#[test]
fn segments_too_big_for_the_way_go_out_again_without_a_smaller_window() {
    let mut c = Congestion::new(1 << 20);
    let before = c.cwnd;
    c.too_big(14_600);
    assert_eq!(c.cwnd, before);
    assert_eq!(c.acked(1_240, 1_240), Act::Resend, "the next hole at once");
    assert_eq!(c.acked(1_240, 2_480), Act::Resend);
    assert_eq!(c.acked(12_120, 14_600), Act::Nothing);
    assert!(!c.recovering());
}

/// Before the first acknowledgement nothing is lost and nothing went out again, whichever number the
/// connection begins with (found by the fuzz target `tcp`: with 2^31 no byte could be sent).
#[test]
fn the_first_flight_counts_right_wherever_the_numbers_begin() {
    use crate::loss::{Flight, Loss};
    for una in [0, 1, (1 << 31) - 1, 1 << 31, (1 << 31) + 1, u32::MAX - 999, u32::MAX] {
        for sack in [false, true] {
            let mut loss = Loss::new(1 << 20);
            loss.agree(sack);
            let flight = |bytes: u32| Flight { una, end: una.wrapping_add(bytes), smss: 1448 };
            let first = loss.room(&flight(0), 65_535);
            assert!(first >= 1448, "{una:#x}: room for {first}");
            assert_eq!(loss.pipe(&flight(2896)), 2896, "{una:#x}");
            assert_eq!(loss.room(&flight(1448), 65_535), first - 1448, "{una:#x}");
            assert_eq!(loss.next(&flight(2896)), None, "{una:#x}");
        }
    }
}
