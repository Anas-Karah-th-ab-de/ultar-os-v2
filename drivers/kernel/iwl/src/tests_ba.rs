//! Block acknowledgement and the transmit/receive bookkeeping around it: what the firmware
//! reports (`BA_NOTIF`, frame releases, the reorder word of a received frame), the ADDBA answer,
//! the BAID commands and the reorder buffer.

use crate::ba::{self, Mark, Reorder, Verdict};
use crate::{cmd, frame, rx};
use alloc::vec;
use alloc::vec::Vec;

const OWN: [u8; 6] = [0x20, 0xbd, 0x1d, 0xc7, 0xf1, 0x87];
const AP: [u8; 6] = [0x32, 0xec, 0x58, 0xec, 0x6e, 0x54];

/// A `BA_NOTIF` v7 payload: station 0, `txed`/`done`, and the TFD list.
fn ba_notif_bytes(txed: u16, done: u16, tfds: &[(u16, u16, u8)]) -> Vec<u8> {
    let mut p = vec![0u8; 32];
    p[14..16].copy_from_slice(&txed.to_le_bytes());
    p[16..18].copy_from_slice(&done.to_le_bytes());
    p[28..30].copy_from_slice(&(tfds.len() as u16).to_le_bytes());
    for &(q, idx, tid) in tfds {
        p.extend_from_slice(&q.to_le_bytes());
        p.extend_from_slice(&idx.to_le_bytes());
        p.extend_from_slice(&[0, tid, 0, 0]);
    }
    p
}

#[test]
fn aggregated_frames_are_given_back_by_the_block_ack_notification() {
    let p = ba_notif_bytes(12, 11, &[(2, 300, 0)]);
    let n = rx::ba_notif(&p).unwrap();
    assert_eq!((n.sta_id, n.txed, n.done), (0, 12, 11));
    assert_eq!(
        n.tfds,
        vec![rx::BaTfd {
            queue: 2,
            index: 300,
            tid: 0
        }]
    );
    // a list longer than the packet is refused, not read past its end
    let mut short = ba_notif_bytes(1, 1, &[(2, 5, 0)]);
    short.truncate(36);
    assert_eq!(rx::ba_notif(&short), None);
    // queue of 256 slots, read pointer 40, 20 in flight: index 300 % 256 = 44 frees 4
    assert_eq!(ba::reclaimed(40, 20, 300, 256), Some(4));
    // the same report again frees nothing; one behind the read pointer is out of range
    assert_eq!(ba::reclaimed(44, 16, 300, 256), Some(0));
    assert_eq!(ba::reclaimed(44, 16, 43, 256), None);
    // across the wrap of the ring and of the 16-bit pointer
    assert_eq!(ba::reclaimed(65530, 10, 2, 256), Some(8));
}

#[test]
fn frame_release_notifications() {
    assert_eq!(rx::frame_release(&[3, 0, 0x34, 0x12]), Some((3, 0x234)));
    // BAR release: station 0, TID 5; BAID 2, NSSN 0x123
    let mut p = Vec::new();
    p.extend_from_slice(&5u32.to_le_bytes());
    p.extend_from_slice(&(2u32 << 24 | 0x456 << 12 | 0x123).to_le_bytes());
    assert_eq!(rx::bar_frame_release(&p), Some((2, 0x123, 0, 5)));
    assert_eq!(rx::bar_frame_release(&p[..7]), None);
}

#[test]
fn an_accepted_block_ack_session_and_its_firmware_commands() {
    // ADDBA request: token 9, A-MSDU allowed, immediate, TID 6, window 256, timeout 0, SSN 0x123
    let params: u16 = 1 | 2 | 6 << 2 | 256 << 6;
    let mut body = vec![3, 0, 9];
    body.extend_from_slice(&params.to_le_bytes());
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(&(0x123u16 << 4).to_le_bytes());
    let req = ba::addba_request(&body).unwrap();
    assert_eq!(
        (
            req.token,
            req.amsdu,
            req.immediate,
            req.tid,
            req.window,
            req.ssn
        ),
        (9, true, true, 6, 256, 0x123)
    );
    assert!(req.acceptable());
    assert_eq!(req.our_window(), 64);
    let f = ba::addba_response(AP, OWN, 4, true, &req, ba::SUCCESS);
    assert_eq!((f[0], f[1] & 0x40), (0xd0, 0x40));
    // success, immediate, TID 6, window 64, no A-MSDU inside the A-MPDU
    let ours: u16 = 2 | 6 << 2 | 64 << 6;
    assert_eq!(
        f[24..],
        [3, 1, 9, 0, 0, ours as u8, (ours >> 8) as u8, 0, 0]
    );
    // delayed block ack or a TID above 7 is not taken
    let mut delayed = body.clone();
    delayed[3] &= !2;
    assert!(!ba::addba_request(&delayed).unwrap().acceptable());
    // DELBA of the originator for TID 6
    assert_eq!(ba::delba(&[3, 2, 0x00, 0x68, 37, 0]), Some((6, true)));
    assert_eq!(ba::delba(&[3, 0, 0, 0]), None);
    // the BAID commands (RX_BAID_ALLOCATION_CONFIG_CMD v3)
    assert_eq!(
        cmd::baid_add(6, 0x123, 64),
        [0, 0, 0, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0x23, 0x01, 64, 0]
    );
    assert_eq!(
        cmd::baid_remove(6),
        [2, 0, 0, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]
    );
}

