//! Target `netproto`: what `ultar-netproto` reads from the network. The flags (first byte) choose:
//!
//! * 0: DHCP – a client fed with a sequence of server messages (and time), every message also
//!   parsed and written again;
//! * 1: WPA – a supplicant fed with a sequence of EAPOL frames; frames may be completed by the
//!   fuzzer as an access point that knows the passphrase would (key data wrapped with the KEK, MIC
//!   with the KCK), so the parsing behind the MIC check is reached too (an evil twin knows the
//!   passphrase of a café network); bit 4 of the flags: SAE key management instead of PSK;
//! * 2: SAE – a commit and confirm exchange with an access point's frames;
//! * 3: the information elements of a scan result and an RSN element.
//!
//! A sequence is `[control u8][length u16 LE][bytes]…`.

use aes_kw::{KeyInit, KwAes128};
use std::net::Ipv4Addr;
use ultar_netproto::dhcp::msg::opt;
use ultar_netproto::dhcp::{Client, Message, MessageType};
use ultar_netproto::ie;
use ultar_netproto::wpa::eapol::{info, KeyFrame};
use ultar_netproto::wpa::rsn::RsnInfo;
use ultar_netproto::wpa::{KeyMgmt, Pmk, Ptk, Sae, Supplicant};
use ultar_netproto::Mac;

const MAC: Mac = [2, 0, 0, 0, 0, 5];
const AP: Mac = [2, 0, 0, 0, 0, 1];
const XID: u32 = 0x1234_5678;
const SNONCE: [u8; 32] = [0x5A; 32];
const PMK: [u8; 32] = [0x11; 32];
/// WPA2-Personal, CCMP for both.
const RSN: [u8; 22] = [
    0x30, 0x14, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2, 0, 0,
];
/// Flag bit: SAE key management in the handshake.
const SAE_MGMT: u8 = 0x10;
/// Control bits of one frame of the handshake: wrap its key data, then compute its MIC.
const WRAP: u8 = 1;
const SIGN: u8 = 2;

/// The pieces of a sequence: (control, bytes).
fn pieces(mut data: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    while data.len() >= 3 && out.len() < 16 {
        let len = usize::from(u16::from_le_bytes([data[1], data[2]])).min(data.len() - 3);
        out.push((data[0], &data[3..3 + len]));
        data = &data[3 + len..];
    }
    out
}

