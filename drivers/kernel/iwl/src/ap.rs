//! The card as an access point (OFFEN-PLAN 4.3f): the firmware commands that differ from those of a
//! station, and the data frames between its guests and Ethernet.
//!
//! One link with one MAC of the kind "access point". The firmware sends the beacons by itself from
//! the template it is given (it counts the time stamp and the sequence and fills in the traffic
//! map), keeps what is for a sleeping guest, and picks the rates. It has a station for data to
//! everybody (sent after the beacon that announces it), one for management frames, and one per
//! guest. The layouts follow the headers of the open Linux driver (`iwlwifi/fw/api`, `mld`; under
//! GPL-2.0 or BSD-3-Clause at one's choice); own code, checked against the traced commands of the
//! same card as a station (`tests_ap.rs`).

use crate::cmd::{self, key_flag, link_modify, Ac, Id, Link};
use crate::ht::{self, HtPeer};
use crate::vht::{self, VhtPeer};
use crate::{get16, put16, put32, Band, Mac};
use alloc::vec;
use alloc::vec::Vec;

/// `BEACON_TEMPLATE_CMD`.
pub const BEACON_TEMPLATE: Id = (0x1, 0x91);
/// `BEACON_NOTIFICATION`: the firmware says that a beacon went out.
pub const BEACON_SENT: Id = (0x0, 0x90);
/// `FW_MAC_TYPE_GO`: an access point.
const MAC_TYPE_GO: u32 = 8;
/// `MAC_CFG_FILTER_ACCEPT_PROBE_REQ`.
const FILTER_ACCEPT_PROBE_REQ: u32 = 1 << 5;
/// `IWL_MAC_BEACON_CCK`: the rate in the low bits is one of 802.11b.
const BEACON_CCK: u16 = 1 << 5;
/// Bytes in front of the beacon in `BEACON_TEMPLATE_CMD`.
const BEACON_HEAD: usize = 32;

/// Firmware station of the data to everybody.
pub const GROUP_ID: u8 = 1;
/// Firmware station of the management frames.
pub const FRAMES_ID: u8 = 2;
/// Firmware station of the first guest; the others follow.
pub const FIRST_GUEST: u8 = 3;
/// Most guests at once (the firmware has 16 stations).
pub const MOST_GUESTS: usize = 12;

/// `STATION_TYPE_BCAST_MGMT` and `STATION_TYPE_MCAST`.
const TYPE_FRAMES: u32 = 1;
const TYPE_GROUP: u32 = 2;

/// The queue of the data to everybody: its traffic class.
pub const DATA_TID: u8 = 0;

/// How the four kinds of traffic get the air at an access point (background, best effort, video,
/// voice): it goes a little before its guests, as `hostapd` sets it.
const EDCA: [Ac; 4] = [
    Ac { cw_min: 15, cw_max: 1023, aifsn: 7, txop_us: 0 },
    Ac { cw_min: 15, cw_max: 63, aifsn: 3, txop_us: 0 },
    Ac { cw_min: 7, cw_max: 15, aifsn: 1, txop_us: 3008 },
    Ac { cw_min: 3, cw_max: 7, aifsn: 1, txop_us: 1504 },
];

/// The channel of the network and how it lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// Primary channel.
    pub channel: u8,
    /// Secondary channel of a 40 MHz network: 1 above, -1 below, 0 none.
    pub secondary: i8,
    /// Centre channel of an 80 MHz network (0: not that wide).
    pub centre: u8,
}

impl Place {
    /// Reads it from the elements of the beacon (HT and VHT Operation). `None`: they do not fit
    /// `channel`.
    pub fn read(channel: u8, tail: &[u8]) -> Option<Place> {
        let mut p = Place { channel, secondary: 0, centre: 0 };
        let Some(ht) = HtPeer::parse(tail) else { return Some(p) };
        if crate::frame::element(tail, ht::EID_HT_OP)?.first() != Some(&channel) {
            return None;
        }
        p.secondary = ht.secondary;
        p.centre = VhtPeer::parse(tail, channel).map_or(0, |v| v.centre);
        Some(p)
    }

    /// Its band.
    pub fn band(&self) -> Band {
        Band::of_channel(self.channel)
    }

