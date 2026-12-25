//! A Wi-Fi card as an access point (OFFEN-PLAN 8.1, 4.3f): the hotspot's network in the air. Who
//! may come in, the handshakes and the keys are [`ultar_netproto::ap::Host`]'s; here its steps go to
//! the radio, and what the radio hears goes to it. It runs on the Wi-Fi worker's thread.

use std::os::fd::BorrowedFd;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::HotspotBand;
use ultar_hal_netlink::nl80211::host::{Abilities, Band, Beacon, NewGuest, Present};
use ultar_hal_netlink::nl80211::{Nl80211, WifiEvent, WifiInterface};
use ultar_hal_netlink::NetError;
use ultar_netproto::ap::channel::{self, Near};
use ultar_netproto::ap::frame::{Network, Speed};
use ultar_netproto::ap::host::{reason, Act, Host, Member, Rules};
use ultar_netproto::ie;
use ultar_netproto::wpa::rsn::Offer;
use zeroize::Zeroizing;

/// Interval of the beacons (TU), and every which of them announces what is for everybody.
const INTERVAL: u16 = 100;
const DTIM: u8 = 2;
/// Most guests at once.
pub const MOST_GUESTS: usize = 10;
/// How often it is looked who has not been heard for a while, and how long that may be (ms). A
/// sleeping phone says something every minute or so.
const LOOK: u64 = 30_000;
const SILENT: u32 = 300_000;

/// The card looks for networks just now (`EBUSY`).
const EBUSY: i32 = 16;

/// What the person wants of the network.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Plan {
    /// The card.
    pub interface: String,
    /// The network's name.
    pub ssid: String,
    /// Its password.
    pub password: Secret,
    /// Where in the air.
    pub band: HotspotBand,
}

/// Why there is no network.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoHost {
    /// The card cannot be an access point (or its driver does not offer it).
    Unable,
    /// No channel is allowed for it here.
    NoChannel,
    /// The driver refused.
    Refused,
    /// The card is doing something else just now (looking for networks): once more, soon.
    Busy,
    /// The network was there and ended (the card started again, the radio went off).
    Ended,
}

