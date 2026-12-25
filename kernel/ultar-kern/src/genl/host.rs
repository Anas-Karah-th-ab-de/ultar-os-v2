//! nl80211 for the card as an access point (OFFEN-PLAN 4.3f): what `ultar-netd` says of its network
//! and its guests, and what the card hears from them. As in Linux with the station handling in user
//! space (`hostapd`): the kernel sends the beacons and moves the data, who may come in is decided up
//! there. The attributes are those of `linux/nl80211.h`.

use super::{find, le_u32, mac_of, put_attr, Answer, Msg, Reply, NL80211_ID, NLM_F_MULTI, OWNER};
use super::{EINVAL, ENOTCONN, EOPNOTSUPP, IFTYPE_STATION, STA_FLAG_AUTHORIZED, STA_INFO_SIGNAL};
use crate::drivers::wlan as card;
use crate::pipe::Pipe;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use ultar_iwl::regulatory::Rules;
use ultar_iwl_pcie::host::{Asked, Order};

/// Commands.
pub(super) mod cmd {
    pub const GET_WIPHY: u8 = 1;
    pub const NEW_WIPHY: u8 = 3;
    pub const SET_INTERFACE: u8 = 6;
    pub const SET_KEY: u8 = 10;
    pub const DEL_KEY: u8 = 12;
    pub const START_AP: u8 = 15;
    pub const STOP_AP: u8 = 16;
    pub const DEL_STATION: u8 = 20;
    pub const REGISTER_FRAME: u8 = 58;
    pub const FRAME: u8 = 59;
    pub const UNEXPECTED_FRAME: u8 = 83;
}

/// Attributes.
mod attr {
    pub use super::super::attr::*;
    pub const BEACON_INTERVAL: u16 = 12;
    pub const DTIM_PERIOD: u16 = 13;
    pub const BEACON_HEAD: u16 = 14;
    pub const BEACON_TAIL: u16 = 15;
    pub const STA_AID: u16 = 16;
    pub const STA_SUPPORTED_RATES: u16 = 19;
    pub const WIPHY_BANDS: u16 = 22;
    pub const HT_CAPABILITY: u16 = 31;
    pub const SUPPORTED_IFTYPES: u16 = 32;
    pub const WIPHY_FREQ: u16 = 38;
    pub const RX_SIGNAL_DBM: u16 = 151;
    pub const VHT_CAPABILITY: u16 = 157;
}

const IFTYPE_AP: u32 = 3;
const STA_FLAG_WME: u32 = 1 << 3;
const STA_FLAG_MFP: u32 = 1 << 4;
const STA_INFO_INACTIVE_TIME: u16 = 1;

/// What the card is set to be: a station or an access point (`NL80211_IFTYPE_*`).
static KIND: AtomicU32 = AtomicU32::new(IFTYPE_STATION);

/// What the card is.
pub(super) fn kind() -> u32 {
    KIND.load(Relaxed)
}

/// Whether the card is an access point: keys and stations are those of its guests.
pub(super) fn on() -> bool {
    kind() == IFTYPE_AP
}

/// The network is over (its owner is gone, the card started again).
pub(super) fn over() {
    KIND.store(IFTYPE_STATION, Relaxed);
}

fn order(o: Order) -> Result<Reply, i32> {
    let why = |e: alloc::string::String| if e.contains("busy") { super::EBUSY } else { super::fail(e) };
    card::host(o).map(|_| Reply::Ack).map_err(why)
}

fn guest(a: &[u8]) -> Result<[u8; 6], i32> {
    find(a, attr::MAC).and_then(mac_of).ok_or(EINVAL)
}

/// A command for the access point; `None`: not one of these.
pub(super) fn command(p: &alloc::sync::Arc<Pipe>, c: u8, a: &[u8], at: Answer, out: &mut Vec<u8>) -> Option<Result<Reply, i32>> {
    use super::cmd as station;
    Some(match c {
        cmd::GET_WIPHY => abilities(at, out),
        cmd::SET_INTERFACE => become_kind(a),
        cmd::START_AP if on() => start(p, a),
        cmd::START_AP => Err(EOPNOTSUPP),
        cmd::STOP_AP => order(Order::Stop),
        // (who has the socket hears everything; a key put in is used at once)
        cmd::REGISTER_FRAME | cmd::SET_KEY | cmd::DEL_KEY => Ok(Reply::Ack),
        cmd::FRAME if on() => match find(a, attr::FRAME) {
            Some(f) => order(Order::Frame { frame: f.to_vec() }),
            None => Err(EINVAL),
        },
        station::NEW_STATION if on() => join(a),
        cmd::DEL_STATION if on() => guest(a).and_then(|station| order(Order::Gone { station })),
        station::SET_STATION if on() => open(a),
        station::NEW_KEY if on() => key(a),
        station::GET_STATION if on() => guests(at, out),
        _ => return None,
    })
}