    /// Width and position of the primary channel for `PHY_CONTEXT_CMD`.
    pub fn phy(&self) -> (u8, u8) {
        let vht = VhtPeer { cap: 0, rx_map: 0, centre: self.centre };
        match (self.centre, self.secondary) {
            (0, 0) => (ht::Width::W20 as u8, 0),
            (0, s) => (ht::Width::W40 as u8, if s < 0 { 4 } else { 0 }),
            _ => (ht::Width::W80 as u8, vht.ctrl_pos(self.channel)),
        }
    }
}

/// `MAC_CONFIG_CMD` of the access point `addr`. `guests`: somebody has associated – only then the
/// beacons of other networks are of interest.
pub fn mac_config(action: u32, addr: Mac, guests: bool) -> Vec<u8> {
    let others = if guests { cmd::FILTER_ACCEPT_BEACON } else { 0 };
    let mut b = cmd::mac_config(action, addr, FILTER_ACCEPT_PROBE_REQ | others, None);
    put32(&mut b, 8, MAC_TYPE_GO);
    b
}

/// `MAC_CONFIG_CMD`: the MAC goes, whatever kind it is of.
pub fn mac_remove() -> Vec<u8> {
    let mut b = vec![0u8; 56];
    put32(&mut b, 0, cmd::MAC_ID);
    put32(&mut b, 4, cmd::REMOVE);
    b
}

/// The link of the access point `addr` on its channel, not yet sending: rates everybody must know,
/// who gets the air when, the beacon's interval (TU).
pub fn link(addr: Mac, interval: u16, dtim: u8, band: Band) -> Link {
    let mut l = Link::new(addr);
    l.phy_id = cmd::PHY_ID;
    l.modify = link_modify::RATES
        | link_modify::PROTECT
        | link_modify::QOS
        | link_modify::BEACON_TIMING
        | link_modify::BSS_COLOR_DISABLE;
    // 1 to 11 Mbit/s are of 2.4 GHz; 6, 12 and 24 Mbit/s are known by everybody since 802.11g
    l.cck_rates = if band == Band::B24 { 0x0f } else { 0 };
    l.ofdm_rates = 0x15;
    l.short_slot = true;
    l.qos_flags = 0b11;
    l.ac = EDCA;
    l.beacon_interval = u32::from(interval);
    l.dtim_interval = u32::from(interval) * u32::from(dtim);
    l.flags = cmd::LINK_FLAG_BSS_COLOR_DIS;
    l
}

/// `BEACON_TEMPLATE_CMD`: the beacon of `head` and `tail` with the traffic map between them.
pub fn beacon(head: &[u8], tail: &[u8], dtim: u8, band: Band) -> Vec<u8> {
    // the firmware counts and fills it: how many beacons until one with data for all, how often
    let map = [5, 4, 0, dtim, 0, 0];
    let mut b = vec![0u8; BEACON_HEAD];
    put16(&mut b, 0, (head.len() + map.len() + tail.len()) as u16);
    put16(&mut b, 2, if band == Band::B24 { BEACON_CCK } else { 0 });
    put32(&mut b, 12, cmd::LINK_ID);
    put32(&mut b, 16, head.len() as u32);
    [head, &map, tail].iter().for_each(|part| b.extend_from_slice(part));
    b
}

/// `STA_CONFIG_CMD` of the firmware's own two stations: [`GROUP_ID`] or [`FRAMES_ID`].
pub fn own_station(id: u8) -> Vec<u8> {
    let (addr, kind) = match id {
        GROUP_ID => ([3, 0, 0, 0, 0, 0], TYPE_GROUP),
        _ => ([0xff; 6], TYPE_FRAMES),
    };
    // (only a station marked as protected takes the key for management frames to all)
    let mut b = cmd::sta_config(addr, kind == TYPE_FRAMES, None);
    put32(&mut b, 0, u32::from(id));
    put32(&mut b, 24, kind);
    b
}

