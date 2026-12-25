//! The management frames of an access point (IEEE 802.11-2016 9.3.3, 9.4): what it sends, and
//! what it reads of a station's. Whatever a station sends is hostile: lengths are checked, and
//! what does not fit is no frame.

use crate::ie;
use crate::Mac;

/// Frame control, without flags.
mod fc {
    pub const ASSOC_REQ: u16 = 0x0000;
    pub const ASSOC_RESP: u16 = 0x0010;
    pub const REASSOC_REQ: u16 = 0x0020;
    pub const REASSOC_RESP: u16 = 0x0030;
    pub const PROBE_REQ: u16 = 0x0040;
    pub const PROBE_RESP: u16 = 0x0050;
    pub const BEACON: u16 = 0x0080;
    pub const DISASSOC: u16 = 0x00a0;
    pub const AUTH: u16 = 0x00b0;
    pub const DEAUTH: u16 = 0x00c0;
    pub const ACTION: u16 = 0x00d0;
    /// The body came under the station's key.
    pub const PROTECTED: u16 = 0x4000;
    pub const KIND: u16 = 0x00fc;
}

/// Every station.
pub const EVERYBODY: Mac = [0xff; 6];
/// Header of a management frame.
const HEADER: usize = 24;
/// Category of the SA Query frames.
const SA_QUERY: u8 = 8;

/// Element ids.
mod id {
    pub const RATES: u8 = 1;
    pub const CHANNEL: u8 = 3;
    pub const ERP: u8 = 42;
    pub const HT_CAP: u8 = 45;
    pub const MORE_RATES: u8 = 50;
    pub const TIMEOUT: u8 = 56;
    pub const HT_OP: u8 = 61;
    pub const VHT_CAP: u8 = 191;
    pub const VHT_OP: u8 = 192;
}

/// What the access point may do beside 802.11a/g, as the driver says it of the band.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Speed {
    /// Body of the HT Capabilities element (802.11n).
    pub ht: Option<[u8; 26]>,
    /// Body of the VHT Capabilities element (802.11ac).
    pub vht: Option<[u8; 12]>,
    /// Secondary channel of a 40 MHz network: 1 above, -1 below, 0 none.
    pub secondary: i8,
    /// Centre channel of an 80 MHz network (0: not that wide).
    pub centre: u8,
}

/// The network of the access point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    /// Address of the access point.
    pub bssid: Mac,
    /// Its name (1–32 bytes).
    pub ssid: Vec<u8>,
    /// Channel number (up to 14: 2.4 GHz).
    pub channel: u8,
    /// Beacon interval (TU).
    pub interval: u16,
    /// The RSN element, whole ([`crate::wpa::rsn::Offer::element`]).
    pub rsn: Vec<u8>,
    /// What it can beside the plain rates.
    pub speed: Speed,
}

/// A beacon as a driver takes it: what stands before and behind the traffic map (TIM), which the
/// driver writes itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beacon {
    /// Header, timestamp and the elements before the TIM.
    pub head: Vec<u8>,
    /// The elements after it.
    pub tail: Vec<u8>,
}

fn put(e: &mut Vec<u8>, id: u8, body: &[u8]) {
    e.push(id);
    e.push(body.len() as u8);
    e.extend_from_slice(body);
}

/// A frame of the access point `from` to `to`.
fn header(kind: u16, to: Mac, from: Mac) -> Vec<u8> {
    let mut f = Vec::with_capacity(320);
    f.extend_from_slice(&kind.to_le_bytes());
    f.extend_from_slice(&[0, 0]);
    f.extend_from_slice(&to);
    f.extend_from_slice(&from);
    f.extend_from_slice(&from);
    f.extend_from_slice(&[0, 0]); // the driver counts the sequence
    f
}

/// How the four kinds of traffic get the air (WMM parameters of an access point): best effort,
/// background, video, voice.
const WMM: [u8; 24] = [
    0x00, 0x50, 0xf2, 2, 1, 1, 0, 0, 0x03, 0xa4, 0, 0, 0x27, 0xa4, 0, 0, 0x42, 0x43, 0x5e, 0, 0x62,
    0x32, 0x2f, 0,
];

impl Network {
    fn low(&self) -> bool {
        self.channel <= 14
    }

    /// Rates (the basic ones marked) in the two elements they are said in.
    fn rates(&self) -> (&'static [u8], &'static [u8]) {
        match self.low() {
            true => (
                &[0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24],
                &[0x30, 0x48, 0x60, 0x6c],
            ),
            false => (&[0x8c, 0x12, 0x98, 0x24, 0xb0, 0x48, 0x60, 0x6c], &[]),
        }
    }

