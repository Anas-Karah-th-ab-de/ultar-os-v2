//! nl80211 for a card that is an access point: the beacon, the frames and the guests are named
//! here, who may come in is decided by the caller (`ultar_netproto::ap::Host`), as `hostapd` does
//! it. The kernel sends the beacons, keeps what is for a sleeping guest and moves the data.

use super::{attr, cmd as common, Nl80211, ETH_P_PAE};
use crate::attr::{attrs, find, get_mac, get_u16, get_u32, F_DUMP, F_REQUEST};
use crate::genl::split;
use crate::socket::CHANGE;
use crate::NetError;

/// Commands.
pub(super) mod cmd {
    pub const GET_WIPHY: u8 = 1;
    pub const SET_INTERFACE: u8 = 6;
    pub const SET_KEY: u8 = 10;
    pub const START_AP: u8 = 15;
    pub const STOP_AP: u8 = 16;
    pub const NEW_STATION: u8 = 19;
    pub const DEL_STATION: u8 = 20;
    pub const REGISTER_FRAME: u8 = 58;
    pub const FRAME: u8 = 59;
    pub const UNEXPECTED_FRAME: u8 = 83;
}

/// Attributes.
pub(super) mod own {
    pub const BEACON_INTERVAL: u16 = 12;
    pub const DTIM_PERIOD: u16 = 13;
    pub const BEACON_HEAD: u16 = 14;
    pub const BEACON_TAIL: u16 = 15;
    pub const STA_AID: u16 = 16;
    pub const STA_LISTEN_INTERVAL: u16 = 18;
    pub const STA_SUPPORTED_RATES: u16 = 19;
    pub const WIPHY_BANDS: u16 = 22;
    pub const HT_CAPABILITY: u16 = 31;
    pub const SUPPORTED_IFTYPES: u16 = 32;
    pub const KEY_DEFAULT: u16 = 11;
    pub const KEY_DEFAULT_MGMT: u16 = 40;
    pub const FRAME_MATCH: u16 = 91;
    pub const FRAME_TYPE: u16 = 101;
    pub const HIDDEN_SSID: u16 = 126;
    pub const VHT_CAPABILITY: u16 = 157;
    pub const SPLIT_WIPHY_DUMP: u16 = 174;
}

const IFTYPE_STATION: u32 = 2;
const IFTYPE_AP: u32 = 3;
/// Station flags.
const WME: u32 = 1 << 3;
const MFP: u32 = 1 << 4;
const AUTHENTICATED: u32 = 1 << 5;
const ASSOCIATED: u32 = 1 << 7;
const STA_INFO_INACTIVE_TIME: u16 = 1;
/// The management frames of stations the caller wants to hear: association, reassociation, probe,
/// leaving, authentication, good-bye, action.
const HEARD: [u16; 7] = [0x00, 0x20, 0x40, 0xa0, 0xb0, 0xc0, 0xd0];

/// The network as the kernel sends it.
#[derive(Clone, Copy, Debug)]
pub struct Beacon<'a> {
    /// The network's name.
    pub ssid: &'a [u8],
    /// Frequency of its channel (MHz).
    pub freq_mhz: u32,
    /// Interval of the beacons (TU), and every which of them announces data for everybody.
    pub interval: u16,
    /// See `interval`.
    pub dtim: u8,
    /// The frame up to the traffic map, and what comes after it.
    pub head: &'a [u8],
    /// See `head`.
    pub tail: &'a [u8],
}

/// A station that has associated.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NewGuest {
    /// Its address.
    pub mac: [u8; 6],
    /// Its number in the traffic map.
    pub aid: u16,
    /// How many beacons it may sleep through.
    pub listen: u16,
    /// It knows the four kinds of traffic (WMM).
    pub qos: bool,
    /// Its management frames are protected.
    pub protects: bool,
    /// The rates it knows (half Mbit/s).
    pub rates: Vec<u8>,
    /// Bodies of its HT and VHT Capabilities elements.
    pub ht: Option<[u8; 26]>,
    /// See `ht`.
    pub vht: Option<[u8; 12]>,
}

/// A channel of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    /// Frequency (MHz).
    pub freq_mhz: u32,
    /// The card may begin to send there: an access point is allowed.
    pub free: bool,
    /// The widest network a channel may be part of (MHz: 20, 40 or 80).
    pub widest: u16,
}

/// One band of a card.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Band {
    /// Its channels.
    pub channels: Vec<Channel>,
    /// What the card does of 802.11n and 802.11ac there: bodies of the two elements.
    pub ht: Option<[u8; 26]>,
    /// See `ht`.
    pub vht: Option<[u8; 12]>,
}