/// A guest as it associated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guest {
    /// Its address.
    pub mac: Mac,
    /// Its number in the traffic map (1–2007).
    pub aid: u16,
    /// It knows the four kinds of traffic (WMM).
    pub qos: bool,
    /// Its management frames are protected.
    pub protects: bool,
    /// The plain rates it knows ([`plain_rates`]).
    pub rates: u16,
    /// What it receives of 802.11n and 802.11ac.
    pub ht: Option<HtPeer>,
    /// See `ht`.
    pub vht: Option<VhtPeer>,
}

/// The rates of a "Supported Rates" list as the firmware's bitmap (bits 0–3: 802.11b, 4–11: up to
/// 54 Mbit/s).
pub fn plain_rates(list: &[u8]) -> u16 {
    const ALL: [u8; 12] = [2, 4, 11, 22, 12, 18, 24, 36, 48, 72, 96, 108];
    let bit = |r: &u8| ALL.iter().position(|a| *a == r & 0x7f).map_or(0, |i| 1 << i);
    list.iter().map(bit).fold(0, |a, b| a | b)
}

impl Guest {
    /// A guest of the network at `at`, with what its association request said: the rates it knows,
    /// the bodies of its HT and VHT Capabilities.
    pub fn new(mac: Mac, aid: u16, at: Place, rates: &[u8]) -> Guest {
        let of_band = cmd::legacy_rates(at.band());
        let known = plain_rates(rates) & of_band;
        // (one that names none it could be reached with is reached with those of everybody)
        let rates = if known == 0 { of_band } else { known };
        Guest { mac, aid, qos: false, protects: false, rates, ht: None, vht: None }
    }

    /// Takes what it can beside the plain rates; only a guest with WMM gets those.
    pub fn speeds(&mut self, at: Place, ht: Option<&[u8; 26]>, vht: Option<&[u8; 12]>) {
        let Some(h) = ht.filter(|h| self.qos && h[3] != 0) else { return };
        self.ht = Some(HtPeer {
            cap: u16::from_le_bytes([h[0], h[1]]),
            ampdu: h[2],
            rx_mask: [h[3], h[4]],
            secondary: at.secondary,
            protection: 0,
        });
        let map = |v: &[u8; 12]| u16::from_le_bytes([v[4], v[5]]);
        self.vht = vht.filter(|v| at.band() == Band::B5 && map(v) & 3 != 3).map(|v| VhtPeer {
            cap: u32::from_le_bytes([v[0], v[1], v[2], v[3]]),
            rx_map: map(v),
            centre: at.centre,
        });
    }

    /// `STA_CONFIG_CMD` for it as station `id`. `open`: its data goes through; until then it counts
    /// as protected, as Linux does.
    pub fn station(&self, id: u8, open: bool) -> Vec<u8> {
        let mut b = cmd::sta_config(self.mac, self.protects || !open, self.ht.as_ref());
        put32(&mut b, 0, u32::from(id));
        put32(&mut b, 28, u32::from(self.aid));
        if self.qos {
            put32(&mut b, 64, 128); // sp_length: as many as wait
        }
        b
    }

    /// `TLC_MNG_CONFIG_CMD` for it as station `id`: the rates the firmware picks from.
    pub fn rate_control(&self, id: u8) -> Vec<u8> {
        let mut b = match (&self.ht, &self.vht) {
            (Some(h), Some(v)) => vht::tlc_config(h, v, self.rates),
            (Some(h), None) => ht::tlc_config(h, self.rates),
            _ => cmd::tlc_config_legacy(self.rates),
        };
        put32(&mut b, 0, 1 << id);
        b
    }
}

/// `STA_REMOVE_CMD` for station `id`.
pub fn station_remove(id: u8) -> Vec<u8> {
    u32::from(id).to_le_bytes().to_vec()
}

/// `TXPATH_FLUSH`: what waits for station `id` is thrown away.
pub fn flush(id: u8) -> Vec<u8> {
    let mut b = cmd::tx_flush();
    put32(&mut b, 0, u32::from(id));
    b
}

/// A key of the access point: whose station it goes to, its number, what it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Of the guest with this firmware station; `mfp`: for its management frames, too.
    Guest {
        /// firmware station
        id: u8,
        /// management frame protection negotiated
        mfp: bool,
    },
    /// For the data to everybody (number 1 or 2).
    Group(u8),
    /// For management frames to everybody (number 4 or 5).
    Frames(u8),
}

