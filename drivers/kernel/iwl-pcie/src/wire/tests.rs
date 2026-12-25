use super::*;
use crate::host::Asked;
use alloc::vec;
use ultar_iwl::regulatory::Channel;

fn requests() -> Vec<Request> {
    vec![
        Request::Mac,
        Request::Scan,
        Request::ScanResults,
        Request::Connect { bssid: [1, 2, 3, 4, 5, 6], ssid: b"netz".to_vec(), rsn: Some(vec![48, 20, 1]) },
        Request::Connect { bssid: [1, 2, 3, 4, 5, 6], ssid: Vec::new(), rsn: None },
        Request::Authenticate { bssid: [6; 6], algorithm: 3, transaction: 1, status: 0, body: vec![9; 100] },
        Request::Associate { bssid: [7; 6], ssid: b"x".to_vec(), rsn: None, mfp: true },
        Request::Disconnect { reason: 3 },
        Request::SendEapol { to: [8; 6], encrypt: true, frame: vec![1, 3, 0, 95] },
        Request::InstallKey { group: true, idx: 2, rsc: 0x0102_0304_0506, key: vec![0xaa; 16] },
        Request::Authorize,
        Request::Link,
        Request::Text,
        Request::Guests,
        Request::Wish(Wish { save_power: true, country: false }),
        Request::Wish(Wish { save_power: false, country: true }),
        Request::Rules,
    ]
    .into_iter()
    .chain(orders().into_iter().map(Request::Host))
    .collect()
}

fn orders() -> Vec<Order> {
    let station = Asked {
        mac: [2; 6],
        aid: 7,
        qos: true,
        protects: false,
        rates: vec![0x82, 0x0c],
        ht: Some([5; 26]),
        vht: None,
    };
    let vht = Asked { vht: Some([6; 12]), ht: None, protects: true, ..station.clone() };
    let (head, tail) = (vec![0x80; 60], vec![48, 2, 1, 0]);
    vec![
        Order::Start { channel: 6, interval: 100, dtim: 2, head, tail },
        Order::Stop,
        Order::Frame { frame: vec![0xd0; 28] },
        Order::Station(station),
        Order::Station(vht),
        Order::Key { station: Some([2; 6]), idx: 0, key: [9; 16] },
        Order::Key { station: None, idx: 4, key: [8; 16] },
        Order::Open { station: [2; 6] },
        Order::Gone { station: [2; 6] },
    ]
}

#[test]
fn every_request_reads_back_as_written() {
    for (i, r) in requests().into_iter().enumerate() {
        let b = encode_request(i as u32, &r);
        assert_eq!(decode_request(&b), Some((i as u32, r)));
    }
}

#[test]
fn a_request_with_bytes_left_over_or_cut_short_is_refused() {
    for r in requests() {
        let mut b = encode_request(7, &r);
        b.push(0);
        assert_eq!(decode_request(&b), None, "{r:?} with a byte more");
        b.truncate(b.len() - 2);
        assert_eq!(decode_request(&b), None, "{r:?} a byte short");
    }
    assert_eq!(decode_request(&[0, 0, 0, 0, 99]), None);
    assert_eq!(decode_request(&[0, 0, 0, 0, 15, 4]), None, "a wish nobody knows");
}

fn bss(n: u8) -> Bss {
    Bss { bssid: [n; 6], channel: 36, capability: 0x1411, beacon_interval: 100, ies: vec![0, 4, b'n', b'e', b't', b'z'], signal_dbm: -57 }
}

fn country() -> Rules {
    let one = Channel { number: 1, speaks: true, ..Channel::default() };
    let all = Channel { number: 52, speaks: true, radar: true, indoor: true, wide: true, wider: true };
    let bits = [(1, false, false), (2, true, false), (3, false, true)].map(|(number, indoor, wide)| Channel { number, indoor, wide, ..one });
    Rules { country: *b"DE", source: 5, channels: [&bits[..], &[one, all]].concat() }
}