/// What a card can.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Abilities {
    /// It can be an access point.
    pub host: bool,
    /// 2.4 GHz, 5 GHz.
    pub bands: [Band; 2],
}

/// A guest as the kernel sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Present {
    /// Its address.
    pub mac: [u8; 6],
    /// How long nothing came from it (ms).
    pub idle_ms: u32,
}

fn flags(set: u32) -> [u8; 8] {
    let mut f = [0; 8];
    f[..4].copy_from_slice(&set.to_ne_bytes());
    f[4..].copy_from_slice(&set.to_ne_bytes());
    f
}

impl Nl80211 {
    /// What the cards can (of several: the first that can be an access point).
    pub fn abilities(&mut self) -> Result<Abilities, NetError> {
        let ask = self
            .msg(cmd::GET_WIPHY, F_REQUEST | F_DUMP)
            .flag(own::SPLIT_WIPHY_DUMP);
        let mut found = Abilities::default();
        for part in self.socket.request(ask)? {
            abilities_part(&mut found, &part);
        }
        Ok(found)
    }

    /// Makes the interface that of an access point, or of a station again.
    pub fn set_host(&mut self, ifindex: u32, host: bool) -> Result<(), NetError> {
        let kind = if host { IFTYPE_AP } else { IFTYPE_STATION };
        let m = self
            .msg(cmd::SET_INTERFACE, CHANGE)
            .u32(attr::IFINDEX, ifindex);
        self.socket.change(m.u32(attr::IFTYPE, kind))
    }

    /// Begins the network; from now on this socket hears the frames of the stations.
    pub fn start_ap(&mut self, ifindex: u32, b: &Beacon<'_>) -> Result<(), NetError> {
        for kind in HEARD {
            let m = self
                .msg(cmd::REGISTER_FRAME, CHANGE)
                .u32(attr::IFINDEX, ifindex);
            self.socket
                .change(m.u16(own::FRAME_TYPE, kind).attr(own::FRAME_MATCH, &[]))?;
        }
        let m = self
            .msg(cmd::START_AP, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::SSID, b.ssid)
            .u32(attr::WIPHY_FREQ, b.freq_mhz)
            .u32(own::BEACON_INTERVAL, u32::from(b.interval))
            .u32(own::DTIM_PERIOD, u32::from(b.dtim))
            .attr(own::BEACON_HEAD, b.head)
            .attr(own::BEACON_TAIL, b.tail)
            .u32(own::HIDDEN_SSID, 0)
            .u32(attr::AUTH_TYPE, 0)
            .flag(attr::PRIVACY)
            .flag(attr::SOCKET_OWNER)
            .flag(attr::CONTROL_PORT)
            .u16(attr::CONTROL_PORT_ETHERTYPE, ETH_P_PAE)
            .flag(attr::CONTROL_PORT_OVER_NL80211);
        self.socket.change(m)
    }

    /// Ends it.
    pub fn stop_ap(&mut self, ifindex: u32) -> Result<(), NetError> {
        let m = self.msg(cmd::STOP_AP, CHANGE).u32(attr::IFINDEX, ifindex);
        self.socket.change(m)
    }