/// The radio as an access point.
pub trait HostDriver: Send {
    /// The card with this name, and what it can.
    fn card(&mut self, name: &str) -> Result<(WifiInterface, Abilities), NetError>;
    /// Begins the network.
    fn begin(&mut self, ifindex: u32, b: &Beacon<'_>) -> Result<(), NetError>;
    /// Ends it: the card is a station's again.
    fn end(&mut self, ifindex: u32) -> Result<(), NetError>;
    /// Sends a management frame.
    fn frame(&mut self, ifindex: u32, freq_mhz: u32, f: &[u8]) -> Result<(), NetError>;
    /// Sends an EAPOL frame.
    fn eapol(&mut self, i: u32, to: [u8; 6], f: &[u8], encrypt: bool) -> Result<(), NetError>;
    /// Makes room for a station.
    fn join(&mut self, ifindex: u32, g: &NewGuest) -> Result<(), NetError>;
    /// It is gone.
    fn gone(&mut self, ifindex: u32, mac: [u8; 6]) -> Result<(), NetError>;
    /// A key: a guest's, or one for everybody that is used at once.
    fn key(&mut self, i: u32, of: Option<[u8; 6]>, index: u8, key: &[u8]) -> Result<(), NetError>;
    /// The guest's data goes through.
    fn open(&mut self, ifindex: u32, mac: [u8; 6]) -> Result<(), NetError>;
    /// The guests as the driver sees them.
    fn guests(&mut self, ifindex: u32) -> Result<Vec<Present>, NetError>;
    /// The next event (no wait).
    fn next_event(&mut self) -> Option<WifiEvent>;
    /// Descriptor to wait on.
    fn fd(&self) -> Option<BorrowedFd<'_>>;
}

impl HostDriver for Nl80211 {
    fn card(&mut self, name: &str) -> Result<(WifiInterface, Abilities), NetError> {
        let mut all = self.interfaces()?.into_iter();
        let card = all.find(|i| i.name == name).ok_or(NetError::NoDevice)?;
        Ok((card, self.abilities()?))
    }
    fn begin(&mut self, ifindex: u32, b: &Beacon<'_>) -> Result<(), NetError> {
        self.set_host(ifindex, true)?;
        self.start_ap(ifindex, b)
    }
    fn end(&mut self, ifindex: u32) -> Result<(), NetError> {
        let stopped = self.stop_ap(ifindex);
        self.set_host(ifindex, false).and(stopped)
    }
    fn frame(&mut self, ifindex: u32, freq_mhz: u32, f: &[u8]) -> Result<(), NetError> {
        self.send_frame(ifindex, freq_mhz, f)
    }
    fn eapol(&mut self, i: u32, to: [u8; 6], f: &[u8], encrypt: bool) -> Result<(), NetError> {
        self.send_eapol(i, to, f, encrypt)
    }
    fn join(&mut self, ifindex: u32, g: &NewGuest) -> Result<(), NetError> {
        self.add_guest(ifindex, g)
    }
    fn gone(&mut self, ifindex: u32, mac: [u8; 6]) -> Result<(), NetError> {
        self.remove_guest(ifindex, mac)
    }
    fn key(&mut self, i: u32, of: Option<[u8; 6]>, index: u8, key: &[u8]) -> Result<(), NetError> {
        self.install_key(i, of, index, key, &[0; 8])?;
        match of {
            Some(_) => Ok(()),
            None => self.use_key(i, index),
        }
    }
    fn open(&mut self, ifindex: u32, mac: [u8; 6]) -> Result<(), NetError> {
        self.authorize(ifindex, mac)
    }
    fn guests(&mut self, ifindex: u32) -> Result<Vec<Present>, NetError> {
        Nl80211::guests(self, ifindex)
    }
    fn next_event(&mut self) -> Option<WifiEvent> {
        Nl80211::next_event(self, None).ok().flatten()
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        Some(Nl80211::fd(self))
    }
}

/// Fresh random bytes.
fn random(b: &mut [u8]) {
    // (without them there is no network: a key anybody can guess is worse than none)
    if getrandom::getrandom(b).is_err() {
        std::process::abort();
    }
}

/// Channel number of a frequency.
fn number(freq_mhz: u32) -> Option<u8> {
    match freq_mhz {
        2484 => Some(14),
        2412..=2472 => u8::try_from((freq_mhz - 2407) / 5).ok(),
        5160..=5885 => u8::try_from((freq_mhz - 5000) / 5).ok(),
        _ => None,
    }
}

fn frequency(channel: u8) -> u32 {
    match channel {
        14 => 2484,
        1..=13 => 2407 + 5 * u32::from(channel),
        _ => 5000 + 5 * u32::from(channel),
    }
}

/// The channels of a band an access point may begin on.
fn free(b: &Band) -> Vec<u8> {
    let open = b.channels.iter().filter(|c| c.free);
    open.filter_map(|c| number(c.freq_mhz)).collect()
}

/// The quietest place at 2.4 GHz, 20 MHz wide: 40 MHz would lie over the neighbours.
fn low(b: &Band, near: &[Near]) -> Option<(u8, Speed)> {
    let speed = Speed {
        ht: b.ht,
        ..Speed::default()
    };
    Some((channel::quietest(&free(b), near)?, speed))
}

/// The four lowest channels of 5 GHz need no watch for weather radar; together they are one of
/// 80 MHz around channel 42.
const LOWEST: [u8; 4] = [36, 40, 44, 48];

/// The widest network the four allow together (MHz).
fn widest(b: &Band) -> u16 {
    let limit = |n: u8| {
        let c = b.channels.iter().find(|c| number(c.freq_mhz) == Some(n));
        c.filter(|c| c.free).map_or(20, |c| c.widest)
    };
    LOWEST.into_iter().map(limit).min().unwrap_or(20)
}

/// The one of them with the fewest others on it, as wide as the card goes and the country allows.
fn high(b: &Band, near: &[Near]) -> Option<(u8, Speed)> {
    let open = free(b);
    let count = |c: &u8| near.iter().filter(|n| n.0 == *c).count();
    let may = LOWEST.into_iter().filter(|c| open.contains(c));
    let c = may.min_by_key(|c| (count(c), *c))?;
    let wide = widest(b) >= 40 && b.ht.is_some_and(|h| h[0] & 2 != 0);
    let vht = b.vht.filter(|_| wide && widest(b) >= 80);
    let speed = Speed {
        ht: b.ht,
        vht,
        secondary: match (wide, c) {
            (false, _) => 0,
            (true, 36 | 44) => 1,
            (true, _) => -1,
        },
        centre: if vht.is_some() { 42 } else { 0 },
    };
    Some((c, speed))
}

/// Where the network lies and how wide: at 2.4 GHz, where every device hears it, or at 5 GHz if the
/// person wants that and it is allowed here.
fn place(a: &Abilities, band: HotspotBand, near: &[Near]) -> Option<(u8, Speed)> {
    let [b24, b5] = &a.bands;
    match band {
        HotspotBand::Ghz5 => high(b5, near),
        HotspotBand::Ghz24 => low(b24, near),
        HotspotBand::Auto => low(b24, near).or_else(|| high(b5, near)),
    }
}

/// The running network.
pub struct Point {
    driver: Box<dyn HostDriver>,
    ifindex: u32,
    plan: Plan,
    host: Host,
    /// When the next step is due (ms), and the next look at the guests.
    due: u64,
    look: u64,
    /// The driver ended it (its card started again, or is gone).
    over: bool,
}

impl Point {
    /// Begins the network of `plan`; `near`: the access points around.
    pub fn begin(
        mut driver: Box<dyn HostDriver>,
        plan: Plan,
        near: &[Near],
        now: u64,
    ) -> Result<Point, NoHost> {
        let (card, can) = driver.card(&plan.interface).map_err(|_| NoHost::Unable)?;
        if !can.host {
            return Err(NoHost::Unable);
        }
        let (channel, speed) = place(&can, plan.band, near).ok_or(NoHost::NoChannel)?;
        // every device of the last fifteen years comes in; one that knows WPA3 uses it
        let offer = Offer::Mixed;
        let network = Network {
            bssid: card.mac,
            ssid: plan.ssid.as_bytes().to_vec(),
            channel,
            interval: INTERVAL,
            rsn: offer.element(),
            speed,
        };
        let rules = Rules {
            offer,
            password: Zeroizing::new(plan.password.expose().to_owned()),
            most: MOST_GUESTS,
        };
        let made = Host::new(network, rules, &mut random, now);
        let (host, acts) = made.map_err(|_| NoHost::Refused)?;
        let mut point = Point {
            driver,
            ifindex: card.index,
            plan,
            host,
            due: now,
            look: now + LOOK,
            over: false,
        };
        let why = match point.announce() {
            Ok(()) if point.act(acts) => return Ok(point),
            Err(NetError::Kernel(EBUSY)) => NoHost::Busy,
            _ => NoHost::Refused,
        };
        let _ = point.driver.end(point.ifindex);
        Err(why)
    }

