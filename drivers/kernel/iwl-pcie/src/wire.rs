//! The WLAN bridge between the kernel and the driver process `ultar-wlantreiber`: what nl80211 in
//! the kernel (`genl.rs`) asks of the card, what the process answers, and what it reports without
//! being asked. The frames themselves cross the frame bridge of the device handle like those of a
//! wired card; only the station's management goes this way.
//!
//! A request is `[id: u32][op: u8][fields]`, an answer `[id: u32][0: ok | 1: error][payload]`, an
//! event `[kind: u8][fields]`; numbers little-endian, byte strings with a `u16` length in front.
//! Both sides decode what the other sent and refuse anything that does not parse to the end – the
//! kernel treats the process's answers like frames from the air.

use crate::dev::Event;
use crate::host::{Order, Seen};
use crate::wish::Wish;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_iwl::frame::Bss;
use ultar_iwl::regulatory::Rules;
use ultar_iwl::Mac;

/// Longest request, answer or event either side takes (a scan list of about 40 access points): the
/// length travels in the 16 bits above the buffer address of an `ioctl` argument.
pub const MAX_RECORD: usize = 0xffff;

/// What nl80211 asks of the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Mac,
    Scan,
    ScanResults,
    Connect { bssid: Mac, ssid: Vec<u8>, rsn: Option<Vec<u8>> },
    Authenticate { bssid: Mac, algorithm: u16, transaction: u16, status: u16, body: Vec<u8> },
    Associate { bssid: Mac, ssid: Vec<u8>, rsn: Option<Vec<u8>>, mfp: bool },
    Disconnect { reason: u16 },
    SendEapol { to: Mac, encrypt: bool, frame: Vec<u8> },
    InstallKey { group: bool, idx: u8, rsc: u64, key: Vec<u8> },
    Authorize,
    Link,
    Text,
    /// The card as an access point.
    Host(Order),
    /// Who is a guest of it.
    Guests,
    /// Save power, keep to the rules of the country.
    Wish(Wish),
    /// The rules of the country, if the card keeps to them.
    Rules,
}

/// What the process answers (an error is a line of text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Done,
    Mac(Mac),
    Bss(Vec<Bss>),
    Link(Option<(Mac, u8, i8)>),
    Text(String),
    Guests(Vec<Seen>),
    Rules(Option<Rules>),
}

mod host;
mod rules;

struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn raw(&mut self, v: &[u8]) -> &mut Self {
        self.0.extend_from_slice(v);
        self
    }
    /// A byte string, cut at `u16::MAX` (nothing the bridge carries is that long).
    fn bytes(&mut self, v: &[u8]) -> &mut Self {
        let v = &v[..v.len().min(u16::MAX as usize)];
        self.u16(v.len() as u16).raw(v)
    }
    fn opt(&mut self, v: Option<&[u8]>) -> &mut Self {
        match v {
            Some(v) => self.u8(1).bytes(v),
            None => self.u8(0),
        }
    }
}

struct R<'a>(&'a [u8]);

impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn flag(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn mac(&mut self) -> Option<Mac> {
        self.take(6)?.try_into().ok()
    }
    fn bytes(&mut self) -> Option<Vec<u8>> {
        let n = self.u16()? as usize;
        Some(self.take(n)?.to_vec())
    }
    fn opt(&mut self) -> Option<Option<Vec<u8>>> {
        Some(if self.flag()? { Some(self.bytes()?) } else { None })
    }
    /// The value, if nothing is left over.
    fn end<T>(&self, v: T) -> Option<T> {
        self.0.is_empty().then_some(v)
    }
}

/// A request as the kernel hands it to the process.
pub fn encode_request(id: u32, r: &Request) -> Vec<u8> {
    let mut w = W(Vec::new());
    w.u32(id);
    match r {
        Request::Mac => w.u8(1),
        Request::Scan => w.u8(2),
        Request::ScanResults => w.u8(3),
        Request::Connect { bssid, ssid, rsn } => w.u8(4).raw(bssid).bytes(ssid).opt(rsn.as_deref()),
        Request::Authenticate { bssid, algorithm, transaction, status, body } => {
            w.u8(5).raw(bssid).u16(*algorithm).u16(*transaction).u16(*status).bytes(body)
        }
        Request::Associate { bssid, ssid, rsn, mfp } => w.u8(6).raw(bssid).bytes(ssid).opt(rsn.as_deref()).u8(*mfp as u8),
        Request::Disconnect { reason } => w.u8(7).u16(*reason),
        Request::SendEapol { to, encrypt, frame } => w.u8(8).raw(to).u8(*encrypt as u8).bytes(frame),
        Request::InstallKey { group, idx, rsc, key } => w.u8(9).u8(*group as u8).u8(*idx).u64(*rsc).bytes(key),
        Request::Authorize => w.u8(10),
        Request::Link => w.u8(11),
        Request::Text => w.u8(12),
        Request::Host(order) => {
            host::put_order(w.u8(13), order);
            &mut w
        }
        Request::Guests => w.u8(14),
        Request::Wish(wish) => w.u8(15).u8(wish.bits()),
        Request::Rules => w.u8(16),
    };
    w.0
}