impl Key {
    fn place(self) -> (u32, u32, u32) {
        use key_flag::{CCMP, MCAST, MFP};
        match self {
            Key::Guest { id, mfp } => (1 << id, 0, CCMP | if mfp { MFP } else { 0 }),
            Key::Group(n) => (1 << GROUP_ID, u32::from(n), CCMP | MCAST),
            Key::Frames(n) => (1 << FRAMES_ID, u32::from(n), CCMP | MCAST | MFP),
        }
    }

    fn command(self, action: u32) -> Vec<u8> {
        let (stations, number, flags) = self.place();
        let mut b = vec![0u8; 80];
        put32(&mut b, 0, action);
        put32(&mut b, 4, stations);
        put32(&mut b, 8, number);
        put32(&mut b, 12, flags);
        b
    }

    /// `SEC_KEY_CMD`: the key goes in; its packets count from the beginning.
    pub fn add(self, key: &[u8; 16]) -> Vec<u8> {
        let mut b = self.command(cmd::ADD);
        b[16..32].copy_from_slice(key);
        b
    }

    /// `SEC_KEY_CMD`: it goes out again.
    pub fn remove(self) -> Vec<u8> {
        self.command(cmd::REMOVE)
    }
}

/// `rate_n_flags` of a frame to somebody the firmware has no station for: the lowest rate of the
/// band, over the first antenna.
pub fn lowest_rate(band: Band) -> u32 {
    const FIRST_ANTENNA: u32 = 1 << 14;
    const OFDM: u32 = 1 << 8;
    FIRST_ANTENNA | if band == Band::B24 { 0 } else { OFDM }
}

/// Whether a management frame is one of those that count only under a key once their protection is
/// agreed ("robust", IEEE 802.11-2016 9.4.1.11): the good-byes, and actions but the public ones.
pub fn robust(frame: &[u8]) -> bool {
    match get16(frame, 0) & 0x00fc {
        crate::frame::FC_DEAUTH | crate::frame::FC_DISASSOC => true,
        crate::frame::FC_ACTION => frame.get(24).is_some_and(|c| !matches!(c, 4 | 7 | 11 | 15 | 127)),
        _ => false,
    }
}

/// LLC/SNAP header in front of the Ethernet type.
const SNAP: [u8; 6] = [0xaa, 0xaa, 0x03, 0, 0, 0];

/// Ethernet frame → data frame of the access point `bssid`: header (24 bytes, 26 with `qos`) and
/// body. To everybody it goes without `qos`: not everybody knows it.
pub fn to_guest(
    eth: &[u8],
    bssid: Mac,
    qos: bool,
    protected: bool,
    seq: u16,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let (to, from) = (eth.get(..6)?, eth.get(6..12)?);
    let rest = eth.get(12..).filter(|r| r.len() >= 2)?;
    let fc = 0x0208 | if qos { 0x0080 } else { 0 } | if protected { 0x4000u16 } else { 0 };
    let mut h = Vec::with_capacity(26);
    h.extend_from_slice(&fc.to_le_bytes());
    h.extend_from_slice(&[0, 0]);
    [to, &bssid, from].iter().for_each(|a| h.extend_from_slice(a));
    h.extend_from_slice(&(seq << 4).to_le_bytes());
    if qos {
        h.extend_from_slice(&[0, 0]); // TID 0, normal acknowledgement
    }
    Some((h, [&SNAP, rest].concat()))
}

/// Data frame of a guest (`header`, `body` behind any security header) → Ethernet frame. `split`:
/// see [`crate::frame::from_80211`].
pub fn from_guest(header: &[u8], body: &[u8], split: bool) -> Option<Vec<u8>> {
    let fc = get16(header, 0);
    // data with content, to the distribution system and not from it
    if header.len() < 24 || fc & 0x034c != 0x0108 {
        return None;
    }
    let bundled = fc & 0x0080 != 0 && header.get(24).is_some_and(|q| q & 0x80 != 0);
    if (bundled && !split) || body.len() < 8 || body[..6] != SNAP {
        return None;
    }
    Some([&header[16..22], &header[10..16], &body[6..]].concat())
}