    /// The beacon goes to the driver, and out from then on.
    fn announce(&mut self) -> Result<(), NetError> {
        let n = self.host.network();
        let beacon = n.beacon();
        let said = Beacon {
            ssid: &n.ssid,
            freq_mhz: frequency(n.channel),
            interval: INTERVAL,
            dtim: DTIM,
            head: &beacon.head,
            tail: &beacon.tail,
        };
        self.driver.begin(self.ifindex, &said)
    }

    /// What it is.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Its channel.
    pub fn channel(&self) -> u8 {
        self.host.network().channel
    }

    /// Whether the driver ended it.
    pub fn over(&self) -> bool {
        self.over
    }

    /// The guests whose data goes through.
    pub fn open(&self) -> Vec<[u8; 6]> {
        self.host.open()
    }

    /// When [`Point::tick`] must run.
    pub fn next_deadline(&self) -> u64 {
        self.due.min(self.look)
    }

    /// Descriptor to wait on.
    pub fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.driver.fd()
    }

    /// The steps of the access point at the driver; whether the keys for everybody are in.
    fn act(&mut self, acts: Vec<Act>) -> bool {
        let (d, i) = (&mut self.driver, self.ifindex);
        let freq = frequency(self.host.network().channel);
        let mut keyed = true;
        for a in acts {
            // (what does not go out is repeated by the access point, or the station asks again)
            let _ = match a {
                Act::Frame { frame, .. } => d.frame(i, freq, &frame),
                Act::Eapol {
                    to,
                    frame,
                    protected,
                } => d.eapol(i, to, &frame, protected),
                Act::Join(m) => d.join(i, &guest(*m)),
                Act::Open { station, tk } => {
                    let put = d.key(i, Some(station), 0, &tk);
                    put.and_then(|()| d.open(i, station))
                }
                Act::Group(k) => {
                    let both = [&k.gtk, &k.igtk];
                    keyed = both.iter().all(|k| d.key(i, None, k.index, &k.key).is_ok());
                    Ok(())
                }
                Act::Gone(mac) => d.gone(i, mac),
            };
        }
        keyed
    }