/// A request read back; `None`: not one the kernel would send.
pub fn decode_request(b: &[u8]) -> Option<(u32, Request)> {
    let mut r = R(b);
    let id = r.u32()?;
    let req = match r.u8()? {
        1 => Request::Mac,
        2 => Request::Scan,
        3 => Request::ScanResults,
        4 => Request::Connect { bssid: r.mac()?, ssid: r.bytes()?, rsn: r.opt()? },
        5 => Request::Authenticate { bssid: r.mac()?, algorithm: r.u16()?, transaction: r.u16()?, status: r.u16()?, body: r.bytes()? },
        6 => Request::Associate { bssid: r.mac()?, ssid: r.bytes()?, rsn: r.opt()?, mfp: r.flag()? },
        7 => Request::Disconnect { reason: r.u16()? },
        8 => Request::SendEapol { to: r.mac()?, encrypt: r.flag()?, frame: r.bytes()? },
        9 => Request::InstallKey { group: r.flag()?, idx: r.u8()?, rsc: r.u64()?, key: r.bytes()? },
        10 => Request::Authorize,
        11 => Request::Link,
        12 => Request::Text,
        13 => Request::Host(host::get_order(&mut r)?),
        14 => Request::Guests,
        15 => Request::Wish(Wish::from_bits(r.u8()?)?),
        16 => Request::Rules,
        _ => return None,
    };
    r.end((id, req))
}

fn put_bss(w: &mut W, b: &Bss) {
    w.raw(&b.bssid).u8(b.channel).u16(b.capability).u16(b.beacon_interval).u8(b.signal_dbm as u8).bytes(&b.ies);
}

fn get_bss(r: &mut R) -> Option<Bss> {
    Some(Bss { bssid: r.mac()?, channel: r.u8()?, capability: r.u16()?, beacon_interval: r.u16()?, signal_dbm: r.u8()? as i8, ies: r.bytes()? })
}

/// The process's answer to request `id`.
pub fn encode_answer(id: u32, a: &Result<Answer, String>) -> Vec<u8> {
    let mut w = W(Vec::new());
    w.u32(id);
    match a {
        Err(e) => {
            w.u8(1).bytes(e.as_bytes());
        }
        Ok(a) => {
            w.u8(0);
            match a {
                Answer::Done => w.u8(0),
                Answer::Mac(m) => w.u8(1).raw(m),
                Answer::Bss(list) => {
                    w.u8(2).u16(list.len().min(u16::MAX as usize) as u16);
                    list.iter().take(u16::MAX as usize).for_each(|b| put_bss(&mut w, b));
                    &mut w
                }
                Answer::Link(None) => w.u8(3).u8(0),
                Answer::Link(Some((m, ch, sig))) => w.u8(3).u8(1).raw(m).u8(*ch).u8(*sig as u8),
                Answer::Text(t) => w.u8(4).bytes(t.as_bytes()),
                Answer::Guests(list) => {
                    host::put_guests(w.u8(5), list);
                    &mut w
                }
                Answer::Rules(r) => {
                    rules::put(w.u8(6), r.as_ref());
                    &mut w
                }
            };
        }
    }
    w.0
}

