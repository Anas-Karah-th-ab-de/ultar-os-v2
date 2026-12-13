//! One connector of a DL3 dock: its own key exchange inside the sealed channel (the dock relays
//! it to the screen side), which yields the key its picture is sealed with, and the screen's EDID.

use super::super::Hc;
use super::ake::{random, Session};
use super::control::{Answer, Channel};
use super::Link;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_dl3::wire::id;
use ultar_dl3::{hdcp, rsa, wire};

/// Key and counter start of a connector's picture stream.
pub(in super::super) struct Video {
    pub key: [u8; 16],
    pub nonce: [u8; 8],
}

/// The id of a connector's content stream (also the `sub` of its records).
pub(super) fn stream_id(connector: u8) -> u16 {
    0x08 | u16::from(connector)
}

/// A record of the connector's exchange: id, sub 0x10, the connector (one-based) at byte 23,
/// the message id at byte 27, `payload` from byte 28 on and random bytes after it (the vendor
/// sends whatever its memory held there).
fn record(len: usize, kind: u16, connector: u8, message: u8, payload: &[u8]) -> Vec<u8> {
    let mut c = alloc::vec![0u8; len];
    c[0..2].copy_from_slice(&kind.to_le_bytes());
    c[2..4].copy_from_slice(&0x10u16.to_le_bytes());
    c[23] = connector + 1;
    c[27] = message;
    c[28..28 + payload.len()].copy_from_slice(payload);
    for b in &mut c[28 + payload.len()..] {
        *b = crate::arch::zufall() as u8;
    }
    c
}

/// The payload of the relayed message `want` among `answers`.
fn pushed(answers: &[Answer], want: u8) -> Option<&[u8]> {
    answers
        .iter()
        .find(|a| a.sub == 0x84 && a.body.len() > 10 && a.body[9] == want)
        .map(|a| &a.body[10..])
}

/// The screen side's `rrx` after the master key went out: it comes within half a second on a
/// cold dock, or not at all without a screen.
fn rrx_of(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    mut answers: Vec<Answer>,
) -> Option<[u8; 8]> {
    let end = crate::arch::uptime_ms() + 500;
    loop {
        if let Some(p) = pushed(&answers, id::AKE_SEND_RRX).filter(|p| p.len() >= 8) {
            return Some(core::array::from_fn(|i| p[i]));
        }
        if crate::arch::uptime_ms() > end {
            return None;
        }
        answers = ch.drain(hc, link, 30);
    }
}

/// Run the connector's exchange and open its stream. `None`: no screen behind it.
pub(super) fn authenticate(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    session: &Session,
    connector: u8,
) -> Result<Option<Video>, String> {
    let (rtx, km, rn, ks, riv): ([u8; 8], [u8; 16], [u8; 8], [u8; 16], [u8; 8]) =
        (random(), random(), random(), random(), random());
    let stream = stream_id(connector);
    ch.send(
        hc,
        link,
        &mut record(48, 0x22, connector, id::AKE_INIT, &rtx),
    )?;
    ch.send(
        hc,
        link,
        &mut record(48, 0x1f, connector, id::TRANSMITTER_INFO, &[0, 6, 2, 0, 2]),
    )?;
    let encrypted = rsa::oaep(&km, &random(), &session.modulus, &session.exponent)
        .ok_or("the dock's key does not take the master key")?;
    let sent = crate::arch::uptime_ms();
    let answers = ch.send(
        hc,
        link,
        &mut record(160, 0x9a, connector, id::AKE_NO_STORED_KM, &encrypted),
    )?;
    let Some(rrx) = rrx_of(hc, link, ch, answers) else {
        announce(hc, link, stream, 6)?;
        return Ok(None);
    };
    // the screen side takes its time for H'; the vendor's driver waits as long before it goes on
    while crate::arch::uptime_ms() < sent + 220 {
        crate::arch::sleep_us(5_000);
    }
    ch.drain(hc, link, 10);
    let kd = hdcp::kd(&km, &rtx, &rrx);
    ch.send(hc, link, &mut record(48, 0x22, connector, id::LC_INIT, &rn))?;
    let mut delivery = [0u8; 24];
    delivery[..16].copy_from_slice(&hdcp::masked_ks(&km, &rtx, &rrx, &rn, &ks));
    delivery[16..].copy_from_slice(&riv);
    ch.send(
        hc,
        link,
        &mut record(64, 0x32, connector, id::SKE_SEND_EKS, &delivery),
    )?;
    let v = hdcp::v(&kd, &session.receivers);
    ch.send(
        hc,
        link,
        &mut record(48, 0x2a, connector, id::REPEATER_ACK, &v[16..]),
    )?;
    // one stream: sequence number 0, count 1, the stream's id
    let mut manage = [0u8; 12];
    manage[4] = 1;
    manage[8..10].copy_from_slice(&stream.to_le_bytes());
    ch.send(
        hc,
        link,
        &mut record(48, 0x26, connector, id::STREAM_MANAGE, &manage),
    )?;
    announce(hc, link, stream, 6)?;
    ch.say(hc, link, 0x14, 0x30, &[])?;
    ch.say(
        hc,
        link,
        0x19,
        0x31,
        &[connector, 0, 0x10, connector * 4, 4],
    )?;
    let mut nonce = riv;
    nonce[7] ^= stream as u8;
    Ok(Some(Video {
        key: hdcp::control_key(&ks),
        nonce,
    }))
}