    fn capability(&self) -> u16 {
        // ESS, privacy; at 2.4 GHz short preamble and short slots
        0x0011 | if self.low() { 0x0420 } else { 0 }
    }

    /// What this network can beside the plain rates: capabilities, then how its channel lies.
    fn speed(&self, e: &mut Vec<u8>) {
        let s = &self.speed;
        let Some(ht) = &s.ht else { return };
        put(e, id::HT_CAP, ht);
        let mut op = [0u8; 22];
        op[0] = self.channel;
        op[1] = match s.secondary {
            1 => 1 | 4,
            -1 => 3 | 4,
            _ => 0,
        };
        put(e, id::HT_OP, &op);
        let Some(vht) = &s.vht else { return };
        put(e, id::VHT_CAP, vht);
        let width = u8::from(s.centre != 0);
        // (one stream up to MCS 7 is what every member must do)
        put(e, id::VHT_OP, &[width, s.centre, 0, 0xfc, 0xff]);
    }

    fn behind(&self) -> Vec<u8> {
        let mut e = Vec::with_capacity(160);
        if self.low() {
            put(&mut e, id::ERP, &[0]);
            put(&mut e, id::MORE_RATES, self.rates().1);
        }
        e.extend_from_slice(&self.rsn);
        self.speed(&mut e);
        put(&mut e, ie::VENDOR, &WMM);
        e
    }

    /// Timestamp, interval, capabilities, and the elements before the traffic map.
    fn front(&self, f: &mut Vec<u8>) {
        f.extend_from_slice(&[0; 8]);
        f.extend_from_slice(&self.interval.to_le_bytes());
        f.extend_from_slice(&self.capability().to_le_bytes());
        put(f, ie::SSID, &self.ssid);
        put(f, id::RATES, self.rates().0);
        if self.low() {
            put(f, id::CHANNEL, &[self.channel]);
        }
    }

    /// The beacon.
    pub fn beacon(&self) -> Beacon {
        let mut head = header(fc::BEACON, EVERYBODY, self.bssid);
        self.front(&mut head);
        Beacon {
            head,
            tail: self.behind(),
        }
    }

    /// The answer to a station that looks around.
    pub fn probe_response(&self, to: Mac) -> Vec<u8> {
        let mut f = header(fc::PROBE_RESP, to, self.bssid);
        self.front(&mut f);
        f.extend_from_slice(&self.behind());
        f
    }

    /// An authentication frame: algorithm, transaction, status, and what follows them.
    pub fn auth(&self, to: Mac, fields: [u16; 3], body: &[u8]) -> Vec<u8> {
        let mut f = header(fc::AUTH, to, self.bssid);
        fields
            .iter()
            .for_each(|v| f.extend_from_slice(&v.to_le_bytes()));
        f.extend_from_slice(body);
        f
    }

    /// The answer to an association request (`again`: to a reassociation). `wait`: how long the
    /// station is to stay away before it asks once more (TU, status 30).
    pub fn assoc_response(
        &self,
        to: Mac,
        (status, aid): (u16, u16),
        again: bool,
        wait: Option<u32>,
    ) -> Vec<u8> {
        let kind = if again {
            fc::REASSOC_RESP
        } else {
            fc::ASSOC_RESP
        };
        let mut f = header(kind, to, self.bssid);
        f.extend_from_slice(&self.capability().to_le_bytes());
        f.extend_from_slice(&status.to_le_bytes());
        f.extend_from_slice(&(aid | if aid == 0 { 0 } else { 0xc000 }).to_le_bytes());
        put(&mut f, id::RATES, self.rates().0);
        if self.low() {
            put(&mut f, id::MORE_RATES, self.rates().1);
        }
        self.speed(&mut f);
        put(&mut f, ie::VENDOR, &WMM);
        if let Some(tu) = wait {
            let mut body = vec![3]; // association comeback time
            body.extend_from_slice(&tu.to_le_bytes());
            put(&mut f, id::TIMEOUT, &body);
        }
        f
    }

    /// The access point sends the station away.
    pub fn deauth(&self, to: Mac, reason: u16) -> Vec<u8> {
        let mut f = header(fc::DEAUTH, to, self.bssid);
        f.extend_from_slice(&reason.to_le_bytes());
        f
    }

    /// "Is it you?" to a station whose frames are protected (to be sent protected).
    pub fn sa_query(&self, to: Mac, number: [u8; 2]) -> Vec<u8> {
        let mut f = header(fc::ACTION, to, self.bssid);
        f.extend_from_slice(&[SA_QUERY, 0, number[0], number[1]]);
        f
    }

