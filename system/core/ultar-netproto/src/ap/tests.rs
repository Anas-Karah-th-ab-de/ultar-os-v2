//! The access point against stations that are played with this crate's own supplicant.

use super::super::frame::Speed;
use super::*;
use crate::ie::{self, Security};
use crate::wpa::eapol::{info, KeyFrame};
use crate::wpa::rsn::{refusal, supplicant_element, supplicant_element_sae};
use crate::wpa::sae::SaeStep;
use crate::wpa::{Sae, Step, Supplicant};

const AP: Mac = [2, 0, 0, 0, 0, 1];
const PHONE: Mac = [2, 0, 0, 0, 0, 0x10];
const PASSWORD: &str = "abcd-efgh-ijkl";

fn network(channel: u8, offer: Offer) -> Network {
    let mut ht = [0u8; 26];
    ht[3] = 0xff;
    Network {
        bssid: AP,
        ssid: b"Ultar".to_vec(),
        channel,
        interval: 100,
        rsn: offer.element(),
        speed: Speed {
            ht: Some(ht),
            vht: Some([0xaa; 12]).filter(|_| channel > 14),
            secondary: i8::from(channel > 14),
            centre: if channel > 14 { 42 } else { 0 },
        },
    }
}

/// Bytes that are not random, but all different.
fn numbers() -> impl FnMut(&mut [u8]) {
    let mut n = 0x2545_f491u32;
    move |b: &mut [u8]| {
        for b in b {
            n ^= n << 13;
            n ^= n >> 17;
            n ^= n << 5;
            *b = (n >> 24) as u8;
        }
    }
}

struct World {
    ap: Host,
    random: Box<dyn FnMut(&mut [u8])>,
    now: u64,
}

fn world(offer: Offer, most: usize) -> World {
    let mut random = Box::new(numbers());
    let rules = Rules {
        offer,
        password: Zeroizing::new(PASSWORD.into()),
        most,
    };
    let (ap, begin) = Host::new(network(6, offer), rules, &mut *random, 0).unwrap();
    assert!(matches!(&begin[0], Act::Group(k) if k.gtk.index == 1));
    assert!(matches!(&begin[1], Act::Frame { frame, .. } if frame[4..10] == EVERYBODY));
    World { ap, random, now: 0 }
}

/// A station's frame to the access point.
fn said(from: Mac, control: u16, body: &[u8]) -> Vec<u8> {
    let mut f = control.to_le_bytes().to_vec();
    f.extend_from_slice(&[0, 0]);
    [&AP[..], &from, &AP]
        .iter()
        .for_each(|a| f.extend_from_slice(a));
    f.extend_from_slice(&[0, 0]);
    f.extend_from_slice(body);
    f
}

fn auth(from: Mac, fields: [u16; 3], more: &[u8]) -> Vec<u8> {
    let mut b: Vec<u8> = fields.iter().flat_map(|v| v.to_le_bytes()).collect();
    b.extend_from_slice(more);
    said(from, 0x00b0, &b)
}

fn assoc(from: Mac, ssid: &[u8], rsn: &[u8]) -> Vec<u8> {
    let mut b = vec![0x11, 0x04, 10, 0, 0, ssid.len() as u8];
    b.extend_from_slice(ssid);
    b.extend_from_slice(&[1, 2, 0x82, 0x0c, 50, 1, 0x6c]);
    b.extend_from_slice(rsn);
    b.extend_from_slice(&[45, 26]);
    b.extend_from_slice(&[7; 26]);
    b.extend_from_slice(&[0xdd, 7, 0x00, 0x50, 0xf2, 2, 0, 1, 0]);
    said(from, 0x0000, &b)
}

/// The one management frame among `acts`: body and whether it goes protected.
fn frame_of(acts: &[Act]) -> (Vec<u8>, bool) {
    let mut frames = acts.iter().filter_map(|a| match a {
        Act::Frame { frame, protected } => Some((frame.clone(), *protected)),
        _ => None,
    });
    let one = frames.next().unwrap();
    assert!(frames.next().is_none(), "{acts:?}");
    one
}