    /// Sends a management frame of the access point (whole, from the frame control on). What counts
    /// only under a guest's key goes under it.
    pub fn send_frame(&mut self, ifindex: u32, freq_mhz: u32, f: &[u8]) -> Result<(), NetError> {
        let m = self
            .msg(cmd::FRAME, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .u32(attr::WIPHY_FREQ, freq_mhz)
            .attr(attr::FRAME, f);
        self.socket.change(m)
    }

    /// Makes room for a station; its data does not go through yet.
    pub fn add_guest(&mut self, ifindex: u32, g: &NewGuest) -> Result<(), NetError> {
        let set = AUTHENTICATED
            | ASSOCIATED
            | if g.qos { WME } else { 0 }
            | if g.protects { MFP } else { 0 };
        let mut m = self
            .msg(cmd::NEW_STATION, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::MAC, &g.mac)
            .u16(own::STA_AID, g.aid)
            .u16(own::STA_LISTEN_INTERVAL, g.listen)
            .attr(own::STA_SUPPORTED_RATES, &g.rates)
            .attr(attr::STA_FLAGS2, &flags(set));
        if let Some(ht) = &g.ht {
            m = m.attr(own::HT_CAPABILITY, ht);
        }
        if let Some(vht) = &g.vht {
            m = m.attr(own::VHT_CAPABILITY, vht);
        }
        self.socket.change(m)
    }

    /// The station is gone: its room and its key, too.
    pub fn remove_guest(&mut self, ifindex: u32, mac: [u8; 6]) -> Result<(), NetError> {
        let m = self
            .msg(cmd::DEL_STATION, CHANGE)
            .u32(attr::IFINDEX, ifindex);
        self.socket.change(m.attr(attr::MAC, &mac))
    }

    /// The key at `index` for everybody is the one to send with from now on.
    pub fn use_key(&mut self, ifindex: u32, index: u8) -> Result<(), NetError> {
        let which = if index >= 4 {
            own::KEY_DEFAULT_MGMT
        } else {
            own::KEY_DEFAULT
        };
        let m = self.msg(cmd::SET_KEY, CHANGE).u32(attr::IFINDEX, ifindex);
        self.socket.change(m.u8(attr::KEY_IDX, index).flag(which))
    }

    /// The guests.
    pub fn guests(&mut self, ifindex: u32) -> Result<Vec<Present>, NetError> {
        let m = self.msg(common::GET_STATION, F_REQUEST | F_DUMP);
        let answers = self.socket.request(m.u32(attr::IFINDEX, ifindex))?;
        Ok(answers.iter().filter_map(|a| present(a)).collect())
    }
}

fn present(payload: &[u8]) -> Option<Present> {
    let (_, a) = split(payload).ok()?;
    let info = find(a, attr::STA_INFO)?;
    Some(Present {
        mac: get_mac(a, attr::MAC)?,
        idle_ms: get_u32(info, STA_INFO_INACTIVE_TIME).unwrap_or(0),
    })
}

/// One part of the answer to [`cmd::GET_WIPHY`]; a card's abilities come in several.
fn abilities_part(found: &mut Abilities, payload: &[u8]) {
    let Ok((_, a)) = split(payload) else { return };
    if let Some(kinds) = find(a, own::SUPPORTED_IFTYPES) {
        found.host |= attrs(kinds).any(|(kind, _)| u32::from(kind) == IFTYPE_AP);
    }
    for (number, b) in attrs(find(a, own::WIPHY_BANDS).unwrap_or(&[])) {
        if let Some(band) = found.bands.get_mut(usize::from(number)) {
            band_part(band, b);
        }
    }
}

fn band_part(band: &mut Band, b: &[u8]) {
    const FREQS: u16 = 1;
    const HT_MCS_SET: u16 = 3;
    const HT_CAPA: u16 = 4;
    const HT_AMPDU_FACTOR: u16 = 5;
    const HT_AMPDU_DENSITY: u16 = 6;
    const VHT_MCS_SET: u16 = 7;
    const VHT_CAPA: u16 = 8;
    /// Of a frequency: its number, why nobody may begin there, how wide a network may not be: no
    /// second half below nor above, no 80 MHz.
    const FREQ: u16 = 1;
    const CLOSED: [u16; 3] = [2, 3, 5];
    const ALONE: [u16; 2] = [9, 10];
    const NO_80MHZ: u16 = 11;
    for (_, f) in attrs(find(b, FREQS).unwrap_or(&[])) {
        let says = |what: &u16| find(f, *what).is_some();
        if let Some(freq_mhz) = get_u32(f, FREQ) {
            let free = !CLOSED.iter().any(says);
            let widest = match (ALONE.iter().all(says), says(&NO_80MHZ)) {
                (true, _) => 20,
                (false, true) => 40,
                (false, false) => 80,
            };
            band.channels.push(Channel {
                freq_mhz,
                free,
                widest,
            });
        }
    }
    let byte = |kind| find(b, kind).and_then(|v| v.first().copied()).unwrap_or(0);
    if let (Some(capa), Some(mcs)) = (get_u16(b, HT_CAPA), find(b, HT_MCS_SET)) {
        let mut ht = [0; 26];
        ht[..2].copy_from_slice(&capa.to_le_bytes());
        ht[2] = byte(HT_AMPDU_FACTOR) & 3 | byte(HT_AMPDU_DENSITY) << 2;
        let n = mcs.len().min(16);
        ht[3..3 + n].copy_from_slice(&mcs[..n]);
        band.ht = Some(ht);
    }
    if let (Some(capa), Some(mcs)) = (get_u32(b, VHT_CAPA), find(b, VHT_MCS_SET)) {
        let mut vht = [0; 12];
        vht[..4].copy_from_slice(&capa.to_le_bytes());
        let n = mcs.len().min(8);
        vht[4..4 + n].copy_from_slice(&mcs[..n]);
        band.vht = Some(vht);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attr::Builder;

    fn wiphy(add: impl FnOnce(Builder) -> Builder) -> Vec<u8> {
        let bytes = add(Builder::new(30, 0).raw(&[3, 1, 0, 0])).finish(0);
        let m = crate::attr::messages(&bytes).next().unwrap().unwrap();
        m.payload.to_vec()
    }

    #[test]
    fn the_abilities_of_a_card_come_in_parts() {
        let mut found = Abilities::default();
        let kinds = wiphy(|b| b.nest(own::SUPPORTED_IFTYPES, |b| b.flag(2).flag(3)));
        abilities_part(&mut found, &kinds);
        assert!(found.host);
        let mhz = |b: Builder, n, f: u32| b.nest(n, |b| b.u32(1, f));
        let low = wiphy(|b| {
            b.nest(own::WIPHY_BANDS, |b| {
                b.nest(0, |b| {
                    let b = b.nest(1, |b| {
                        let b = mhz(mhz(b, 0, 2412), 1, 2437);
                        b.nest(2, |b| b.u32(1, 2467).flag(3))
                    });
                    b.u16(4, 0x01ad).attr(3, &[0xff; 16]).u8(5, 3).u8(6, 5)
                })
            })
        });
        abilities_part(&mut found, &low);
        let high = wiphy(|b| {
            b.nest(own::WIPHY_BANDS, |b| {
                b.nest(1, |b| {
                    let b = b.nest(1, |b| b.nest(0, |b| b.u32(1, 5260).flag(5)));
                    b.u32(8, 0x0338_01b2)
                        .attr(7, &[0xfa, 0xff, 0, 0, 0xfa, 0xff, 0, 0])
                })
            })
        });
        abilities_part(&mut found, &high);
        let [low, high] = &found.bands;
        let free: Vec<_> = low.channels.iter().map(|c| (c.freq_mhz, c.free)).collect();
        assert_eq!(free, [(2412, true), (2437, true), (2467, false)]);
        assert_eq!(low.channels[0].widest, 80, "nobody says otherwise");
        let ht = low.ht.unwrap();
        assert_eq!(
            (&ht[..5], ht[18], ht[19]),
            (&[0xad, 0x01, 0x17, 0xff, 0xff][..], 0xff, 0)
        );
        assert_eq!((low.vht, high.ht), (None, None));
        assert!(!high.channels[0].free, "a channel with weather radar");
        assert_eq!(high.vht.unwrap()[..6], [0xb2, 0x01, 0x38, 0x03, 0xfa, 0xff]);
        // nonsense changes nothing
        let before = found.clone();
        abilities_part(&mut found, &[3]);
        abilities_part(
            &mut found,
            &wiphy(|b| b.nest(own::WIPHY_BANDS, |b| b.nest(9, |b| b))),
        );
        assert_eq!(found, before);
    }

    #[test]
    fn a_channel_says_how_wide_a_network_may_be() {
        let mut found = Abilities::default();
        let none: [&[u16]; 6] = [&[], &[9], &[10], &[9, 11], &[9, 10], &[3, 9, 10, 11]];
        abilities_part(
            &mut found,
            &wiphy(|b| {
                b.nest(own::WIPHY_BANDS, |b| {
                    b.nest(1, |b| {
                        b.nest(1, |b| {
                            none.iter().enumerate().fold(b, |b, (i, flags)| {
                                b.nest(i as u16, |b| {
                                    flags.iter().fold(b.u32(1, 5180), |b, f| b.flag(*f))
                                })
                            })
                        })
                    })
                })
            }),
        );
        let widest = found.bands[1].channels.iter().map(|c| (c.widest, c.free));
        let want = [
            (80, true),
            (80, true),
            (80, true),
            (40, true),
            (20, true),
            (20, false),
        ];
        assert_eq!(widest.collect::<Vec<_>>(), want);
    }

    #[test]
    fn who_is_there() {
        let one = wiphy(|b| {
            b.attr(attr::MAC, &[2, 0, 0, 0, 0, 7])
                .nest(attr::STA_INFO, |b| b.u32(STA_INFO_INACTIVE_TIME, 1500))
        });
        let there = Present {
            mac: [2, 0, 0, 0, 0, 7],
            idle_ms: 1500,
        };
        assert_eq!(present(&one), Some(there));
        assert_eq!(present(&[1]), None);
    }
}