/// `SET_INTERFACE`: a station or an access point. A running network ends with the change.
fn become_kind(a: &[u8]) -> Result<Reply, i32> {
    let kind = find(a, attr::IFTYPE).and_then(le_u32).ok_or(EINVAL)?;
    if !matches!(kind, IFTYPE_STATION | IFTYPE_AP) {
        return Err(EOPNOTSUPP);
    }
    if on() && kind == IFTYPE_STATION {
        order(Order::Stop)?;
    }
    KIND.store(kind, Relaxed);
    Ok(Reply::Ack)
}

fn start(p: &alloc::sync::Arc<Pipe>, a: &[u8]) -> Result<Reply, i32> {
    let word = |t| find(a, t).and_then(le_u32);
    let channel = word(attr::WIPHY_FREQ).and_then(ultar_iwl::channel_of).ok_or(EINVAL)?;
    if !may_begin(card::rules().as_ref(), channel) {
        return Err(EINVAL);
    }
    let interval = word(attr::BEACON_INTERVAL).filter(|i| (15..=1000).contains(i)).ok_or(EINVAL)?;
    let dtim = word(attr::DTIM_PERIOD).filter(|d| (1..=10).contains(d)).ok_or(EINVAL)?;
    let part = |t| find(a, t).map(|b| b.to_vec()).ok_or(EINVAL);
    let (head, tail) = (part(attr::BEACON_HEAD)?, part(attr::BEACON_TAIL)?);
    if head.len() + tail.len() > 1500 {
        return Err(EINVAL);
    }
    *OWNER.lock() = Some(alloc::sync::Arc::downgrade(p));
    order(Order::Start { channel, interval: interval as u16, dtim: dtim as u8, head, tail })
}

fn join(a: &[u8]) -> Result<Reply, i32> {
    let flags = find(a, attr::STA_FLAGS2).and_then(|f| f.get(4..)).and_then(le_u32).unwrap_or(0);
    let aid = find(a, attr::STA_AID).and_then(|v| v.get(..2)).ok_or(EINVAL)?;
    order(Order::Station(Asked {
        mac: guest(a)?,
        aid: u16::from_le_bytes([aid[0], aid[1]]),
        qos: flags & STA_FLAG_WME != 0,
        protects: flags & STA_FLAG_MFP != 0,
        rates: find(a, attr::STA_SUPPORTED_RATES).unwrap_or(&[]).to_vec(),
        ht: find(a, attr::HT_CAPABILITY).and_then(|b| b.try_into().ok()),
        vht: find(a, attr::VHT_CAPABILITY).and_then(|b| b.try_into().ok()),
    }))
}

fn open(a: &[u8]) -> Result<Reply, i32> {
    let f = find(a, attr::STA_FLAGS2).ok_or(EINVAL)?;
    let both = le_u32(f).unwrap_or(0) & f.get(4..).and_then(le_u32).unwrap_or(0);
    if both & STA_FLAG_AUTHORIZED == 0 {
        return Ok(Reply::Ack);
    }
    order(Order::Open { station: guest(a)? })
}

fn key(a: &[u8]) -> Result<Reply, i32> {
    let key: [u8; 16] = find(a, attr::KEY_DATA).and_then(|k| k.try_into().ok()).ok_or(EINVAL)?;
    let idx = find(a, attr::KEY_IDX).and_then(|v| v.first().copied()).unwrap_or(0);
    order(Order::Key { station: find(a, attr::MAC).and_then(mac_of), idx, key })
}

/// `GET_STATION` as a dump: the guests with how long nothing came from them, and their signal.
fn guests(at: Answer, out: &mut Vec<u8>) -> Result<Reply, i32> {
    for g in card::guests() {
        let mut info = Vec::new();
        put_attr(&mut info, STA_INFO_INACTIVE_TIME, &g.idle_ms.to_le_bytes());
        put_attr(&mut info, STA_INFO_SIGNAL, &[g.signal_dbm as u8]);
        Msg::genl(NL80211_ID, super::cmd::NEW_STATION, NLM_F_MULTI, at.seq, at.port)
            .u32(attr::IFINDEX, at.index)
            .attr(attr::MAC, &g.mac)
            .attr(attr::STA_INFO, &info)
            .finish(out);
    }
    Ok(Reply::Done)
}

/// Whether a network may begin on a channel: where the country allows it, and while nobody asks
/// for its rules on 1 to 11, which are free everywhere in the world.
fn may_begin(rules: Option<&Rules>, channel: u8) -> bool {
    rules.map_or((1..=11).contains(&channel), |r| r.may_start(channel))
}