/// The clear record that announces a stream (`marker` 6) or a picture plane (0) to the dock.
pub(super) fn announce(hc: &mut Hc, link: &mut Link, sub: u16, marker: u16) -> Result<(), String> {
    let mut body = [0u8; 16];
    body[0..2].copy_from_slice(&sub.to_le_bytes());
    body[2..4].copy_from_slice(&marker.to_le_bytes());
    let mut f = Vec::with_capacity(32);
    wire::frame(&mut f, 2, sub, 0, 0, &body);
    link.send(hc, &f)
}

/// The EDID in `answers`, if one of them carries a valid one.
fn edid_in(answers: &[Answer]) -> Option<Vec<u8>> {
    for a in answers {
        let len = usize::from(a.id).saturating_sub(0x14);
        if a.sub == 0x21 && len >= 128 && len % 128 == 0 && a.body.len() >= 22 + 128 {
            let e = &a.body[22..];
            let sum = e[..128].iter().fold(0u8, |s, b| s.wrapping_add(*b));
            if e[..8] == [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0] && sum == 0 {
                return Some(e[..len.min(e.len())].to_vec());
            }
        }
    }
    None
}

/// The EDID of the screen at `connector`: the dock is asked whether it has one (0x15/0x20) and
/// for it (0x15/0x21), again every 300 ms for up to four seconds – a screen behind a converter
/// in the dock takes that long after power-on. What the dock said last is logged if none came.
pub(super) fn edid(
    hc: &mut Hc,
    link: &mut Link,
    ch: &mut Channel,
    connector: u8,
) -> Result<Option<Vec<u8>>, String> {
    let end = crate::arch::uptime_ms() + 4000;
    let mut last = String::new();
    let mut none = 0;
    loop {
        let mut answers = ch.say(hc, link, 0x15, 0x20, &[connector])?;
        answers.extend(ch.say(hc, link, 0x15, 0x21, &[connector])?);
        let round = crate::arch::uptime_ms() + 300;
        loop {
            if let Some(e) = edid_in(&answers) {
                return Ok(Some(e));
            }
            // id 0x14 on the fetch: the dock has no EDID for this connector
            none += answers
                .iter()
                .filter(|a| a.sub == 0x21 && a.id == 0x14)
                .count();
            for a in answers.iter().filter(|a| a.sub == 0x20 || a.sub == 0x21) {
                last = format!("{:#x}/{:#x}({}):", a.id, a.sub, a.body.len());
                for b in a.body.iter().skip(22).take(12) {
                    last += &format!(" {b:02x}");
                }
            }
            if crate::arch::uptime_ms() > round {
                break;
            }
            answers = ch.drain(hc, link, 20);
        }
        if crate::arch::uptime_ms() > end || none >= 10 {
            crate::kprintln!(
                "[dl3] connector {connector}: the dock's last word on the EDID: {last}"
            );
            return Ok(None);
        }
    }
}

/// Maker, name and preferred mode of an EDID, for the log.
pub(super) fn describe_edid(e: &[u8]) -> String {
    let maker = u16::from_be_bytes([e[8], e[9]]);
    let letter = |shift: u16| (b'@' + ((maker >> shift) & 0x1f) as u8) as char;
    let mut name = String::new();
    for d in e[54..126]
        .chunks_exact(18)
        .filter(|d| d[..3] == [0, 0, 0] && d[3] == 0xfc)
    {
        name = d[5..]
            .iter()
            .take_while(|b| **b != b'\n')
            .map(|b| *b as char)
            .collect();
    }
    let t = &e[54..72];
    let clock = u32::from(u16::from_le_bytes([t[0], t[1]])) * 10;
    let (w, h) = (
        u32::from(t[2]) | u32::from(t[4] >> 4) << 8,
        u32::from(t[5]) | u32::from(t[7] >> 4) << 8,
    );
    format!(
        "EDID {} bytes, {}{}{} \"{name}\", preferred {w}x{h} at {clock} kHz",
        e.len(),
        letter(10),
        letter(5),
        letter(0)
    )
}
