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
