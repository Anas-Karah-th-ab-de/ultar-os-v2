//! Ein Zugangspunkt, der die Station vergisst, gegen die nachgebildete Karte (N-165): wann der Treiber fragt, was Antwort,
//! Daten und Schweigen bewirken, und dass eine Verbindung bleibt, solange sie trägt.

use super::*;
use crate::sim::{self, Bad, Card};
use crate::{boot, dev, lauf};
use alloc::vec::Vec;
use std::sync::MutexGuard;
use std::vec;
use ultar_iwl::cmd::notif::SCAN_COMPLETE;
use ultar_iwl::frame::Bss;
use ultar_iwl::Mac;

const AP: Mac = [0x02, 0xaa, 0, 0, 0, 1];
const SERVER: Mac = [0x02, 0xbb, 0, 0, 0, 2];
/// WPA3 verlangt geschützte Verwaltungsrahmen, WPA2 hier nicht.
const WPA3: [u8; 22] = [48, 20, 1, 0, 0, 15, 172, 4, 1, 0, 0, 15, 172, 4, 1, 0, 0, 15, 172, 8, 0xc0, 0];
const WPA2: [u8; 22] = [48, 20, 1, 0, 0, 15, 172, 4, 1, 0, 0, 15, 172, 4, 1, 0, 0, 15, 172, 2, 0, 0];

/// Eine Karte an einem Zugangspunkt, der Port ist offen.
struct Net {
    card: Card,
    me: Mac,
    /// Paketnummer der Daten des Zugangspunkts.
    pn: u64,
    _one: MutexGuard<'static, ()>,
}

impl Drop for Net {
    fn drop(&mut self) {
        lauf::retire();
    }
}

fn up(rsn: &[u8]) -> Net {
    let _one = sim::alone();
    let card = sim::card(Bad::Nothing);
    let (log, t) = boot::start(&sim::ucode(), None);
    let me = dev::install(t.ok_or(log).unwrap()).unwrap();
    let ies = vec![0, 4, b'n', b'e', b't', b'z', 1, 4, 0x82, 0x84, 0x8b, 0x96, 3, 1, 6];
    card.near(AP, &ies);
    let bss = Bss { bssid: AP, channel: 6, capability: 0x11, beacon_interval: 100, ies, signal_dbm: -50 };
    dev::with(|w| w.seen.list = vec![bss]);
    let mut net = Net { card, me, pn: 0, _one };
    net.joins(rsn);
    net
}

impl Net {
    fn joins(&mut self, rsn: &[u8]) {
        dev::connect(AP, b"netz", Some(rsn)).unwrap();
        dev::install_key(false, 0, &[1; 16], 0).unwrap();
        dev::install_key(true, 1, &[2; 16], 0).unwrap();
        dev::authorize().unwrap();
        self.pn = 0;
    }
    fn connected(&self) -> bool {
        dev::with(|w| w.ap.as_ref().is_some_and(|a| a.authorized)).unwrap()
    }
    fn ends(&self) -> Vec<Event> {
        core::iter::from_fn(dev::try_next_event).collect()
    }
    /// Die Zeit vergeht, und die Netzabfrage läuft.
    fn wait(&self, ms: u64) {
        for _ in 0..ms / 10 {
            self.card.later(10);
            dev::poll();
        }
    }
    /// Die Station schickt etwas ins Netz.
    fn sends(&self) {
        let eth = [&SERVER[..], &self.me, &[8, 0], &[7; 40]].concat();
        dev::with(|w| w.send_eth(&eth, true)).unwrap().unwrap();
    }
    /// Der Zugangspunkt schickt Daten an `to`.
    fn brings(&mut self, to: Mac) {
        self.pn += 1;
        let header = [&[0x08, 0x02, 0, 0][..], &to, &AP, &SERVER, &[(self.pn << 4) as u8, 0]].concat();
        self.card.hears(&[&header[..], &[0xaa, 0xaa, 3, 0, 0, 0, 8, 0], &[9; 40]].concat(), Some(self.pn));
        dev::poll();
    }
    /// Jemand schickt eine Abmeldung in seinem Namen, ungeschützt.
    fn leave(&self) {
        self.card.hears(&[&[0xc0, 0, 0, 0][..], &self.me, &AP, &AP, &[0, 0, 7, 0]].concat(), None);
    }
    /// Die Kennungen der Fragen, die seit dem letzten Mal hinausgingen; jede unter dem Schlüssel der Verbindung.
    fn asked(&self) -> Vec<[u8; 2]> {
        let sent = self.card.sent().into_iter().filter(|(_, f)| f[28] == 0xd0 && f[52..54] == [8, 0]);
        let id = |f: Vec<u8>| {
            assert_eq!((f[2] & 2, f[29], &f[32..38]), (0, 0x40, &AP[..]));
            [f[54], f[55]]
        };
        sent.map(|(_, f)| id(f)).collect()
    }
    /// WPA3, und der Zugangspunkt hat gezeigt, dass er antwortet.
    fn proven() -> Net {
        let mut net = up(&WPA3);
        net.brings(net.me);
        net.wait(20);
        assert_eq!(net.asked(), [[1, 0]]);
        net
    }
}

