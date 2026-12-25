//! The hotspot's network against this system's own station: the core of `wifi::core` joins what
//! [`Point`] offers, over an air that carries whole 802.11 frames between the two.

use super::*;
use crate::wifi::core::fakes::{Rig, STA};
use crate::wifi::driver::WifiDriver;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::net::JoinOutcome;
use ultar_hal_netlink::nl80211::host::Channel;
use ultar_hal_netlink::nl80211::{Bss, ConnectParams};

const TOWER: [u8; 6] = [2, 0, 0, 0, 0, 1];
const PASSWORD: &str = "abcd-efgh-ijkl";

/// A key as it was set: of whom (`None`: the group), its number, its bytes.
type Key = (Option<[u8; 6]>, u8, Vec<u8>);

/// The air between the two, and what either driver was told.
#[derive(Default)]
pub struct Ether {
    phone: VecDeque<WifiEvent>,
    pub tower: VecDeque<WifiEvent>,
    /// What a scan finds.
    beacon: Option<Bss>,
    /// What the phone joins with while it authenticates.
    wants: Option<ConnectParams>,
    /// The phone's driver cannot do WPA3.
    old_phone: bool,
    phone_keys: Vec<Key>,
    tower_keys: Vec<Key>,
    phone_open: bool,
    tower_open: Vec<[u8; 6]>,
    guests: Vec<NewGuest>,
    idle: u32,
    pub unable: bool,
    refuses: bool,
    pub hosting: bool,
}

pub type Air = Arc<Mutex<Ether>>;

/// A frame from the phone.
fn said(control: u16, body: &[u8]) -> WifiEvent {
    let mut frame = control.to_le_bytes().to_vec();
    frame.extend_from_slice(&[0, 0]);
    [TOWER, STA, TOWER]
        .iter()
        .for_each(|a| frame.extend_from_slice(a));
    frame.extend_from_slice(&[0, 0]);
    frame.extend_from_slice(body);
    WifiEvent::Heard { ifindex: 7, frame }
}

fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

impl Ether {
    fn ask_in(&mut self) {
        let p = self.wants.clone().unwrap();
        let mut b = vec![0x11, 0x04, 10, 0, 0, p.ssid.len() as u8];
        b.extend_from_slice(&p.ssid);
        b.extend_from_slice(&[1, 4, 0x82, 0x84, 0x0c, 0x18, 50, 1, 0x6c]);
        b.extend(p.rsn.unwrap_or_default());
        b.extend_from_slice(&[0xdd, 7, 0x00, 0x50, 0xf2, 2, 0, 1, 0]);
        self.tower.push_back(said(0x0000, &b));
    }

    /// A management frame of the access point arrives at the phone's driver.
    fn reaches_phone(&mut self, f: &[u8]) {
        if f[4..10] != STA && f[4..10] != [0xff; 6] {
            return;
        }
        let ifindex = 3;
        match word(f, 0) & 0xfc {
            0xb0 if word(f, 24) == 0 => {
                assert_eq!((word(f, 26), word(f, 28)), (2, 0));
                self.ask_in();
            }
            0xb0 => self.phone.push_back(WifiEvent::AuthFrame {
                ifindex,
                frame: f.to_vec(),
            }),
            0x10 => self.phone.push_back(WifiEvent::Connected {
                ifindex,
                bssid: Some(TOWER),
                status: word(f, 26),
            }),
            0xc0 => self.phone.push_back(WifiEvent::Disconnected {
                ifindex,
                reason: word(f, 24),
            }),
            _ => {}
        }
    }

    fn key(keys: &[Key], of: Option<[u8; 6]>, i: u8) -> Vec<u8> {
        let mut found = keys.iter().rev().filter(|k| k.0 == of && k.1 == i);
        found.next().map(|k| k.2.clone()).unwrap_or_default()
    }

    /// Both sides have the same keys, and let data through.
    fn is_whole(&self) -> bool {
        let pair = Self::key(&self.phone_keys, Some(TOWER), 0);
        let same = |i| {
            let k = Self::key(&self.tower_keys, None, i);
            k.len() == 16 && k == Self::key(&self.phone_keys, None, i)
        };
        pair.len() == 16
            && pair == Self::key(&self.tower_keys, Some(STA), 0)
            && (same(1) || same(2))
            && self.phone_open
            && self.tower_open == [STA]
    }
}

struct Phone(Air);

