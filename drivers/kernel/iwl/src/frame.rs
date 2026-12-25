//! IEEE 802.11 frames of a station: scan results (beacons, probe responses), open-system
//! authentication, association, and the conversion of data frames to and from Ethernet.

use crate::{get16, Mac};
use alloc::vec::Vec;

/// Frame control: management, authentication.
pub const FC_AUTH: u16 = 0x00b0;
/// Frame control: management, association request.
pub const FC_ASSOC_REQ: u16 = 0x0000;
/// Frame control: management, association response.
pub const FC_ASSOC_RESP: u16 = 0x0010;
/// Frame control: management, probe response.
pub const FC_PROBE_RESP: u16 = 0x0050;
/// Frame control: management, beacon.
pub const FC_BEACON: u16 = 0x0080;
/// Frame control: management, disassociation.
pub const FC_DISASSOC: u16 = 0x00a0;
/// Frame control: management, deauthentication.
pub const FC_DEAUTH: u16 = 0x00c0;

/// Supported rates of 2.4 GHz: 1, 2, 5.5, 11 (basic), 6, 9, 12, 18 Mbit/s.
pub const RATES_24: [u8; 10] = [1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24];
/// Extended supported rates of 2.4 GHz: 24, 36, 48, 54 Mbit/s.
pub const EXT_RATES_24: [u8; 6] = [50, 4, 0x30, 0x48, 0x60, 0x6c];
/// Supported rates of 5 GHz: 6 ... 54 Mbit/s.
pub const RATES_5: [u8; 10] = [1, 8, 0x0c, 0x12, 0x18, 0x24, 0x30, 0x48, 0x60, 0x6c];
/// WMM information element of a QoS station without power save (U-APSD off).
pub const WMM_INFO: [u8; 9] = [0xdd, 7, 0x00, 0x50, 0xf2, 2, 0, 1, 0];

/// LLC/SNAP header in front of the Ethernet type.
const SNAP: [u8; 6] = [0xaa, 0xaa, 0x03, 0, 0, 0];

/// The elements (id, body) of a frame body part.
pub fn elements(mut d: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    core::iter::from_fn(move || {
        if d.len() < 2 {
            return None;
        }
        let (id, len) = (d[0], d[1] as usize);
        let body = d.get(2..2 + len)?;
        d = &d[2 + len..];
        Some((id, body))
    })
}

/// The first element with `id`.
pub fn element(ies: &[u8], id: u8) -> Option<&[u8]> {
    elements(ies).find(|(i, _)| *i == id).map(|(_, b)| b)
}

/// The WMM parameter element (vendor 00:50:f2, type 2, subtype 1).
pub fn wmm_parameters(ies: &[u8]) -> Option<&[u8]> {
    elements(ies).find(|(i, b)| *i == 0xdd && b.len() >= 24 && b[..5] == [0x00, 0x50, 0xf2, 2, 1]).map(|(_, b)| b)
}

/// A station that answers on the air: an access point found by a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bss {
    /// BSSID.
    pub bssid: Mac,
    /// Channel the frame was heard on (from the element if it names one).
    pub channel: u8,
    /// Capability field.
    pub capability: u16,
    /// Beacon interval (TU).
    pub beacon_interval: u16,
    /// The elements.
    pub ies: Vec<u8>,
    /// Signal in dBm.
    pub signal_dbm: i8,
}

impl Bss {
    /// The SSID (empty for a hidden network).
    pub fn ssid(&self) -> &[u8] {
        element(&self.ies, 0).unwrap_or(&[])
    }

    /// The RSN element's body, if the network is WPA2/WPA3.
    pub fn rsn(&self) -> Option<&[u8]> {
        element(&self.ies, 48)
    }

    /// Basic rates as the firmware's bitmaps `(cck, ofdm)`.
    pub fn basic_rates(&self) -> (u32, u32) {
        let (mut cck, mut ofdm) = (0u32, 0u32);
        for id in [1u8, 50] {
            for r in element(&self.ies, id).unwrap_or(&[]).iter().filter(|r| *r & 0x80 != 0) {
                match r & 0x7f {
                    2 => cck |= 1,
                    4 => cck |= 2,
                    11 => cck |= 4,
                    22 => cck |= 8,
                    12 => ofdm |= 1,
                    18 => ofdm |= 2,
                    24 => ofdm |= 4,
                    36 => ofdm |= 8,
                    48 => ofdm |= 16,
                    72 => ofdm |= 32,
                    96 => ofdm |= 64,
                    108 => ofdm |= 128,
                    _ => {}
                }
            }
        }
        (cck, ofdm)
    }

