//! EAP packets (RFC 3748 §4) and the EAPOL frame that carries one on a cable or in the air (IEEE
//! 802.1X-2010 §11.3).

/// Largest EAP packet sent: what fits into an Ethernet frame behind the EAPOL header, with room for
/// what a switch adds.
pub const MAX_PACKET: usize = 1400;

pub const REQUEST: u8 = 1;
pub const RESPONSE: u8 = 2;
pub const SUCCESS: u8 = 3;
pub const FAILURE: u8 = 4;

/// Types of a request or response.
pub mod kind {
    pub const IDENTITY: u8 = 1;
    pub const NOTIFICATION: u8 = 2;
    /// "I do not do that": a response that names what this side does.
    pub const NAK: u8 = 3;
    pub const TLS: u8 = 13;
    pub const TTLS: u8 = 21;
    pub const PEAP: u8 = 25;
    pub const MSCHAPV2: u8 = 26;
    /// The result and the binding of a PEAP tunnel (MS-PEAP §2.2.8).
    pub const TLV: u8 = 33;
}

/// A packet as received.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet<'a> {
    pub code: u8,
    pub id: u8,
    /// 0 in a success or failure
    pub kind: u8,
    pub data: &'a [u8],
}

impl<'a> Packet<'a> {
    /// `None`: not a packet, or a length that does not fit. Bytes behind the length are padding.
    pub fn parse(b: &'a [u8]) -> Option<Packet<'a>> {
        let len = u16::from_be_bytes([*b.get(2)?, *b.get(3)?]) as usize;
        let body = b.get(4..len)?;
        let (code, id) = (b[0], b[1]);
        match code {
            REQUEST | RESPONSE => {
                let (&kind, data) = body.split_first()?;
                Some(Packet {
                    code,
                    id,
                    kind,
                    data,
                })
            }
            SUCCESS | FAILURE if body.is_empty() => Some(Packet {
                code,
                id,
                kind: 0,
                data: body,
            }),
            _ => None,
        }
    }
}

/// A request or response of type `kind` with `data`.
pub fn packet(code: u8, id: u8, kind: u8, data: &[u8]) -> Vec<u8> {
    let len = (5 + data.len()) as u16;
    let mut p = vec![code, id, (len >> 8) as u8, len as u8, kind];
    p.extend_from_slice(data);
    p
}

/// A success or failure.
pub fn end(code: u8, id: u8) -> Vec<u8> {
    vec![code, id, 0, 4]
}

/// EAPOL frames (behind the Ethernet header, type 0x888E).
pub mod eapol {
    pub const ETHERTYPE: u16 = 0x888e;
    /// Where a device without a known switch sends to: the group address no bridge passes on.
    pub const GROUP: [u8; 6] = [0x01, 0x80, 0xc2, 0, 0, 3];
    pub const EAP: u8 = 0;
    /// "I am here, begin."
    pub const START: u8 = 1;
    pub const LOGOFF: u8 = 2;
    pub const KEY: u8 = 3;

    pub fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
        // version 1: every switch and access point takes it
        let mut f = vec![1, kind, (body.len() >> 8) as u8, body.len() as u8];
        f.extend_from_slice(body);
        f
    }

    /// The type and the body; `None`: malformed.
    pub fn parse(f: &[u8]) -> Option<(u8, &[u8])> {
        let len = u16::from_be_bytes([*f.get(2)?, *f.get(3)?]) as usize;
        Some((f[1], f.get(4..4 + len)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_there_and_back() {
        let p = packet(REQUEST, 7, kind::IDENTITY, b"hello");
        assert_eq!(p, [1, 7, 0, 10, 1, b'h', b'e', b'l', b'l', b'o']);
        let want = Packet {
            code: REQUEST,
            id: 7,
            kind: 1,
            data: b"hello",
        };
        assert_eq!(Packet::parse(&p), Some(want));
        let padded = [&p[..], &[0; 30]].concat();
        assert_eq!(
            Packet::parse(&padded),
            Some(want),
            "padding of a short frame"
        );
        assert_eq!(
            Packet::parse(&end(SUCCESS, 9)).map(|p| (p.code, p.id)),
            Some((3, 9))
        );
    }

    #[test]
    fn what_is_no_packet() {
        for bad in [
            &[][..],
            &[1, 1, 0],
            &[1, 1, 0, 4],
            &[1, 1, 0, 3, 1],
            &[1, 1, 0, 9, 1, 2],
            &[3, 1, 0, 5, 1],
            &[5, 1, 0, 5, 1],
        ] {
            assert_eq!(Packet::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn eapol_frames() {
        let f = eapol::frame(eapol::START, &[]);
        assert_eq!(f, [1, 1, 0, 0]);
        let f = eapol::frame(eapol::EAP, &end(FAILURE, 1));
        assert_eq!(eapol::parse(&f), Some((0, &[4, 1, 0, 4][..])));
        assert_eq!(eapol::parse(&f[..6]), None);
    }
}
