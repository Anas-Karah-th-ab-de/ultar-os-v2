//! Two cards, each with the access points and the DHCP server of `core_fakes` around it.

use super::*;
use crate::wifi::core::fakes::{ap, rsn_psk, Air, FakeAir, FakeIp, Net, STA};
use crate::wifi::driver::{IpLayer, WifiDriver};
use crate::wifi::saved::Saved;
use std::collections::VecDeque;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use ultar_bus::messages::net::WifiPhase;
use ultar_hal_netlink::nl80211::{Bss, ConnectParams, WifiEvent, WifiInterface};
use ultar_hal_netlink::NetError;
use ultar_netproto::dhcp::Lease;
use zeroize::Zeroizing;

pub const PASS: &str = "correct horse battery";

pub type There = Arc<Mutex<Vec<WifiInterface>>>;

pub fn wlan(n: u32) -> WifiInterface {
    WifiInterface {
        index: 3 + n,
        name: format!("wlan{n}"),
        mac: STA,
    }
}

/// One card: the fake's own (which is always number 3) under the number it is spoken to with.
struct Radio {
    air: FakeAir,
    index: u32,
    there: There,
}

impl WifiDriver for Radio {
    fn interfaces(&mut self) -> Result<Vec<WifiInterface>, NetError> {
        Ok(self.there.lock().unwrap().clone())
    }
    fn trigger_scan(&mut self, i: u32) -> Result<(), NetError> {
        self.trigger_scan_for(i, &[])
    }
    fn trigger_scan_for(&mut self, i: u32, ssids: &[Vec<u8>]) -> Result<(), NetError> {
        self.index = i;
        self.air.trigger_scan_for(3, ssids)
    }
    fn scan_results(&mut self, _: u32) -> Result<Vec<Bss>, NetError> {
        self.air.scan_results(3)
    }
    fn connect(&mut self, i: u32, p: &ConnectParams) -> Result<(), NetError> {
        self.index = i;
        self.air.connect(3, p)
    }
    fn disconnect(&mut self, _: u32) -> Result<(), NetError> {
        self.air.disconnect(3)
    }
    fn send_eapol(&mut self, _: u32, to: [u8; 6], f: &[u8], e: bool) -> Result<(), NetError> {
        self.air.send_eapol(3, to, f, e)
    }
    fn install_key(
        &mut self,
        _: u32,
        peer: Option<[u8; 6]>,
        index: u8,
        key: &[u8],
        rsc: &[u8; 8],
    ) -> Result<(), NetError> {
        self.air.install_key(3, peer, index, key, rsc)
    }
    fn authorize(&mut self, _: u32, peer: [u8; 6]) -> Result<(), NetError> {
        self.air.authorize(3, peer)
    }
    fn signal(&mut self, _: u32, peer: [u8; 6]) -> Result<Option<i8>, NetError> {
        self.air.signal(3, peer)
    }
    fn save_power(&mut self, _: u32, on: bool) -> Result<(), NetError> {
        self.air.save_power(3, on)
    }
    fn follow_country(&mut self, _: u32, on: bool) -> Result<(), NetError> {
        self.air.follow_country(3, on)
    }
    fn next_event(&mut self) -> Result<Option<WifiEvent>, NetError> {
        let i = self.index;
        let at = |e| match e {
            WifiEvent::ScanDone(_) => WifiEvent::ScanDone(i),
            WifiEvent::Connected { bssid, status, .. } => WifiEvent::Connected {
                ifindex: i,
                bssid,
                status,
            },
            WifiEvent::Disconnected { reason, .. } => {
                WifiEvent::Disconnected { ifindex: i, reason }
            }
            WifiEvent::Eapol { from, frame, .. } => WifiEvent::Eapol {
                ifindex: i,
                from,
                frame,
            },
            other => other,
        };
        Ok(self.air.next_event()?.map(at))
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
}

/// The address side, whatever the card is called.
struct Side(FakeIp);

impl IpLayer for Side {
    fn open(&mut self, _: &str) -> Result<(), NetError> {
        self.0.open("wlan0")
    }
    fn close(&mut self) {
        self.0.close();
    }
    fn send(&mut self, to: Ipv4Addr, bytes: &[u8]) -> Result<(), NetError> {
        self.0.send(to, bytes)
    }
    fn recv(&mut self, buf: &mut [u8]) -> Result<Option<usize>, NetError> {
        self.0.recv(buf)
    }
    fn configure(&mut self, name: &str, lease: &Lease) -> Result<(), NetError> {
        self.0.configure(name, lease)
    }
    fn deconfigure(&mut self, name: &str) -> Result<(), NetError> {
        self.0.deconfigure(name)
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
}

pub struct Desk {
    pub cards: Cards,
    pub airs: Vec<Arc<Mutex<Air>>>,
    pub there: There,
    dir: PathBuf,
    pub now: u64,
}

impl Desk {
    /// `n` cards that see `home` (secured) and `cafe` (open); the second hears `cafe` better.
    pub fn new(tag: &str, n: u32) -> Desk {
        let dir = std::env::temp_dir().join(format!("netd-cards-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let there: There = Arc::new(Mutex::new((0..n).map(wlan).collect()));
        let airs: Vec<Arc<Mutex<Air>>> = (0..n).map(|_| Arc::default()).collect();
        for (i, a) in airs.iter().enumerate() {
            let mut a = a.lock().unwrap();
            a.aps
                .push(ap(1, b"home", -4000, Some(PASS), Some(rsn_psk())));
            a.aps
                .push(ap(2, b"cafe", -7000 + 1000 * i as i32, None, None));
        }
        // (the last one can come back)
        let mut left: VecDeque<_> = airs.iter().cloned().chain(airs.last().cloned()).collect();
        let (seen, path) = (there.clone(), dir.join("wifi"));
        let mut make = move || {
            let radio = Radio {
                air: FakeAir(left.pop_front()?),
                index: 0,
                there: seen.clone(),
            };
            let net: Arc<Mutex<Net>> = Arc::default();
            let mut n = 0u8;
            Some(WifiCore::new(
                Some(Box::new(radio)),
                Box::new(Side(FakeIp(net))),
                Saved::load(path.clone()),
                Box::new(move |b| {
                    n = n.wrapping_add(1);
                    b.fill(n);
                    true
                }),
            ))
        };
        let first = make().unwrap();
        Desk {
            cards: Cards::new(first, Some(Box::new(make))),
            airs,
            there,
            dir,
            now: 1_000,
        }
    }

    pub fn run(&mut self, ms: u64) {
        let end = self.now + ms;
        while self.now < end {
            self.cards.tick(self.now);
            self.now += 100;
        }
    }

    fn ask<T: 'static + Send>(&mut self, command: impl FnOnce(Reply<T>) -> Command) -> T {
        let (tx, rx) = channel();
        let reply = Box::new(move |a| tx.send(a).unwrap());
        self.cards.command(command(reply), self.now);
        for _ in 0..400 {
            if let Ok(a) = rx.try_recv() {
                return a;
            }
            self.run(100);
        }
        panic!("no answer");
    }

    pub fn join(&mut self, ssid: &str, pass: Option<&str>) -> JoinOutcome {
        self.ask(|reply| Command::Join {
            ssid: ssid.as_bytes().to_vec(),
            secret: pass.map(|p| Zeroizing::new(p.to_owned())),
            remember: true,
            reply,
        })
    }

    /// `name: network` of every card that is connected.
    pub fn connected(&self) -> Vec<String> {
        let up = |c: &Card| c.link.phase == WifiPhase::Connected;
        let word = |c: Card| format!("{}: {}", c.interface.unwrap(), c.link.ssid.unwrap());
        self.cards
            .status()
            .into_iter()
            .filter(up)
            .map(word)
            .collect()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_second_network_goes_to_the_free_card_and_the_first_stays() {
    let mut d = Desk::new("join", 2);
    assert_eq!(d.join("home", Some(PASS)), JoinOutcome::Connected);
    d.run(2_000);
    assert_eq!(d.connected(), ["wlan0: home"]);
    // saved, joined automatically – but not a second time by the other card
    d.run(400_000);
    assert_eq!(d.connected(), ["wlan0: home"]);
    assert_eq!(d.join("cafe", None), JoinOutcome::Connected);
    d.run(2_000);
    assert_eq!(d.connected(), ["wlan0: home", "wlan1: cafe"]);
    // what one card saved the other knows
    assert_eq!(d.ask(Command::Known), ["cafe", "home"]);
    // joined again: the card that is in it, not the other
    let before = d.airs[1].lock().unwrap().connects;
    assert_eq!(d.join("home", Some(PASS)), JoinOutcome::Connected);
    d.run(2_000);
    assert_eq!(d.connected(), ["wlan0: home", "wlan1: cafe"]);
    assert_eq!(d.airs[1].lock().unwrap().connects, before);
}

#[test]
fn a_scan_asks_every_card_and_names_each_access_point_once() {
    let mut d = Desk::new("scan", 2);
    assert_eq!(d.join("home", Some(PASS)), JoinOutcome::Connected);
    let list = d.ask(Command::Scan).unwrap();
    let names: Vec<_> = list
        .iter()
        .map(|s| (s.ssid.clone(), s.bss.signal_mbm))
        .collect();
    let want = [(b"home".to_vec(), -4000), (b"cafe".to_vec(), -6000)];
    assert_eq!(names, want, "as heard best");
    assert!(list[0].connected && !list[1].connected);
}

#[test]
fn a_network_left_is_not_joined_by_the_other_card() {
    let mut d = Desk::new("leave", 2);
    assert_eq!(d.join("home", Some(PASS)), JoinOutcome::Connected);
    assert_eq!(d.join("cafe", None), JoinOutcome::Connected);
    let leave = |s: &str| {
        let s = s.as_bytes().to_vec();
        |r| Command::Leave(s, r)
    };
    assert_eq!(d.ask(leave("home")), NetOutcome::Done);
    assert_eq!(d.ask(leave("nowhere")), NetOutcome::Failed);
    d.run(400_000);
    assert_eq!(d.connected(), ["wlan1: cafe"]);
    // until the person joins it again
    assert_eq!(d.join("home", None), JoinOutcome::Connected);
    d.run(2_000);
    assert_eq!(d.connected().len(), 2);
    assert_eq!(d.ask(Command::Disconnect), NetOutcome::Done);
    d.run(400_000);
    assert!(d.connected().is_empty(), "every one");
}

#[test]
fn a_card_that_goes_takes_its_connection_along_and_joins_again_when_it_is_back() {
    let mut d = Desk::new("plug", 2);
    assert_eq!(d.join("home", Some(PASS)), JoinOutcome::Connected);
    assert_eq!(d.join("cafe", None), JoinOutcome::Connected);
    d.there.lock().unwrap().truncate(1);
    d.cards.command(Command::Cards, d.now);
    d.run(2_000);
    assert_eq!(
        (d.cards.status().len(), d.connected()),
        (1, vec!["wlan0: home".into()])
    );
    d.there.lock().unwrap().push(wlan(1));
    d.cards.command(Command::Cards, d.now);
    d.run(5_000);
    assert_eq!(d.connected(), ["wlan0: home", "wlan1: cafe"]);
    // without any card one says so
    d.there.lock().unwrap().clear();
    d.cards.command(Command::Cards, d.now);
    let s = d.cards.status();
    assert_eq!((s.len(), s[0].link.phase), (1, WifiPhase::NoDevice));
    assert_eq!(d.ask(Command::Scan).unwrap_err(), NetOutcome::NoDevice);
}

#[test]
fn with_every_card_taken_the_one_that_hears_it_best_changes_over() {
    let mut d = Desk::new("full", 2);
    assert_eq!(d.join("home", Some(PASS)), JoinOutcome::Connected);
    assert_eq!(d.join("cafe", None), JoinOutcome::Connected);
    for (i, a) in d.airs.iter().enumerate() {
        a.lock()
            .unwrap()
            .aps
            .push(ap(3, b"shop", -5000 - 1000 * i as i32, None, None));
    }
    d.ask(Command::Scan).unwrap();
    assert_eq!(d.join("shop", None), JoinOutcome::Connected);
    d.run(2_000);
    let now = d.connected();
    assert!(now.contains(&"wlan0: shop".to_owned()), "{now:?}");
    assert!(d.cards.core(1).present());
}