    /// DTIM period from the TIM element (1 if absent).
    pub fn dtim_period(&self) -> u8 {
        element(&self.ies, 5).and_then(|t| t.get(1).copied()).filter(|p| *p > 0).unwrap_or(1)
    }
}

/// A beacon or probe response heard on `channel` with `signal_dbm`.
pub fn parse_bss(frame: &[u8], channel: u8, signal_dbm: i8) -> Option<Bss> {
    let fc = get16(frame, 0);
    if fc & 0x00fc != FC_BEACON && fc & 0x00fc != FC_PROBE_RESP {
        return None;
    }
    if frame.len() < 36 {
        return None;
    }
    let mut bssid = [0u8; 6];
    bssid.copy_from_slice(&frame[16..22]);
    let ies = frame[36..].to_vec();
    let channel = element(&ies, 3).and_then(|d| d.first().copied()).unwrap_or(channel);
    Some(Bss { bssid, channel, capability: get16(frame, 34), beacon_interval: get16(frame, 32), ies, signal_dbm })
}

pub(crate) fn mgmt_header(fc: u16, da: Mac, sa: Mac, bssid: Mac, seq: u16) -> Vec<u8> {
    let mut f = Vec::with_capacity(256);
    f.extend_from_slice(&fc.to_le_bytes());
    f.extend_from_slice(&[0, 0]);
    f.extend_from_slice(&da);
    f.extend_from_slice(&sa);
    f.extend_from_slice(&bssid);
    f.extend_from_slice(&(seq << 4).to_le_bytes());
    f
}

/// Authentication algorithm: open system.
pub const AUTH_OPEN: u16 = 0;
/// Authentication algorithm: SAE (WPA3-Personal).
pub const AUTH_SAE: u16 = 3;
/// Frame control: management, action.
pub const FC_ACTION: u16 = 0x00d0;
/// Frame control bit: protected frame.
pub const FC_PROTECTED: u16 = 0x4000;

/// An authentication frame: algorithm, transaction, status and the fields that follow them.
pub fn auth(bssid: Mac, sa: Mac, seq: u16, algorithm: u16, transaction: u16, status: u16, body: &[u8]) -> Vec<u8> {
    let mut f = mgmt_header(FC_AUTH, bssid, sa, bssid, seq);
    for v in [algorithm, transaction, status] {
        f.extend_from_slice(&v.to_le_bytes());
    }
    f.extend_from_slice(body);
    f
}

/// Open-system authentication request (transaction 1).
pub fn auth_open(bssid: Mac, sa: Mac, seq: u16) -> Vec<u8> {
    auth(bssid, sa, seq, AUTH_OPEN, 1, 0, &[])
}

/// Deauthentication with `reason`; `protected`: sent encrypted (management frame protection).
pub fn deauth(bssid: Mac, sa: Mac, seq: u16, reason: u16, protected: bool) -> Vec<u8> {
    let fc = FC_DEAUTH | if protected { FC_PROTECTED } else { 0 };
    let mut f = mgmt_header(fc, bssid, sa, bssid, seq);
    f.extend_from_slice(&reason.to_le_bytes());
    f
}

/// The answer to an SA Query request (protected action frame, category 8) with its transaction id.
pub fn sa_query_response(bssid: Mac, sa: Mac, seq: u16, id: [u8; 2]) -> Vec<u8> {
    let mut f = mgmt_header(FC_ACTION | FC_PROTECTED, bssid, sa, bssid, seq);
    f.extend_from_slice(&[8, 1, id[0], id[1]]);
    f
}

/// SA Query request (protected): asks the access point whether the association still stands.
pub fn sa_query_ask(bssid: Mac, sa: Mac, seq: u16, id: [u8; 2]) -> Vec<u8> {
    let mut f = mgmt_header(FC_ACTION | FC_PROTECTED, bssid, sa, bssid, seq);
    f.extend_from_slice(&[8, 0, id[0], id[1]]);
    f
}

/// The transaction id of an SA Query response in the body of an action frame.
pub fn sa_query_answer(body: &[u8]) -> Option<[u8; 2]> {
    match body {
        [8, 1, a, b, ..] => Some([*a, *b]),
        _ => None,
    }
}