    /// The answer to the same question of a station.
    pub fn sa_query_answer(&self, to: Mac, number: [u8; 2]) -> Vec<u8> {
        let mut f = header(fc::ACTION, to, self.bssid);
        f.extend_from_slice(&[SA_QUERY, 1, number[0], number[1]]);
        f
    }
}

/// What a station asks for when it associates.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Wish {
    /// The network's name.
    pub ssid: Vec<u8>,
    /// It was in this network before.
    pub again: bool,
    /// Its capability field and how many beacons it may sleep through.
    pub capability: u16,
    /// See `capability`.
    pub listen: u16,
    /// Its RSN element, whole.
    pub rsn: Option<Vec<u8>>,
    /// The rates it knows.
    pub rates: Vec<u8>,
    /// Bodies of its HT and VHT Capabilities elements.
    pub ht: Option<[u8; 26]>,
    /// See `ht`.
    pub vht: Option<[u8; 12]>,
    /// It knows the four kinds of traffic (WMM).
    pub qos: bool,
}

/// What a station's frame says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// It looks for this network or for any (`true`).
    Probe,
    /// Authentication: algorithm, transaction, status, and what follows.
    Auth([u16; 3], Vec<u8>),
    /// Association.
    Assoc(Box<Wish>),
    /// It leaves, with this reason.
    Leave(u16),
    /// SA Query: the question, or the answer to one of this side.
    Asks([u8; 2]),
    /// See `Asks`.
    Answers([u8; 2]),
}

/// A station's frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    /// The station.
    pub from: Mac,
    /// It came under the station's key.
    pub protected: bool,
    /// What it says.
    pub said: Said,
}

fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*b.get(at..)?.first_chunk::<2>()?))
}

fn body_of<const N: usize>(ies: &[u8], id: u8) -> Option<[u8; N]> {
    let (_, body) = ie::elements(ies).find(|(i, _)| *i == id)?;
    body.first_chunk::<N>().copied()
}

fn wish(body: &[u8], again: bool) -> Option<Wish> {
    // (a station that comes from another access point names it first)
    let ies = body.get(if again { 10 } else { 4 }..)?;
    let rates = |id| {
        ie::elements(ies)
            .find(|(i, _)| *i == id)
            .map_or(&[][..], |(_, b)| b)
    };
    let wmm = |(i, b): (u8, &[u8])| i == ie::VENDOR && b.starts_with(&[0x00, 0x50, 0xf2, 2, 0]);
    Some(Wish {
        ssid: ie::ssid(ies)?,
        again,
        capability: le16(body, 0)?,
        listen: le16(body, 2)?,
        rsn: ie::find_raw(ies, ie::RSN),
        rates: [rates(id::RATES), rates(id::MORE_RATES)].concat(),
        ht: body_of(ies, id::HT_CAP),
        vht: body_of(ies, id::VHT_CAP),
        qos: ie::elements(ies).any(wmm),
    })
}

impl Network {
    /// Reads a frame of a station; `None`: none for this network, or none that means something.
    pub fn read(&self, frame: &[u8]) -> Option<Heard> {
        let control = le16(frame, 0)?;
        let mac = |at: usize| frame.get(at..)?.first_chunk::<6>().copied();
        let (to, from, bssid) = (mac(4)?, mac(10)?, mac(16)?);
        let body = frame.get(HEADER..)?;
        let kind = control & fc::KIND;
        let ours = |a: Mac| a == self.bssid || a == EVERYBODY && kind == fc::PROBE_REQ;
        // (a group is no station, and nobody else is this access point)
        if !ours(to) || !ours(bssid) || from[0] & 1 != 0 || from == self.bssid {
            return None;
        }
        let said = match kind {
            fc::PROBE_REQ => {
                let name = ie::ssid(body)?;
                (name.is_empty() || name == self.ssid).then_some(Said::Probe)?
            }
            fc::AUTH => {
                let fields = [le16(body, 0)?, le16(body, 2)?, le16(body, 4)?];
                Said::Auth(fields, body[6..].to_vec())
            }
            fc::ASSOC_REQ => Said::Assoc(Box::new(wish(body, false)?)),
            fc::REASSOC_REQ => Said::Assoc(Box::new(wish(body, true)?)),
            fc::DEAUTH | fc::DISASSOC => Said::Leave(le16(body, 0)?),
            fc::ACTION => match body {
                [SA_QUERY, 0, a, b, ..] => Said::Asks([*a, *b]),
                [SA_QUERY, 1, a, b, ..] => Said::Answers([*a, *b]),
                _ => return None,
            },
            _ => return None,
        };
        Some(Heard {
            from,
            protected: control & fc::PROTECTED != 0,
            said,
        })
    }
}