/// `GET_WIPHY`: a station or an access point, and per band the channels and what goes beside the
/// plain rates.
fn abilities(at: Answer, out: &mut Vec<u8>) -> Result<Reply, i32> {
    let mac = card::mac().ok_or(ENOTCONN)?;
    let mut kinds = Vec::new();
    for kind in [IFTYPE_STATION, IFTYPE_AP] {
        put_attr(&mut kinds, kind as u16, &[]);
    }
    let rules = card::rules();
    let mut bands = Vec::new();
    for (number, low) in [(0u16, true), (1, false)] {
        put_attr(&mut bands, number, &band(low, rules.as_ref()));
    }
    Msg::genl(NL80211_ID, cmd::NEW_WIPHY, NLM_F_MULTI, at.seq, at.port)
        .u32(attr::WIPHY, 0)
        .attr(attr::MAC, &mac)
        .attr(attr::SUPPORTED_IFTYPES, &kinds)
        .attr(attr::WIPHY_BANDS, &bands)
        .finish(out);
    Ok(Reply::Done)
}

/// A channel: where nobody may begin, where weather radar is, how wide it may not be.
fn channel(c: u8, rules: Option<&Rules>) -> Vec<u8> {
    const FREQ: u16 = 1;
    const NO_IR: u16 = 3;
    const RADAR: u16 = 5;
    const NO_HT40_MINUS: u16 = 9;
    const NO_HT40_PLUS: u16 = 10;
    const NO_80MHZ: u16 = 11;
    const INDOOR_ONLY: u16 = 14;
    let here = rules.and_then(|r| r.on(c));
    let mut one = Vec::new();
    put_attr(&mut one, FREQ, &ultar_iwl::freq_mhz(c).to_le_bytes());
    let limits = [
        (NO_IR, !may_begin(rules, c)),
        (RADAR, here.map_or(ultar_iwl::dfs(c), |h| h.radar)),
        (NO_HT40_MINUS, rules.is_some_and(|r| !r.wide(c, -1))),
        (NO_HT40_PLUS, rules.is_some_and(|r| !r.wide(c, 1))),
        (NO_80MHZ, rules.is_some_and(|r| r.widest(c) < 80)),
        (INDOOR_ONLY, here.is_some_and(|h| h.indoor)),
    ];
    for (kind, _) in limits.iter().filter(|l| l.1) {
        put_attr(&mut one, *kind, &[]);
    }
    one
}

/// One band: its channels (those the country allows, once somebody asks for its rules), 802.11n
/// and 802.11ac.
fn band(low: bool, rules: Option<&Rules>) -> Vec<u8> {
    const FREQS: u16 = 1;
    const HT_MCS_SET: u16 = 3;
    const HT_CAPA: u16 = 4;
    const HT_AMPDU_FACTOR: u16 = 5;
    const HT_AMPDU_DENSITY: u16 = 6;
    const VHT_MCS_SET: u16 = 7;
    const VHT_CAPA: u16 = 8;
    let mut freqs = Vec::new();
    let of_band = ultar_iwl::SCAN_CHANNELS.iter().filter(|c| (**c <= 14) == low);
    let allowed = of_band.filter(|c| rules.is_none_or(|r| r.on(**c).is_some()));
    for (i, &c) in allowed.enumerate() {
        put_attr(&mut freqs, i as u16, &channel(c, rules));
    }
    let mut b = Vec::new();
    put_attr(&mut b, FREQS, &freqs);
    // (40 MHz only at 5 GHz: at 2.4 GHz it lies over the neighbours)
    let ht = ultar_iwl::ht::capabilities(!low);
    put_attr(&mut b, HT_MCS_SET, &ht[5..21]);
    put_attr(&mut b, HT_CAPA, &ht[2..4]);
    put_attr(&mut b, HT_AMPDU_FACTOR, &[ht[4] & 3]);
    put_attr(&mut b, HT_AMPDU_DENSITY, &[ht[4] >> 2]);
    if !low {
        let vht = ultar_iwl::vht::capabilities();
        put_attr(&mut b, VHT_MCS_SET, &vht[6..14]);
        put_attr(&mut b, VHT_CAPA, &vht[2..6]);
    }
    b
}

/// A management frame of a station, for the owner of the network.
pub(super) fn heard(index: u32, signal_dbm: i8, frame: &[u8]) -> Vec<u8> {
    let mut m = Vec::new();
    Msg::genl(NL80211_ID, cmd::FRAME, 0, 0, 0)
        .u32(attr::IFINDEX, index)
        .u32(attr::RX_SIGNAL_DBM, i32::from(signal_dbm) as u32)
        .attr(attr::FRAME, frame)
        .finish(&mut m);
    m
}

/// Data of a station that is no guest, for the owner of the network.
pub(super) fn stray(index: u32, from: &[u8; 6]) -> Vec<u8> {
    let mut m = Vec::new();
    let head = Msg::genl(NL80211_ID, cmd::UNEXPECTED_FRAME, 0, 0, 0);
    head.u32(attr::IFINDEX, index).attr(attr::MAC, from).finish(&mut m);
    m
}