impl WifiDriver for Phone {
    fn interfaces(&mut self) -> Result<Vec<WifiInterface>, NetError> {
        Ok(vec![WifiInterface {
            index: 3,
            name: "wlan0".into(),
            mac: STA,
        }])
    }
    fn trigger_scan(&mut self, _: u32) -> Result<(), NetError> {
        self.0
            .lock()
            .unwrap()
            .phone
            .push_back(WifiEvent::ScanDone(3));
        Ok(())
    }
    fn scan_results(&mut self, _: u32) -> Result<Vec<Bss>, NetError> {
        Ok(self.0.lock().unwrap().beacon.clone().into_iter().collect())
    }
    fn connect(&mut self, _: u32, p: &ConnectParams) -> Result<(), NetError> {
        let mut e = self.0.lock().unwrap();
        e.wants = Some(p.clone());
        e.tower.push_back(said(0x00b0, &[0, 0, 1, 0, 0, 0]));
        Ok(())
    }
    fn authenticate(&mut self, _: u32, _: &Bss, _: &[u8], data: &[u8]) -> Result<(), NetError> {
        let mut e = self.0.lock().unwrap();
        if e.old_phone {
            return Err(NetError::Unavailable);
        }
        e.tower.push_back(said(0x00b0, &[&[3, 0], data].concat()));
        Ok(())
    }
    fn associate(&mut self, _: u32, p: &ConnectParams) -> Result<(), NetError> {
        let mut e = self.0.lock().unwrap();
        e.wants = Some(p.clone());
        e.ask_in();
        Ok(())
    }
    fn disconnect(&mut self, _: u32) -> Result<(), NetError> {
        let mut e = self.0.lock().unwrap();
        let protected = if e.phone_open { 0x4000 } else { 0 };
        e.tower.push_back(said(0x00c0 | protected, &[3, 0]));
        Ok(())
    }
    fn send_eapol(&mut self, _: u32, to: [u8; 6], f: &[u8], _: bool) -> Result<(), NetError> {
        assert_eq!(to, TOWER);
        self.0.lock().unwrap().tower.push_back(WifiEvent::Eapol {
            ifindex: 7,
            from: STA,
            frame: f.to_vec(),
        });
        Ok(())
    }
    fn install_key(
        &mut self,
        _: u32,
        peer: Option<[u8; 6]>,
        index: u8,
        key: &[u8],
        _: &[u8; 8],
    ) -> Result<(), NetError> {
        self.0
            .lock()
            .unwrap()
            .phone_keys
            .push((peer, index, key.to_vec()));
        Ok(())
    }
    fn authorize(&mut self, _: u32, _: [u8; 6]) -> Result<(), NetError> {
        self.0.lock().unwrap().phone_open = true;
        Ok(())
    }
    fn signal(&mut self, _: u32, _: [u8; 6]) -> Result<Option<i8>, NetError> {
        Ok(Some(-40))
    }
    fn next_event(&mut self) -> Result<Option<WifiEvent>, NetError> {
        Ok(self.0.lock().unwrap().phone.pop_front())
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
}

fn band(channels: &[u8], free: &[u8]) -> Band {
    let mut ht = [0; 26];
    (ht[0], ht[3]) = (0x6f, 0xff);
    let one = |c: &u8| Channel {
        freq_mhz: frequency(*c),
        free: free.contains(c),
        widest: 80,
    };
    Band {
        channels: channels.iter().map(one).collect(),
        ht: Some(ht),
        vht: (channels[0] > 14).then_some([0xaa; 12]),
    }
}

pub struct Tower(pub Air);

impl HostDriver for Tower {
    fn card(&mut self, name: &str) -> Result<(WifiInterface, Abilities), NetError> {
        let card = WifiInterface {
            index: 7,
            name: name.into(),
            mac: TOWER,
        };
        let low: Vec<u8> = (1..=13).collect();
        let can = Abilities {
            host: !self.0.lock().unwrap().unable,
            bands: [band(&low, &low[..11]), band(&[36, 40, 44, 48], &[])],
        };
        Ok((card, can))
    }
    fn begin(&mut self, _: u32, b: &Beacon<'_>) -> Result<(), NetError> {
        let mut e = self.0.lock().unwrap();
        if e.refuses {
            return Err(NetError::Kernel(5));
        }
        e.hosting = true;
        e.beacon = Some(Bss {
            bssid: TOWER,
            freq_mhz: b.freq_mhz,
            signal_mbm: -4000,
            capability: word(b.head, 34),
            ies: [&b.head[36..], b.tail].concat(),
        });
        Ok(())
    }
    fn end(&mut self, _: u32) -> Result<(), NetError> {
        let mut e = self.0.lock().unwrap();
        (e.hosting, e.beacon) = (false, None);
        Ok(())
    }
    fn frame(&mut self, _: u32, _: u32, f: &[u8]) -> Result<(), NetError> {
        self.0.lock().unwrap().reaches_phone(f);
        Ok(())
    }
    fn eapol(&mut self, _: u32, to: [u8; 6], f: &[u8], _: bool) -> Result<(), NetError> {
        assert_eq!(to, STA);
        self.0.lock().unwrap().phone.push_back(WifiEvent::Eapol {
            ifindex: 3,
            from: TOWER,
            frame: f.to_vec(),
        });
        Ok(())
    }
    fn join(&mut self, _: u32, g: &NewGuest) -> Result<(), NetError> {
        self.0.lock().unwrap().guests.push(g.clone());
        Ok(())
    }
    fn gone(&mut self, _: u32, mac: [u8; 6]) -> Result<(), NetError> {
        let mut e = self.0.lock().unwrap();
        e.guests.retain(|g| g.mac != mac);
        e.tower_open.retain(|m| *m != mac);
        Ok(())
    }
    fn key(&mut self, _: u32, of: Option<[u8; 6]>, i: u8, key: &[u8]) -> Result<(), NetError> {
        self.0
            .lock()
            .unwrap()
            .tower_keys
            .push((of, i, key.to_vec()));
        Ok(())
    }
    fn open(&mut self, _: u32, mac: [u8; 6]) -> Result<(), NetError> {
        self.0.lock().unwrap().tower_open.push(mac);
        Ok(())
    }
    fn guests(&mut self, _: u32) -> Result<Vec<Present>, NetError> {
        let e = self.0.lock().unwrap();
        let one = |g: &NewGuest| Present {
            mac: g.mac,
            idle_ms: e.idle,
        };
        Ok(e.guests.iter().map(one).collect())
    }
    fn next_event(&mut self) -> Option<WifiEvent> {
        self.0.lock().unwrap().tower.pop_front()
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
}

fn plan() -> Plan {
    Plan {
        interface: "wlan1".into(),
        ssid: "Ultar von Anna".into(),
        password: Secret::new(PASSWORD.into()),
        band: HotspotBand::Auto,
    }
}

/// A network and a phone that looks for one.
fn both(tag: &str, air: &Air) -> (Point, Rig) {
    let point = Point::begin(Box::new(Tower(air.clone())), plan(), &[(1, -40)], 1_000).unwrap();
    let mut phone = Rig::new(tag);
    phone.core.driver = Some(Box::new(Phone(air.clone())));
    (point, phone)
}

/// The phone joins with `password`, while both sides go on.
fn join(point: &mut Point, phone: &mut Rig, password: &str) -> Option<JoinOutcome> {
    let (tx, rx) = std::sync::mpsc::channel();
    let command = crate::wifi::Command::Join {
        ssid: b"Ultar von Anna".to_vec(),
        secret: Some(Zeroizing::new(password.into())),
        remember: false,
        reply: Box::new(move |o| _ = tx.send(o)),
    };
    phone.core.command(command, phone.now);
    for _ in 0..300 {
        phone.run(100);
        point.tick(phone.now);
        if let Ok(o) = rx.try_recv() {
            return Some(o);
        }
        // (the address side is not what this is about)
        if phone.air_is_open() {
            return None;
        }
    }
    panic!("no answer");
}

impl Rig {
    fn air_is_open(&self) -> bool {
        use ultar_bus::messages::net::WifiPhase;
        matches!(
            self.core.status().phase,
            WifiPhase::ObtainingAddress | WifiPhase::Connected
        )
    }
}

#[test]
fn a_phone_of_today_comes_in_with_wpa3() {
    let air = Air::default();
    let (mut point, mut phone) = both("host-sae", &air);
    // channel 1 is loud: the next that does not overlap it
    assert_eq!((point.channel(), point.open().len()), (6, 0));
    join(&mut point, &mut phone, PASSWORD);
    point.tick(phone.now);
    {
        let e = air.lock().unwrap();
        assert!(e.is_whole(), "{:?} {:?}", e.phone_keys, e.tower_keys);
        // with protected management frames, whose key it got as well
        let g = &e.guests[0];
        assert!(g.protects && g.qos && g.aid == 1);
        assert_eq!(g.rates, [0x82, 0x84, 0x0c, 0x18, 0x6c]);
        assert_eq!(
            Ether::key(&e.phone_keys, None, 4),
            Ether::key(&e.tower_keys, None, 4)
        );
    }
    assert_eq!(point.open(), [STA]);

    // the network ends: it is told
    point.end();
    phone.run(500);
    assert!(!phone.air_is_open());
    assert!(!air.lock().unwrap().hosting);
}

#[test]
fn an_older_one_with_wpa2_and_when_it_leaves_its_place_is_free() {
    let air = Air::default();
    air.lock().unwrap().old_phone = true;
    let (mut point, mut phone) = both("host-psk", &air);
    join(&mut point, &mut phone, PASSWORD);
    point.tick(phone.now);
    assert!(air.lock().unwrap().is_whole());
    assert!(!air.lock().unwrap().guests[0].protects);
    let quiet = Box::new(|_| {});
    phone
        .core
        .command(crate::wifi::Command::Disconnect(quiet), phone.now);
    phone.run(200);
    point.tick(phone.now);
    let e = air.lock().unwrap();
    assert_eq!(
        (point.open().len(), e.guests.len(), e.tower_open.len()),
        (0, 0, 0)
    );
}

#[test]
fn another_password_does_not_come_in() {
    for old in [false, true] {
        let air = Air::default();
        air.lock().unwrap().old_phone = old;
        let (mut point, mut phone) = both(if old { "host-no2" } else { "host-no3" }, &air);
        let said = join(&mut point, &mut phone, "something-else");
        assert_eq!(said, Some(JoinOutcome::WrongPassword));
        for _ in 0..100 {
            phone.run(100);
            point.tick(phone.now);
        }
        let e = air.lock().unwrap();
        assert!(e.tower_open.is_empty() && !e.phone_open, "old: {old}");
        assert!(
            e.guests.is_empty(),
            "nobody waits for the rest of the handshake for ever"
        );
    }
}

#[test]
fn a_guest_that_went_without_a_word_is_let_go() {
    let air = Air::default();
    let (mut point, mut phone) = both("host-silent", &air);
    join(&mut point, &mut phone, PASSWORD);
    point.tick(phone.now);
    air.lock().unwrap().idle = 299_000;
    point.tick(phone.now + LOOK);
    assert_eq!(point.open(), [STA], "a phone may sleep");
    air.lock().unwrap().idle = 301_000;
    point.tick(phone.now + 2 * LOOK);
    assert!(point.open().is_empty() && air.lock().unwrap().guests.is_empty());
}

#[test]
fn no_network_where_the_card_or_the_country_says_no() {
    let begin = |air: &Air, band| {
        let plan = Plan { band, ..plan() };
        Point::begin(Box::new(Tower(air.clone())), plan, &[], 0).map(|p| p.channel())
    };
    let air = Air::default();
    assert_eq!(begin(&air, HotspotBand::Auto), Ok(1));
    assert_eq!(begin(&air, HotspotBand::Ghz5), Err(NoHost::NoChannel));
    air.lock().unwrap().unable = true;
    assert_eq!(begin(&air, HotspotBand::Auto), Err(NoHost::Unable));
    let air = Air::default();
    air.lock().unwrap().refuses = true;
    assert_eq!(begin(&air, HotspotBand::Auto), Err(NoHost::Refused));
    assert!(
        !air.lock().unwrap().hosting,
        "the card is a station's again"
    );
}

#[test]
fn where_the_network_lies() {
    let low: Vec<u8> = (1..=13).collect();
    let all = Abilities {
        host: true,
        bands: [band(&low, &low[..11]), band(&[36, 40, 44, 48, 52], &LOWEST)],
    };
    let at = |band, near: &[Near]| {
        let (c, s) = place(&all, band, near).unwrap();
        (c, s.secondary, s.centre, s.vht.is_some())
    };
    // 2.4 GHz unless the person wants something else, and never 40 MHz wide
    assert_eq!(at(HotspotBand::Auto, &[]), (1, 0, 0, false));
    assert_eq!(
        at(HotspotBand::Ghz24, &[(1, -30), (11, -40)]),
        (6, 0, 0, false)
    );
    // 5 GHz: 80 MHz around channel 42, on the one with the fewest others
    assert_eq!(at(HotspotBand::Ghz5, &[]), (36, 1, 42, true));
    assert_eq!(at(HotspotBand::Ghz5, &[(36, -60)]), (40, -1, 42, true));
    // one of the four is not allowed: 20 MHz
    let mut less = all.clone();
    less.bands[1].channels[0].free = false;
    let (c, s) = place(&less, HotspotBand::Ghz5, &[]).unwrap();
    assert_eq!((c, s.secondary, s.centre, s.vht), (40, 0, 0, None));
    // free, but not so wide in this country: what the narrowest of them allows
    for (mhz, want) in [(40, (36, 1, 0, None)), (20, (36, 0, 0, None))] {
        let mut less = all.clone();
        less.bands[1].channels[2].widest = mhz;
        let (c, s) = place(&less, HotspotBand::Ghz5, &[]).unwrap();
        assert_eq!((c, s.secondary, s.centre, s.vht), want, "{mhz} MHz");
    }
    for c in [1, 13, 14, 36, 165] {
        assert_eq!(number(frequency(c)), Some(c));
    }
    assert_eq!((number(2400), number(6000)), (None, None));
}