/// The transaction id of an SA Query request in the body of an action frame.
pub fn sa_query_request(body: &[u8]) -> Option<[u8; 2]> {
    match body {
        [8, 0, a, b, ..] => Some([*a, *b]),
        _ => None,
    }
}

/// What an association request carries besides the addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssocParams<'a> {
    /// SSID.
    pub ssid: &'a [u8],
    /// Channel of the access point.
    pub channel: u8,
    /// The supplicant's RSN element (whole element, id and length included), if secured.
    pub rsn: Option<&'a [u8]>,
    /// The access point uses WMM: announce a QoS station.
    pub wmm: bool,
    /// The access point allows short slots (2.4 GHz).
    pub short_slot: bool,
    /// The own HT Capabilities element (whole), for an HT access point with WMM.
    pub ht: Option<&'a [u8]>,
    /// The own VHT Capabilities element (whole), for a VHT access point in the 5 GHz band.
    pub vht: Option<&'a [u8]>,
}

/// Association request.
pub fn assoc_request(bssid: Mac, sa: Mac, seq: u16, p: &AssocParams<'_>) -> Vec<u8> {
    let mut f = mgmt_header(FC_ASSOC_REQ, bssid, sa, bssid, seq);
    let mut cap: u16 = 0x0001; // ESS
    if p.rsn.is_some() {
        cap |= 0x0010; // privacy
    }
    if p.short_slot {
        cap |= 0x0400;
    }
    f.extend_from_slice(&cap.to_le_bytes());
    f.extend_from_slice(&10u16.to_le_bytes()); // listen interval
    f.push(0);
    f.push(p.ssid.len().min(32) as u8);
    f.extend_from_slice(&p.ssid[..p.ssid.len().min(32)]);
    if crate::Band::of_channel(p.channel) == crate::Band::B24 {
        f.extend_from_slice(&RATES_24);
        f.extend_from_slice(&EXT_RATES_24);
    } else {
        f.extend_from_slice(&RATES_5);
    }
    if let Some(rsn) = p.rsn {
        f.extend_from_slice(rsn);
    }
    if let Some(ht) = p.ht {
        f.extend_from_slice(ht);
    }
    if let Some(vht) = p.vht {
        f.extend_from_slice(vht);
    }
    if p.wmm {
        f.extend_from_slice(&WMM_INFO);
    }
    f
}

/// Answer of the access point to authentication or association.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mgmt {
    /// Authentication: algorithm, transaction number and status.
    Auth {
        /// sender
        from: Mac,
        /// algorithm (0 open system, 3 SAE)
        algorithm: u16,
        /// transaction sequence
        transaction: u16,
        /// status code (0 success)
        status: u16,
    },
    /// Association response: status, association id, elements.
    AssocResp {
        /// sender
        from: Mac,
        /// status code (0 success)
        status: u16,
        /// association id (bits 14-15 cleared)
        aid: u16,
        /// elements (rates, WMM parameters)
        ies: Vec<u8>,
    },
    /// Deauthentication or disassociation: reason.
    Leave {
        /// sender
        from: Mac,
        /// reason code
        reason: u16,
    },
}

/// Parses a management frame addressed to us (authentication, association response, leaving).
pub fn parse_mgmt(frame: &[u8]) -> Option<Mgmt> {
    if frame.len() < 24 {
        return None;
    }
    let mut from = [0u8; 6];
    from.copy_from_slice(&frame[10..16]);
    let body = &frame[24..];
    match get16(frame, 0) & 0x00fc {
        FC_AUTH if body.len() >= 6 => Some(Mgmt::Auth { from, algorithm: get16(body, 0), transaction: get16(body, 2), status: get16(body, 4) }),
        FC_ASSOC_RESP if body.len() >= 6 => {
            Some(Mgmt::AssocResp { from, status: get16(body, 2), aid: get16(body, 4) & 0x3fff, ies: body[6..].to_vec() })
        }
        FC_DEAUTH | FC_DISASSOC if body.len() >= 2 => Some(Mgmt::Leave { from, reason: get16(body, 0) }),
        _ => None,
    }
}