#[test]
fn an_access_point_that_started_anew_without_a_word_is_noticed_within_six_seconds() {
    let mut net = Net::proven();
    // Rede und Antwort: nichts zu fragen
    for _ in 0..30 {
        net.sends();
        net.brings(net.me);
        net.wait(1_000);
    }
    assert_eq!(net.asked(), Vec::<[u8; 2]>::new());

    // Von jetzt an bestätigt sein Funk jeden Rahmen, und niemand liest ihn. Rundrufe helfen nicht.
    net.card.forgets();
    let since = net.card.clock();
    while net.connected() {
        assert!(net.card.clock() < since + 5_500, "still connected");
        net.sends();
        net.brings([0xff; 6]);
        net.wait(250);
        if net.card.clock() < since + SILENT_MS {
            assert_eq!(net.asked(), Vec::<[u8; 2]>::new());
        }
    }
    assert_eq!(net.ends(), [Event::Disconnected { reason: 6, by_ap: true }]);
    assert_eq!(net.asked(), [[2, 0]; 5]);
    assert!(dev::text().contains("access point no longer knows this station"));

    net.joins(&WPA3);
    assert!(net.connected() && net.card.clock() < since + 6_000);
    net.brings(net.me);
    net.wait(20);
    assert!(dev::text().contains("sa query asked 1 answered 1\n"));
    assert_eq!(net.card.wrong(), 0);
}

#[test]
fn who_only_sends_asks_every_ten_seconds_at_most_and_stays() {
    let net = Net::proven();
    let mut asked = Vec::new();
    for _ in 0..600 {
        net.sends();
        net.wait(100);
        asked.extend(net.asked());
    }
    assert_eq!(asked, [[2, 0], [3, 0], [4, 0], [5, 0], [6, 0], [7, 0]]);
    assert!(net.connected());
    assert!(dev::text().contains("sa query asked 7 answered 7\n"));
    // wer nichts mehr schickt, fragt noch einmal und dann nicht wieder
    net.wait(60_000);
    assert_eq!(net.asked(), [[8, 0]]);
}

#[test]
fn an_access_point_that_never_answers_keeps_its_station() {
    let mut net = up(&WPA3);
    net.card.is_mute();
    let mut asked = Vec::new();
    for _ in 0..60 {
        net.brings(net.me);
        net.wait(1_000);
        asked.extend(net.asked());
    }
    // dreimal versucht, je fünf Rahmen
    assert_eq!(asked, [[[1, 0]; 5], [[2, 0]; 5], [[3, 0]; 5]].concat());
    for _ in 0..60 {
        net.sends();
        net.wait(1_000);
    }
    assert_eq!((net.connected(), net.asked()), (true, vec![]));
    assert!(dev::text().contains("access point does not answer an sa query"));
}

#[test]
fn an_unprotected_leave_counts_when_nobody_answers() {
    // gefälscht: er antwortet, die Verbindung bleibt; eine Frage, wie viele auch kommen
    let mut net = Net::proven();
    (0..3).for_each(|_| net.leave());
    net.wait(3_000);
    assert_eq!((net.asked(), net.connected()), (vec![[2, 0]], true));
    // er antwortet nicht, aber seine Daten kommen mit dem Schlüssel dieser Verbindung
    net.card.is_mute();
    net.leave();
    net.wait(300);
    net.brings(net.me);
    net.wait(3_000);
    assert_eq!((net.asked(), net.connected()), (vec![[3, 0]; 2], true));
    // er kennt uns wirklich nicht mehr
    net.card.forgets();
    net.leave();
    net.wait(900);
    assert!(net.connected());
    net.wait(200);
    assert_eq!(net.ends(), [Event::Disconnected { reason: 6, by_ap: true }]);
}

#[test]
fn without_protected_management_frames_nobody_is_asked() {
    let mut net = up(&WPA2);
    net.brings(net.me);
    for _ in 0..60 {
        net.sends();
        net.wait(1_000);
    }
    assert_eq!((net.asked(), net.connected()), (vec![], true));
    assert!(!dev::text().contains("sa query"));
    // dort gilt die Abmeldung, wie sie kommt
    net.leave();
    assert_eq!(net.ends(), [Event::Disconnected { reason: 7, by_ap: true }]);
}

#[test]
fn during_a_search_nobody_is_asked_and_nothing_ends() {
    let net = Net::proven();
    net.card.forgets();
    dev::scan().unwrap();
    net.sends();
    net.wait(8_000);
    assert_eq!((net.asked(), net.connected()), (vec![], true));
    net.card.says(SCAN_COMPLETE, &[0; 16]);
    net.wait(1_100);
    assert_eq!(net.ends(), [Event::ScanDone, Event::Disconnected { reason: 6, by_ap: true }]);
    assert_eq!(net.asked(), [[2, 0]; 5]);
}