fn le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// Status of an association response.
fn status_of(acts: &[Act]) -> u16 {
    let (f, _) = frame_of(acts);
    assert_eq!(le(&f, 0) & 0xff, 0x10, "an association response");
    le(&f, 26)
}

fn eapol_of(acts: &[Act]) -> (Vec<u8>, bool) {
    let found = acts.iter().find_map(|a| match a {
        Act::Eapol {
            frame, protected, ..
        } => Some((frame.clone(), *protected)),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{acts:?}"))
}

impl World {
    fn heard(&mut self, frame: &[u8]) -> Vec<Act> {
        self.now += 1;
        self.ap.heard(frame, &mut *self.random, self.now)
    }

    fn eapol(&mut self, from: Mac, frame: &[u8]) -> Vec<Act> {
        self.now += 1;
        self.ap.eapol(from, frame, self.now)
    }

    fn poll(&mut self, after: u64) -> Vec<Act> {
        self.now += after;
        self.ap.poll(&mut *self.random, self.now).0
    }

    /// Open authentication and association as WPA2 does it; the acts of the latter.
    fn wpa2(&mut self, from: Mac) -> Vec<Act> {
        let (f, _) = frame_of(&self.heard(&auth(from, [0, 1, 0], &[])));
        assert_eq!((le(&f, 24), le(&f, 26), le(&f, 28)), (0, 2, 0));
        self.heard(&assoc(from, b"Ultar", &supplicant_element()))
    }

    /// The whole way of a station that knows the password; its side of the keys.
    fn joins(&mut self, from: Mac) -> Supplicant {
        let acts = self.wpa2(from);
        let pmk = Pmk::from_passphrase(PASSWORD, b"Ultar").unwrap();
        self.shakes(from, pmk, supplicant_element(), KeyMgmt::Psk, &acts)
    }

    /// The same with WPA3.
    fn joins_sae(&mut self, from: Mac) -> Supplicant {
        let acts = self.sae(from, PASSWORD).expect("accepted");
        let associated = self.heard(&assoc(from, b"Ultar", &supplicant_element_sae()));
        self.shakes(
            from,
            acts,
            supplicant_element_sae(),
            KeyMgmt::Sae,
            &associated,
        )
    }

    /// The SAE exchange; the key of the station's side.
    fn sae(&mut self, from: Mac, password: &str) -> Option<Pmk> {
        let mut b = [0; 64];
        (self.random)(&mut b);
        let mut sta = Sae::new(password.as_bytes(), from, AP, &b).unwrap();
        let (f, _) = frame_of(&self.heard(&auth(from, [3, 1, 0], &sta.commit(None))));
        assert_eq!((le(&f, 24), le(&f, 26), le(&f, 28)), (3, 1, 0));
        let Ok(SaeStep::Send { body, .. }) = sta.receive(1, 0, &f[30..]) else {
            panic!("the access point's commit")
        };
        let (f, _) = frame_of(&self.heard(&auth(from, [3, 2, 0], &body)));
        match sta.receive(2, le(&f, 28), &f[30..]) {
            Ok(SaeStep::Done { pmk, .. }) => Some(pmk),
            _ => None,
        }
    }

    /// The 4-way handshake after `acts`, the answer to the association.
    fn shakes(
        &mut self,
        from: Mac,
        pmk: Pmk,
        rsn: Vec<u8>,
        mgmt: KeyMgmt,
        acts: &[Act],
    ) -> Supplicant {
        assert_eq!(status_of(acts), 0);
        let ap_rsn = self.ap.network().rsn.clone();
        let sta = Supplicant::new(pmk, AP, from, ap_rsn, rsn, [from[5]; 32]);
        let mut sta = sta.with_key_mgmt(mgmt);
        let Ok(Step::Send(m2)) = sta.receive(&eapol_of(acts).0) else {
            panic!("message 1")
        };
        let (m3, protected) = eapol_of(&self.eapol(from, &m2));
        assert!(!protected && !self.ap.open().contains(&from));
        let Ok(Step::Complete { reply, tk, .. }) = sta.receive(&m3) else {
            panic!("message 3")
        };
        let open = self.eapol(from, &reply);
        assert_eq!(open, [Act::Open { station: from, tk }]);
        assert!(self.ap.open().contains(&from));
        sta
    }
}

#[test]
fn the_beacon_says_what_a_scan_reads() {
    let n = network(6, Offer::Mixed);
    let b = n.beacon();
    assert_eq!(
        (le(&b.head, 0), &b.head[4..10], &b.head[16..22]),
        (0x80, &EVERYBODY[..], &AP[..])
    );
    assert_eq!((le(&b.head, 32), le(&b.head, 34) & 0x11), (100, 0x11));
    let ies = [&b.head[36..], &b.tail].concat();
    assert_eq!(ie::ssid(&ies).as_deref(), Some(&b"Ultar"[..]));
    assert_eq!(ie::security(&ies, true), Security::Wpa2Wpa3Personal);
    let ids: Vec<u8> = ie::elements(&ies).map(|(i, _)| i).collect();
    assert_eq!(
        ids,
        [0, 1, 3, 42, 50, 48, 45, 61, 221],
        "in the order of the standard"
    );
    let total: usize = ie::elements(&ies).map(|(_, b)| b.len() + 2).sum();
    assert_eq!(total, ies.len(), "no element is cut");
    // the same to who asks, at 5 GHz with the wide channel
    let n = network(36, Offer::Wpa3);
    let f = n.probe_response(PHONE);
    let ies = &f[36..];
    assert_eq!(
        (&f[4..10], ie::security(ies, true)),
        (&PHONE[..], Security::Wpa3Personal)
    );
    let op = |id| {
        ie::elements(ies)
            .find(|(i, _)| *i == id)
            .unwrap()
            .1
            .to_vec()
    };
    assert_eq!(
        (op(61)[0], op(61)[1], op(192)[..2].to_vec()),
        (36, 5, vec![1, 42])
    );
}

#[test]
fn a_phone_with_the_password_gets_in() {
    for offer in [Offer::Wpa2, Offer::Mixed] {
        let mut w = world(offer, 8);
        let asks = said(PHONE, 0x0040, &[0, 5, b'U', b'l', b't', b'a', b'r']);
        let mut any = said(PHONE, 0x0040, &[0, 0]);
        any[4..10].fill(0xff);
        any[16..22].fill(0xff);
        assert_eq!(w.heard(&asks), w.heard(&any));
        assert!(
            w.heard(&said(PHONE, 0x0040, &[0, 1, b'x'])).is_empty(),
            "another network"
        );
        w.joins(PHONE);
        // …and out again: the keys for all change soon after
        assert_eq!(w.heard(&said(PHONE, 0x00c0, &[3, 0])), [Act::Gone(PHONE)]);
        assert!(w.poll(9_000).is_empty() && w.ap.open().is_empty());
        assert!(matches!(&w.poll(1_001)[..], [Act::Group(k)] if k.gtk.index == 2));
    }
}

#[test]
fn a_station_is_described_as_the_driver_needs_it() {
    let mut w = world(Offer::Mixed, 8);
    let acts = w.wpa2(PHONE);
    let Act::Join(m) = &acts[0] else {
        panic!("room first: {acts:?}")
    };
    assert_eq!(
        (m.mac, m.aid, m.protects, m.wish.qos),
        (PHONE, 1, false, true)
    );
    assert_eq!(
        (m.wish.rates.as_slice(), m.wish.listen),
        (&[0x82, 0x0c, 0x6c][..], 10)
    );
    assert_eq!((m.wish.ht, m.wish.vht), (Some([7; 26]), None));
    let (f, _) = frame_of(&acts);
    assert_eq!(le(&f, 28), 0xc001, "its number");
    assert!(matches!(&acts[2], Act::Eapol { to: PHONE, .. }));
}

#[test]
fn wpa3_gets_in_by_its_exchange_alone() {
    let mut w = world(Offer::Mixed, 8);
    w.joins_sae(PHONE);
    let other: Mac = [2, 0, 0, 0, 0, 0x11];
    assert!(w.sae(other, "falsches Kennwort").is_none());
    let acts = w.heard(&assoc(other, b"Ultar", &supplicant_element_sae()));
    let (f, _) = frame_of(&acts);
    assert_eq!((le(&f, 0), le(&f, 24)), (0xc0, reason::UNAUTHENTICATED));
    // open authentication, then WPA3 without an exchange
    w.heard(&auth(other, [0, 1, 0], &[]));
    let acts = w.heard(&assoc(other, b"Ultar", &supplicant_element_sae()));
    assert_eq!(le(&frame_of(&acts).0, 24), reason::UNAUTHENTICATED);
    // where only WPA3 is offered the open way is closed
    let mut w = world(Offer::Wpa3, 8);
    let (f, _) = frame_of(&w.heard(&auth(PHONE, [0, 1, 0], &[])));
    assert_eq!((le(&f, 26), le(&f, 28)), (2, 13));
    w.joins_sae(PHONE);
}

#[test]
fn another_password_ends_with_the_copies() {
    let mut w = world(Offer::Mixed, 8);
    let acts = w.wpa2(PHONE);
    let pmk = Pmk::from_passphrase("falsches Kennwort", b"Ultar").unwrap();
    let ap_rsn = w.ap.network().rsn.clone();
    let mut sta = Supplicant::new(pmk, AP, PHONE, ap_rsn, supplicant_element(), [9; 32]);
    let Ok(Step::Send(m2)) = sta.receive(&eapol_of(&acts).0) else {
        panic!("message 1")
    };
    assert!(w.eapol(PHONE, &m2).is_empty(), "it is not told");
    for _ in 0..3 {
        assert_eq!(w.poll(1_000).len(), 1, "one more copy");
    }
    let end = w.poll(1_000);
    assert_eq!(le(&frame_of(&end).0, 24), reason::HANDSHAKE);
    assert_eq!(end[1], Act::Gone(PHONE));
    // it asked for something else before: sent away at once
    let mut w = world(Offer::Mixed, 8);
    let acts = w.wpa2(PHONE);
    let pmk = Pmk::from_passphrase(PASSWORD, b"Ultar").unwrap();
    let ap_rsn = w.ap.network().rsn.clone();
    let mut sta = Supplicant::new(pmk, AP, PHONE, ap_rsn, supplicant_element_sae(), [9; 32]);
    let Ok(Step::Send(m2)) = sta.receive(&eapol_of(&acts).0) else {
        panic!("message 1")
    };
    assert_eq!(le(&frame_of(&w.eapol(PHONE, &m2)).0, 24), reason::DIFFERS);
}

#[test]
fn a_forged_frame_throws_nobody_out_who_protects_them() {
    let mut w = world(Offer::Mixed, 8);
    w.joins_sae(PHONE);
    let bye = said(PHONE, 0x00c0, &[3, 0]);
    assert!(w.heard(&bye).is_empty(), "a good-bye without the key");
    // somebody with its address and even the password asks for its place
    assert!(w.sae(PHONE, PASSWORD).is_some());
    let again = assoc(PHONE, b"Ultar", &supplicant_element_sae());
    let acts = w.heard(&again);
    let (query, protected) = match &acts[0] {
        Act::Frame { frame, protected } => (frame.clone(), *protected),
        other => panic!("{other:?}"),
    };
    assert!(protected && query[24..26] == [8, 0]);
    assert_eq!(status_of(&acts[1..]), 30);
    assert_eq!(w.poll(201).len(), 1, "asked again");
    // the station is there: nothing changes
    let answer = [8, 1, query[26], query[27]];
    assert!(
        w.heard(&said(PHONE, 0x00d0, &answer)).is_empty(),
        "not without the key"
    );
    w.heard(&said(PHONE, 0x40d0, &answer));
    assert_eq!(w.poll(2_000), []);
    assert_eq!(w.ap.open(), [PHONE]);
    // it has really started anew: no answer, and its place is free
    assert!(w.sae(PHONE, PASSWORD).is_some());
    w.heard(&again);
    w.now += 1_100;
    let acts = w.heard(&again);
    assert!(
        matches!(&acts[..2], [Act::Gone(PHONE), Act::Join(_)]),
        "{acts:?}"
    );
    // its own good-bye under the key
    w.joins_sae([2, 0, 0, 0, 0, 0x12]);
    let bye = said([2, 0, 0, 0, 0, 0x12], 0x40a0, &[8, 0]);
    assert_eq!(w.heard(&bye), [Act::Gone([2, 0, 0, 0, 0, 0x12])]);
}

#[test]
fn the_keys_for_all_change_when_everybody_has_them() {
    let mut w = world(Offer::Mixed, 8);
    let other: Mac = [2, 0, 0, 0, 0, 0x11];
    let (mut a, mut b) = (w.joins(PHONE), w.joins(other));
    w.now = 3_600_000;
    let acts = w.poll(0);
    let mut first = Vec::new();
    for act in &acts {
        let Act::Eapol {
            to,
            frame,
            protected: true,
        } = act
        else {
            panic!("{act:?}")
        };
        first.push((*to, frame.clone()));
    }
    assert_eq!(first.len(), 2);
    let answer = |sta: &mut Supplicant, frame: &[u8]| match sta.receive(frame) {
        Ok(Step::Rekey { reply, group, .. }) => (reply, group),
        other => panic!("{other:?}"),
    };
    let (reply, key) = answer(&mut a, &first[0].1);
    assert!(w.eapol(PHONE, &reply).is_empty());
    assert!(w.poll(1).is_empty(), "the other one has not answered");
    let (reply, _) = answer(&mut b, &first[1].1);
    w.eapol(other, &reply);
    assert!(matches!(&w.poll(1)[..], [Act::Group(k)] if k.gtk == key));
    // one that does not answer is sent away, and the others go on
    w.now += 3_600_000;
    let acts = w.poll(0);
    let (reply, _) = answer(&mut a, &eapol_of(&acts[..1]).0);
    w.eapol(PHONE, &reply);
    let mut last = Vec::new();
    for _ in 0..5 {
        last.extend(w.poll(1_000));
    }
    assert!(last.contains(&Act::Gone(other)) && matches!(last.last(), Some(Act::Group(_))));
    assert_eq!(w.ap.open(), [PHONE]);
}

/// The keys for all change (somebody left a moment ago) while another station has its message 3 and
/// has not answered yet: it would hear nothing that is for everybody until they change again.
#[test]
fn a_station_that_comes_in_while_the_keys_change_gets_the_new_ones() {
    let mut w = world(Offer::Wpa2, 8);
    let acts = w.wpa2(PHONE);
    let pmk = Pmk::from_passphrase(PASSWORD, b"Ultar").unwrap();
    let rsn = w.ap.network().rsn.clone();
    let mut sta = Supplicant::new(pmk, AP, PHONE, rsn, supplicant_element(), [8; 32]);
    let Ok(Step::Send(m2)) = sta.receive(&eapol_of(&acts).0) else {
        panic!("message 1")
    };
    w.now = 3_599_990;
    let (m3, _) = eapol_of(&w.eapol(PHONE, &m2));
    let Ok(Step::Complete { reply, group, .. }) = sta.receive(&m3) else {
        panic!("message 3")
    };
    let changed = w.poll(20);
    assert!(matches!(&changed[..], [Act::Group(k)] if k.gtk.index != group.index));
    assert!(matches!(&w.eapol(PHONE, &reply)[..], [Act::Open { .. }]));
    let (g1, protected) = eapol_of(&w.poll(100));
    let Ok(Step::Rekey { group: new, .. }) = sta.receive(&g1) else {
        panic!("the new keys")
    };
    assert!(protected && matches!(&changed[..], [Act::Group(k)] if k.gtk == new));
}

#[test]
fn the_number_of_stations_is_bounded_and_who_does_nothing_is_forgotten() {
    let mut w = world(Offer::Wpa2, 2);
    let mac = |n: u8| [2, 0, 0, 0, 1, n];
    w.joins(mac(1));
    w.joins(mac(2));
    assert_eq!(status_of(&w.wpa2(mac(3))), 17);
    // one that is there may come again, under its number
    let acts = w.wpa2(mac(2));
    assert_eq!((status_of(&acts), &acts[0]), (0, &Act::Gone(mac(2))));
    w.ap.gone(mac(1), w.now);
    assert_eq!(status_of(&w.wpa2(mac(3))), 0);
    for n in 10..200 {
        w.heard(&auth(mac(n), [0, 1, 0], &[]));
    }
    assert_eq!(w.ap.guests.len(), KNOWN, "made-up addresses fill no memory");
    w.poll(5_001);
    assert!(w.ap.guests.len() <= 2, "{}", w.ap.guests.len());
}

#[test]
fn what_does_not_fit_is_refused() {
    let mut w = world(Offer::Mixed, 8);
    let (f, _) = frame_of(&w.heard(&assoc(PHONE, b"Ultar", &supplicant_element())));
    assert_eq!((le(&f, 0), le(&f, 24)), (0xc0, reason::UNAUTHENTICATED));
    w.heard(&auth(PHONE, [0, 1, 0], &[]));
    assert_eq!(
        status_of(&w.heard(&assoc(PHONE, b"Andere", &supplicant_element()))),
        1
    );
    assert_eq!(
        status_of(&w.heard(&assoc(PHONE, b"Ultar", &[]))),
        refusal::ELEMENT
    );
    let mut tkip = supplicant_element();
    tkip[7] = 2;
    assert_eq!(
        status_of(&w.heard(&assoc(PHONE, b"Ultar", &tkip))),
        refusal::GROUP
    );
    let (f, _) = frame_of(&w.heard(&auth(PHONE, [1, 1, 0], &[])));
    assert_eq!(le(&f, 28), 13, "shared key (WEP)");
    // data of somebody who is not here; a group or the access point itself as the sender
    assert_eq!(
        le(&frame_of(&w.ap.stray(PHONE)).0, 24),
        reason::UNASSOCIATED
    );
    for from in [AP, EVERYBODY, [1, 0, 0x5e, 0, 0, 1]] {
        assert!(w.heard(&auth(from, [0, 1, 0], &[])).is_empty());
    }
    w.joins(PHONE);
    assert!(w.ap.stray(PHONE).is_empty());
    assert!(w.eapol([9; 6], &[1, 3, 0, 0]).is_empty());
}

#[test]
fn broken_frames_never_panic() {
    let mut w = world(Offer::Mixed, 4);
    let sta = Sae::new(PASSWORD.as_bytes(), PHONE, AP, &[4; 64]).unwrap();
    let good = [
        said(PHONE, 0x0040, &[0, 5, b'U', b'l', b't', b'a', b'r']),
        auth(PHONE, [0, 1, 0], &[]),
        auth(PHONE, [3, 1, 0], &sta.commit(None)),
        assoc(PHONE, b"Ultar", &supplicant_element()),
        said(
            PHONE,
            0x0020,
            b"\x11\x04\x0a\x00\x02\x02\x02\x02\x02\x02\x00\x05Ultar",
        ),
        said(PHONE, 0x00d0, &[8, 0, 1, 2]),
    ];
    let mut seed = 0x9e37_79b9u32;
    for i in 0..4000 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let mut t = good[i % good.len()].clone();
        let at = seed as usize % t.len();
        t[at] = (seed >> 8) as u8;
        t.truncate(at + (seed as usize >> 20) % (t.len() - at + 1));
        w.heard(&t);
        if i % 64 == 0 {
            w.poll(700);
        }
    }
    let mut m2 = KeyFrame::parse(&eapol_of(&w.wpa2([2, 0, 0, 0, 9, 9])).0).unwrap();
    m2.info = info::MIC | info::PAIRWISE | info::VERSION_2;
    assert!(w.eapol([2, 0, 0, 0, 9, 9], &m2.to_bytes()).is_empty());
}