    fn event(&mut self, e: WifiEvent, now: u64) {
        let mine = self.ifindex;
        let acts = match e {
            WifiEvent::Heard { ifindex, frame } if ifindex == mine => {
                self.host.heard(&frame, &mut random, now)
            }
            WifiEvent::Eapol {
                ifindex,
                from,
                frame,
            } if ifindex == mine => self.host.eapol(from, &frame, now),
            WifiEvent::Stray { ifindex, from } if ifindex == mine => self.host.stray(from),
            WifiEvent::Disconnected { ifindex, .. } if ifindex == mine => {
                self.over = true;
                return;
            }
            _ => return,
        };
        self.act(acts);
        self.due = now;
    }

    /// The events that wait, what is due, and who has not been heard for too long.
    pub fn tick(&mut self, now: u64) {
        for _ in 0..64 {
            let Some(e) = self.driver.next_event() else {
                break;
            };
            self.event(e, now);
        }
        if self.over {
            return;
        }
        if now >= self.due {
            let (acts, due) = self.host.poll(&mut random, now);
            self.due = due;
            self.act(acts);
        }
        if now >= self.look {
            self.look = now + LOOK;
            let there = self.driver.guests(self.ifindex).unwrap_or_default();
            for g in there.iter().filter(|g| g.idle_ms >= SILENT) {
                let acts = self.host.away(g.mac, reason::SILENT, now);
                self.act(acts);
            }
        }
    }

    /// The end: the guests are told, the card is a station's again.
    pub fn end(mut self) {
        let acts = self.host.end();
        self.act(acts);
        let _ = self.driver.end(self.ifindex);
    }
}

/// The station as the driver wants it.
fn guest(m: Member) -> NewGuest {
    NewGuest {
        mac: m.mac,
        aid: m.aid,
        listen: m.wish.listen,
        qos: m.wish.qos,
        protects: m.protects,
        rates: m.wish.rates,
        ht: m.wish.ht,
        vht: m.wish.vht,
    }
}

/// The access points around, from what the cards saw: channel and signal (dBm).
pub fn near(seen: &[super::Seen]) -> Vec<Near> {
    let one = |s: &super::Seen| {
        let named = ie::elements(&s.bss.ies).find(|(i, b)| *i == 3 && !b.is_empty());
        let channel = named
            .map(|(_, b)| b[0])
            .or_else(|| number(s.bss.freq_mhz))?;
        let dbm = (s.bss.signal_mbm / 100).clamp(-100, 0);
        Some((channel, i8::try_from(dbm).unwrap_or(-100)))
    };
    seen.iter().filter_map(one).collect()
}

#[cfg(test)]
#[path = "host_tests.rs"]
pub(super) mod tests;