fn sequence(items: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (control, bytes) in items {
        out.push(*control);
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    out
}

fn dhcp(data: &[u8]) {
    let mut client = Client::new(MAC, XID, 0);
    let mut now = 0u64;
    let _ = client.poll(now);
    for (dt, bytes) in pieces(data) {
        now += u64::from(dt) * 250;
        let _ = client.receive(bytes, now);
        let _ = client.poll(now);
        let _ = (client.lease(), client.next_deadline(), client.release());
        if let Ok(m) = Message::parse(bytes) {
            let _ = (
                m.kind(),
                m.option(opt::LEASE),
                m.address(opt::ROUTER),
                m.addresses(opt::DNS),
                m.seconds(opt::T1),
            );
            let _ = Message::parse(&m.to_bytes());
        }
    }
}

/// A server's answer to this client.
fn reply(kind: MessageType) -> Vec<u8> {
    let options = vec![
        (opt::TYPE, vec![kind as u8]),
        (opt::SERVER, vec![192, 168, 7, 1]),
        (opt::MASK, vec![255, 255, 255, 0]),
        (opt::ROUTER, vec![192, 168, 7, 1]),
        (opt::DNS, vec![192, 168, 7, 1, 9, 9, 9, 9]),
        (opt::LEASE, 600u32.to_be_bytes().to_vec()),
    ];
    let m = Message {
        op: 2,
        xid: XID,
        flags: 0,
        ciaddr: Ipv4Addr::UNSPECIFIED,
        yiaddr: Ipv4Addr::new(192, 168, 7, 50),
        chaddr: MAC,
        options,
    };
    m.to_bytes()
}

/// Wraps `plain` (padded to 8 bytes, at least 16) with `kek`.
fn wrap(kek: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    let mut p = plain.to_vec();
    p.push(0xDD);
    p.resize(p.len().div_ceil(8).max(2) * 8, 0);
    let kek: [u8; 16] = kek.try_into().ok()?;
    let mut out = vec![0u8; p.len() + 8];
    KwAes128::new(&kek.into()).wrap_key(&p, &mut out).ok()?;
    Some(out)
}

fn wpa(flags: u8, data: &[u8]) {
    let mgmt = if flags & SAE_MGMT != 0 {
        KeyMgmt::Sae
    } else {
        KeyMgmt::Psk
    };
    let mut s = Supplicant::new(
        Pmk::from_bytes(PMK),
        AP,
        MAC,
        RSN.to_vec(),
        RSN.to_vec(),
        SNONCE,
    )
    .with_key_mgmt(mgmt);
    let mut anonce = None;
    for (control, bytes) in pieces(data) {
        let mut frame = bytes.to_vec();
        if let Ok(mut f) = KeyFrame::parse(bytes) {
            if f.has(info::PAIRWISE) && !f.has(info::MIC) {
                anonce = Some(f.nonce);
            }
            if let Some(a) = anonce.filter(|_| control & (WRAP | SIGN) != 0) {
                let ptk = Ptk::derive_for(mgmt, &Pmk::from_bytes(PMK), &AP, &MAC, &a, &SNONCE);
                if control & WRAP != 0 {
                    f.data = wrap(ptk.kek(), &f.data).unwrap_or_default();
                }
                frame = if control & SIGN != 0 {
                    f.sign_for(mgmt, ptk.kck())
                } else {
                    f.to_bytes()
                };
            }
        }
        let _ = s.receive(&frame);
        let _ = s.complete();
    }
}

/// Frames of an access point: message 1, message 3 (GTK and IGTK, wrapped and signed), a group
/// key message.
fn wpa_seed(mgmt_flag: u8) -> Vec<u8> {
    let version = if mgmt_flag & SAE_MGMT != 0 { 0 } else { 2 };
    let frame = |info_bits: u16, replay: u64, data: Vec<u8>| {
        KeyFrame {
            version: 2,
            info: info_bits | version,
            key_len: 16,
            replay,
            nonce: [0xA7; 32],
            rsc: [0; 8],
            mic: [0; 16],
            data,
        }
        .to_bytes()
    };
    let mut kde = RSN.to_vec();
    kde.extend_from_slice(&[0xDD, 22, 0x00, 0x0f, 0xac, 0x01, 1, 0]);
    kde.extend_from_slice(&[0x33; 16]);
    kde.extend_from_slice(&[0xDD, 28, 0x00, 0x0f, 0xac, 0x09, 4, 0, 0, 0, 0, 0, 0, 0]);
    kde.extend_from_slice(&[0x44; 16]);
    let pair = info::PAIRWISE | info::ACK;
    let m3 = info::INSTALL | info::ENCRYPTED | info::SECURE | info::MIC | pair;
    let group = info::ENCRYPTED | info::SECURE | info::MIC | info::ACK;
    let mut gtk = vec![0xDD, 22, 0x00, 0x0f, 0xac, 0x01, 2, 0];
    gtk.extend_from_slice(&[0x55; 16]);
    let mut out = vec![1 | mgmt_flag];
    out.extend(sequence(&[
        (0, frame(pair, 1, Vec::new())),
        (WRAP | SIGN, frame(m3, 2, kde)),
        (WRAP | SIGN, frame(group, 3, gtk)),
    ]));
    out
}

fn sae(data: &[u8]) {
    let Ok(mut sae) = Sae::new(b"passphrase", MAC, AP, &[0x77; 64]) else {
        return;
    };
    let _ = sae.commit(None);
    for (control, bytes) in pieces(data) {
        let (transaction, status) = (
            u16::from(control & 3),
            if control & 4 != 0 { 76 } else { 0 },
        );
        let _ = sae.receive(transaction, status, bytes);
    }
}

fn elements(data: &[u8]) {
    let _ = ie::elements(data).count();
    let _ = (ie::ssid(data), ie::find_raw(data, ie::RSN));
    for privacy in [false, true] {
        let s = ie::security(data, privacy);
        let _ = (s.joinable(), s.secured());
    }
    let _ = RsnInfo::parse(data);
    let _ = RsnInfo::parse_body(data);
}

/// The seeds of every mode.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut dhcp = vec![0];
    dhcp.extend(sequence(&[
        (1, reply(MessageType::Offer)),
        (1, reply(MessageType::Ack)),
        (255, reply(MessageType::Nak)),
    ]));
    let mut ies = vec![3, 0, 4];
    ies.extend_from_slice(b"cafe");
    ies.extend_from_slice(&RSN);
    vec![
        dhcp,
        wpa_seed(0),
        wpa_seed(SAE_MGMT),
        vec![2, 1, 4, 0, 19, 0, 0, 0],
        ies,
    ]
}

/// See the module documentation.
pub fn run(data: &[u8]) {
    let flags = data.first().copied().unwrap_or(0);
    let rest = data.get(1..).unwrap_or_default();
    match flags & 3 {
        0 => dhcp(rest),
        1 => wpa(flags, rest),
        2 => sae(rest),
        _ => elements(rest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_reach_a_lease_and_the_installed_keys() {
        let mut client = Client::new(MAC, XID, 0);
        let _ = client.poll(0);
        let _ = client.receive(&reply(MessageType::Offer), 10);
        let _ = client.receive(&reply(MessageType::Ack), 20);
        assert!(client.lease().is_some());
        for mgmt_flag in [0, SAE_MGMT] {
            let seed = wpa_seed(mgmt_flag);
            let mgmt = if mgmt_flag != 0 {
                KeyMgmt::Sae
            } else {
                KeyMgmt::Psk
            };
            let mut s = Supplicant::new(
                Pmk::from_bytes(PMK),
                AP,
                MAC,
                RSN.to_vec(),
                RSN.to_vec(),
                SNONCE,
            )
            .with_key_mgmt(mgmt);
            let frames = pieces(&seed[1..]);
            let ptk = Ptk::derive_for(mgmt, &Pmk::from_bytes(PMK), &AP, &MAC, &[0xA7; 32], &SNONCE);
            s.receive(frames[0].1).unwrap();
            let mut m3 = KeyFrame::parse(frames[1].1).unwrap();
            m3.data = wrap(ptk.kek(), &m3.data).unwrap();
            s.receive(&m3.sign_for(mgmt, ptk.kck())).unwrap();
            assert!(s.complete());
        }
        for seed in seeds() {
            run(&seed);
        }
    }
}