/// EDCA parameters of the four access categories from a WMM parameter element, in the firmware's
/// order (background, best effort, video, voice).
pub fn wmm_edca(wmm: &[u8]) -> Option<[crate::cmd::Ac; 4]> {
    if wmm.len() < 24 {
        return None;
    }
    let mut out = [crate::cmd::Ac::DEFAULT; 4];
    for rec in wmm[8..24].chunks(4) {
        let aci = (rec[0] >> 5) & 3; // 0 BE, 1 BK, 2 VI, 3 VO
        let slot = match aci {
            0 => 1,
            1 => 0,
            2 => 2,
            _ => 3,
        };
        out[slot] = crate::cmd::Ac {
            cw_min: (1u16 << (rec[1] & 0x0f)) - 1,
            cw_max: (1u16 << (rec[1] >> 4)) - 1,
            aifsn: rec[0] & 0x0f,
            txop_us: u16::from_le_bytes([rec[2], rec[3]]).saturating_mul(32),
        };
    }
    Some(out)
}

/// Length of the 802.11 header of a data frame (QoS adds two bytes).
pub fn data_header_len(fc: u16) -> usize {
    if fc & 0x0080 != 0 {
        26
    } else {
        24
    }
}

/// Ethernet frame → QoS data frame to the access point. Returns the header (26 bytes) and the body
/// (LLC/SNAP, type, payload); the driver puts two padding bytes between them.
pub fn to_80211(eth: &[u8], bssid: Mac, protected: bool, seq: u16) -> Option<(Vec<u8>, Vec<u8>)> {
    if eth.len() < 14 {
        return None;
    }
    let fc: u16 = 0x0088 | 0x0100 | if protected { 0x4000 } else { 0 };
    let mut h = Vec::with_capacity(26);
    h.extend_from_slice(&fc.to_le_bytes());
    h.extend_from_slice(&[0, 0]);
    h.extend_from_slice(&bssid);
    h.extend_from_slice(&eth[6..12]);
    h.extend_from_slice(&eth[0..6]);
    h.extend_from_slice(&(seq << 4).to_le_bytes());
    h.extend_from_slice(&[0, 0]); // QoS control: TID 0, normal ack
    let mut body = Vec::with_capacity(eth.len() - 6);
    body.extend_from_slice(&SNAP);
    body.extend_from_slice(&eth[12..]);
    Some((h, body))
}

/// A received data frame from the access point (`header`, `body` after any security header) →
/// Ethernet frame. `split`: one subframe of an A-MSDU the hardware already split up (its header
/// still says A-MSDU; the body is the subframe's LLC/SNAP and payload, as Linux `iwlmvm` reads it).
pub fn from_80211(header: &[u8], body: &[u8], split: bool) -> Option<Vec<u8>> {
    let fc = get16(header, 0);
    if header.len() < 24 || fc & 0x000c != 0x0008 || fc & 0x0300 != 0x0200 {
        return None; // not data, or not from the distribution system
    }
    if fc & 0x0040 != 0 {
        return None; // null function: no data
    }
    if !split && fc & 0x0080 != 0 && header.get(24).is_some_and(|q| q & 0x80 != 0) {
        return None; // an A-MSDU the hardware did not split: not taken apart here
    }
    if body.len() < 8 || body[..6] != SNAP {
        return None;
    }
    let mut eth = Vec::with_capacity(body.len() + 6);
    eth.extend_from_slice(&header[4..10]); // destination: address 1
    eth.extend_from_slice(&header[16..22]); // source: address 3
    eth.extend_from_slice(&body[6..]);
    Some(eth)
}

/// The Ethernet type of a received data body (after the security header).
pub fn ethertype(body: &[u8]) -> Option<u16> {
    (body.len() >= 8 && body[..6] == SNAP).then(|| u16::from_be_bytes([body[6], body[7]]))
}

/// Whether our own RSN element (whole: id and length first) demands protected management frames.
pub fn rsn_wants_mfp(rsn: &[u8]) -> bool {
    // version, group cipher, then two lists with their counts, then the capabilities
    let count = |at: usize| {
        let c = rsn.get(at..at + 2)?;
        Some(usize::from(u16::from_le_bytes([c[0], c[1]])))
    };
    let caps = || {
        let akms = 10 + 4 * count(8)?;
        let caps = akms + 2 + 4 * count(akms)?;
        rsn.get(caps).copied()
    };
    rsn.first() == Some(&48) && caps().is_some_and(|c| c & 0x40 != 0)
}