/// Like the driver: a frame that passes goes up before anything else, a held one through `out`.
fn take(r: &mut Reorder<u16>, m: Mark, item: u16, out: &mut Vec<u16>) {
    if r.admit(m, || item, out) == Verdict::Pass {
        out.push(item);
    }
}

fn mark(sn: u16, nssn: u16) -> Mark {
    Mark {
        sn,
        nssn,
        old_sn: false,
        duplicate: false,
        amsdu: false,
        last_subframe: false,
    }
}

#[test]
fn received_aggregates_go_up_in_order() {
    let mut r: Reorder<u16> = Reorder::new(100, 8);
    let mut out = Vec::new();
    // in order: straight up
    take(&mut r, mark(100, 101), 100, &mut out);
    take(&mut r, mark(101, 102), 101, &mut out);
    assert_eq!(out, [100, 101]);
    out.clear();
    // 102 is lost for now: 103 and 104 wait
    take(&mut r, mark(103, 102), 103, &mut out);
    take(&mut r, mark(104, 102), 104, &mut out);
    assert_eq!((out.len(), r.stored()), (0, 2));
    // the retransmitted 102 lets all three go, in order
    take(&mut r, mark(102, 105), 102, &mut out);
    assert_eq!(out, [102, 103, 104]);
    assert_eq!(r.stored(), 0);
    out.clear();
    // a duplicate and a frame behind the window are dropped
    take(&mut r, 
        Mark {
            duplicate: true,
            ..mark(104, 105)
        },
        1,
        &mut out,
    );
    take(&mut r, 
        Mark {
            old_sn: true,
            ..mark(90, 105)
        },
        2,
        &mut out,
    );
    assert_eq!((out.len(), r.dropped), (0, 2));
    // a hole the firmware gives up on (frame release): what waits behind it goes up
    take(&mut r, mark(106, 105), 106, &mut out);
    assert!(out.is_empty());
    r.release(107, &mut out);
    assert_eq!(out, [106]);
    out.clear();
    // across the wrap of the sequence numbers
    let mut w: Reorder<u16> = Reorder::new(4094, 8);
    take(&mut w, mark(4095, 4094), 4095, &mut out);
    take(&mut w, mark(0, 4094), 0, &mut out);
    take(&mut w, mark(4094, 1), 4094, &mut out);
    assert_eq!(out, [4094, 4095, 0]);
}

#[test]
fn the_reorder_buffer_stays_bounded_and_empties_at_the_end() {
    let mut r: Reorder<u16> = Reorder::new(0, 4);
    let mut out = Vec::new();
    // subframes of one A-MSDU wait together until the last one; NSSN of the first is not trusted
    take(&mut r, mark(2, 0), 20, &mut out);
    take(&mut r, 
        Mark {
            amsdu: true,
            ..mark(1, 3)
        },
        10,
        &mut out,
    );
    assert!(out.is_empty());
    take(&mut r, 
        Mark {
            amsdu: true,
            last_subframe: true,
            ..mark(1, 0)
        },
        11,
        &mut out,
    );
    assert!(out.is_empty());
    take(&mut r, mark(0, 3), 0, &mut out);
    assert_eq!(out, [0, 10, 11, 20]);
    out.clear();
    // a flood on one place: no more than two frames per window place are kept
    for i in 0..20 {
        take(&mut r, mark(5, 3), i, &mut out);
    }
    assert_eq!(r.stored(), 8);
    assert!(r.dropped >= 12);
    // a far NSSN empties everything in at most one pass
    r.flush(&mut out);
    assert_eq!((out.len(), r.stored()), (8, 0));
    // the first frame of a fresh session behind its start goes up (no window yet)
    let mut f: Reorder<u16> = Reorder::new(50, 4);
    out.clear();
    take(&mut f, 
        Mark {
            old_sn: true,
            ..mark(10, 50)
        },
        7,
        &mut out,
    );
    assert_eq!(out, [7]);
}

#[test]
fn received_frames_carry_the_reorder_word_and_a_msdu_marks() {
    let w = rx::Reorder::from_word(0x8000_0000 | 3 << 24 | 0x456 << 12 | 0x123);
    assert_eq!(
        w,
        rx::Reorder {
            baid: 3,
            sn: 0x456,
            nssn: 0x123,
            old_sn: true
        }
    );
    assert_eq!(rx::Reorder::from_word(0x7f00_0000).baid, rx::NO_BAID);
    // a split A-MSDU subframe: the header still says A-MSDU, the body is LLC/SNAP and payload
    let mut h = vec![0x88, 0x02, 0, 0];
    h.extend_from_slice(&OWN);
    h.extend_from_slice(&AP);
    h.extend_from_slice(&AP);
    h.extend_from_slice(&[0, 0, 0x80, 0]);
    let mut b = vec![0xaa, 0xaa, 0x03, 0, 0, 0, 0x08, 0x00];
    b.extend_from_slice(&[0x45; 20]);
    assert_eq!(frame::from_80211(&h, &b, false), None);
    let eth = frame::from_80211(&h, &b, true).unwrap();
    assert_eq!((&eth[0..6], &eth[12..14]), (&OWN[..], &[8u8, 0][..]));
}
