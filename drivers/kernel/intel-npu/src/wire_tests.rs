use super::*;
use alloc::vec;

fn both(r: Request) {
    let b = encode_request(7, &r);
    assert_eq!(decode_request(&b), Some((7, r)));
    // cut anywhere or one byte too many: refused
    for n in 0..b.len() {
        assert_eq!(decode_request(&b[..n]), None, "cut at {n}");
    }
    let mut more = b.clone();
    more.push(0);
    assert_eq!(decode_request(&more), None);
}

#[test]
fn every_request_crosses_and_nothing_short_or_long_does() {
    both(Request::Facts);
    both(Request::Open);
    both(Request::Close(3));
    both(Request::Map { ssid: 2, kind: Kind::Dma, read_only: true, coherent: false, runs: vec![(0x1000, 1), (0x8_0000_0000, 16)] });
    both(Request::Unmap { ssid: 2, kind: Kind::Shave, va: 0x1_0000_0000, pages: 4 });
    both(Request::Submit { ssid: 1, cmd: 0xdead_b000 });
    both(Request::Done(9));
    both(Request::Generation);
    both(Request::Reset);
    both(Request::Heartbeat);
    both(Request::Text);
}

#[test]
fn a_mapping_must_be_page_runs() {
    let ok = encode_request(1, &Request::Map { ssid: 1, kind: Kind::User, read_only: false, coherent: true, runs: vec![(0x2000, 2)] });
    assert!(decode_request(&ok).is_some());
    // address not on a page, empty run, no run, unknown kind or flag
    for runs in [vec![(0x2001, 1)], vec![(0x2000, 0)], vec![]] {
        let b = encode_request(1, &Request::Map { ssid: 1, kind: Kind::User, read_only: false, coherent: false, runs });
        assert_eq!(decode_request(&b), None);
    }
    let mut bad_kind = ok.clone();
    bad_kind[9] = 3;
    assert_eq!(decode_request(&bad_kind), None);
    let mut bad_flag = ok.clone();
    bad_flag[10] = 4;
    assert_eq!(decode_request(&bad_flag), None);
}

#[test]
fn every_answer_crosses_and_unknown_errors_do_not() {
    let facts = Facts { device_id: 0x7d1d, revision: 4, clock_hz: 1_400_000_000, tile_config: 2, sku: 3, fw_api: vec![0x3_0001, 0x7_0002], user_base: 0x8800_0000, dma_range: true };
    for a in [Answer::Err(Errno::Busy), Answer::Ok, Answer::U32(5), Answer::U64(1 << 40), Answer::Done(None), Answer::Done(Some(0)), Answer::Facts(facts), Answer::Text(String::from("läuft"))] {
        let b = encode_answer(4, &a);
        assert_eq!(decode_answer(&b), Some((4, a.clone())), "{a:?}");
        if !matches!(a, Answer::Text(_) | Answer::Ok) {
            assert_eq!(decode_answer(&b[..b.len() - 1]), None, "{a:?} cut");
        }
    }
    let mut odd = encode_answer(4, &Answer::Err(Errno::Busy));
    odd[5] = 99;
    assert_eq!(decode_answer(&odd), None);
    let mut done = encode_answer(4, &Answer::Done(Some(1)));
    done[5] = 2;
    assert_eq!(decode_answer(&done), None);
}

#[test]
fn runs_become_pages() {
    assert_eq!(pages(&[(0x1000, 2), (0x9000, 1)]), vec![0x1000, 0x2000, 0x9000]);
}