/// An answer read back; `None`: it does not parse (the kernel then counts it as no answer).
pub fn decode_answer(b: &[u8]) -> Option<(u32, Result<Answer, String>)> {
    let mut r = R(b);
    let id = r.u32()?;
    if r.flag()? {
        let e = String::from_utf8_lossy(&r.bytes()?).into_owned();
        return r.end((id, Err(e)));
    }
    let a = match r.u8()? {
        0 => Answer::Done,
        1 => Answer::Mac(r.mac()?),
        2 => {
            let n = r.u16()? as usize;
            let mut v = Vec::new();
            for _ in 0..n {
                v.push(get_bss(&mut r)?);
            }
            Answer::Bss(v)
        }
        3 => Answer::Link(if r.flag()? { Some((r.mac()?, r.u8()?, r.u8()? as i8)) } else { None }),
        4 => Answer::Text(String::from_utf8_lossy(&r.bytes()?).into_owned()),
        5 => Answer::Guests(host::get_guests(&mut r)?),
        6 => Answer::Rules(rules::get(&mut r)?),
        _ => return None,
    };
    r.end((id, Ok(a)))
}

/// An event of the station for nl80211.
pub fn encode_event(e: &Event) -> Vec<u8> {
    let mut w = W(Vec::new());
    match e {
        Event::ScanDone => w.u8(1),
        Event::Disconnected { reason, by_ap } => w.u8(2).u16(*reason).u8(*by_ap as u8),
        Event::Eapol { from, frame } => w.u8(3).raw(from).bytes(frame),
        Event::AuthFrame { frame } => w.u8(4).bytes(frame),
        Event::Heard { signal_dbm, frame } => w.u8(5).u8(*signal_dbm as u8).bytes(frame),
        Event::Stray { from } => w.u8(6).raw(from),
    };
    w.0
}

/// An event read back; `None`: it does not parse.
pub fn decode_event(b: &[u8]) -> Option<Event> {
    let mut r = R(b);
    let e = match r.u8()? {
        1 => Event::ScanDone,
        2 => Event::Disconnected { reason: r.u16()?, by_ap: r.flag()? },
        3 => Event::Eapol { from: r.mac()?, frame: r.bytes()? },
        4 => Event::AuthFrame { frame: r.bytes()? },
        5 => Event::Heard { signal_dbm: r.u8()? as i8, frame: r.bytes()? },
        6 => Event::Stray { from: r.mac()? },
        _ => return None,
    };
    r.end(e)
}

/// The strongest access points whose answer fits into one record.
pub fn fitting(mut list: Vec<Bss>) -> Vec<Bss> {
    list.sort_by_key(|b| core::cmp::Reverse(b.signal_dbm));
    let mut room = MAX_RECORD - 16;
    list.retain(|b| {
        let n = 14 + b.ies.len().min(u16::MAX as usize);
        let keep = n <= room;
        if keep {
            room -= n;
        }
        keep
    });
    list
}

/// Carries out a request on the card of this process (`dev`'s functions, as in the kernel).
pub fn execute(req: Request) -> Result<Answer, String> {
    use crate::dev;
    let no_wifi = || String::from("no wifi");
    match req {
        Request::Mac => dev::mac().map(Answer::Mac).ok_or_else(no_wifi),
        Request::Scan => dev::scan().map(|_| Answer::Done),
        Request::ScanResults => Ok(Answer::Bss(fitting(dev::scan_results()))),
        Request::Connect { bssid, ssid, rsn } => dev::connect(bssid, &ssid, rsn.as_deref()).map(|_| Answer::Done),
        Request::Authenticate { bssid, algorithm, transaction, status, body } => {
            dev::authenticate(bssid, algorithm, transaction, status, &body).map(|_| Answer::Done)
        }
        Request::Associate { bssid, ssid, rsn, mfp } => dev::associate(bssid, &ssid, rsn.as_deref(), mfp).map(|_| Answer::Done),
        Request::Disconnect { reason } => {
            dev::disconnect(reason);
            Ok(Answer::Done)
        }
        Request::SendEapol { to, encrypt, frame } => dev::send_eapol(to, &frame, encrypt).map(|_| Answer::Done),
        Request::InstallKey { group, idx, rsc, key } => dev::install_key(group, idx, &key, rsc).map(|_| Answer::Done),
        Request::Authorize => dev::authorize().map(|_| Answer::Done),
        Request::Link => Ok(Answer::Link(dev::link())),
        Request::Text => Ok(Answer::Text(dev::text())),
        Request::Host(order) => crate::host::order(order).map(|_| Answer::Done),
        Request::Guests => Ok(Answer::Guests(crate::host::guests())),
        Request::Wish(wish) => crate::wish::wish(wish).map(|_| Answer::Done),
        Request::Rules => Ok(Answer::Rules(crate::wish::rules())),
    }
}

#[cfg(test)]
mod tests;