#[test]
fn every_answer_reads_back_as_written() {
    let answers = [
        Ok(Answer::Done),
        Ok(Answer::Mac([1, 2, 3, 4, 5, 6])),
        Ok(Answer::Bss(Vec::new())),
        Ok(Answer::Bss(vec![bss(1), bss(2), bss(3)])),
        Ok(Answer::Link(None)),
        Ok(Answer::Link(Some(([3; 6], 149, -61)))),
        Ok(Answer::Text(String::from("firmware 107"))),
        Ok(Answer::Guests(vec![
            Seen { mac: [2; 6], idle_ms: 70_000, signal_dbm: -48, open: true },
            Seen { mac: [4; 6], idle_ms: 0, signal_dbm: 0, open: false },
        ])),
        Ok(Answer::Rules(None)),
        Ok(Answer::Rules(Some(country()))),
        Err(String::from("scan busy")),
    ];
    for (i, a) in answers.into_iter().enumerate() {
        let b = encode_answer(i as u32, &a);
        assert_eq!(decode_answer(&b), Some((i as u32, a)));
    }
}

#[test]
fn a_damaged_answer_is_no_answer() {
    let b = encode_answer(1, &Ok(Answer::Bss(vec![bss(1), bss(2)])));
    for cut in 0..b.len() {
        assert_eq!(decode_answer(&b[..cut]), None, "cut at {cut}");
    }
    // a list that claims more entries than it holds
    let mut c = b.clone();
    c[6] = 3;
    assert_eq!(decode_answer(&c), None);
    // the rules of a country, cut short, with a bit nobody knows
    let mut r = encode_answer(1, &Ok(Answer::Rules(Some(country()))));
    for cut in 0..r.len() {
        assert_eq!(decode_answer(&r[..cut]), None, "cut at {cut}");
    }
    *r.last_mut().unwrap() |= 1 << 5;
    assert_eq!(decode_answer(&r), None);
    // a flag that is neither 0 nor 1
    let mut d = encode_answer(1, &Ok(Answer::Link(None)));
    d[6] = 2;
    assert_eq!(decode_answer(&d), None);
}

#[test]
fn every_event_reads_back_as_written() {
    let events = [
        Event::ScanDone,
        Event::Disconnected { reason: 7, by_ap: true },
        Event::Eapol { from: [5; 6], frame: vec![2, 3, 0, 117] },
        Event::AuthFrame { frame: vec![0xb0; 40] },
        Event::Heard { signal_dbm: -71, frame: vec![0x40; 40] },
        Event::Stray { from: [6; 6] },
    ];
    for e in events {
        let b = encode_event(&e);
        assert_eq!(decode_event(&b), Some(e.clone()));
        assert_eq!(decode_event(&b[..b.len() - 1]), None, "{e:?} cut short");
    }
    assert_eq!(decode_event(&[]), None);
    assert_eq!(decode_event(&[9]), None);
}

#[test]
fn without_a_card_the_process_answers_with_an_error_not_a_crash() {
    // the card is one for the whole program: no other test has one meanwhile
    let _one = crate::sim::alone();
    crate::lauf::retire();
    assert_eq!(execute(Request::Mac), Err(String::from("no wifi")));
    assert!(execute(Request::Scan).is_err());
    assert_eq!(execute(Request::ScanResults), Ok(Answer::Bss(Vec::new())));
    assert_eq!(execute(Request::Link), Ok(Answer::Link(None)));
}

#[test]
fn a_long_scan_list_is_cut_to_the_strongest_that_fit_one_record() {
    let mut list = Vec::new();
    for i in 0..200u8 {
        let mut b = bss(i);
        b.ies = vec![0; 1000];
        b.signal_dbm = -(i as i8 % 90) - 10;
        list.push(b);
    }
    let kept = fitting(list);
    let rec = encode_answer(9, &Ok(Answer::Bss(kept.clone())));
    assert!(rec.len() <= MAX_RECORD, "{}", rec.len());
    assert!(kept.len() > 50);
    assert!(kept.windows(2).all(|w| w[0].signal_dbm >= w[1].signal_dbm));
    assert_eq!(decode_answer(&rec).map(|(_, a)| a), Some(Ok(Answer::Bss(kept))));
}
