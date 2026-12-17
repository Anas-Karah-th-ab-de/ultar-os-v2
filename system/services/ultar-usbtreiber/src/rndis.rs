//! RNDIS, the vendor protocol of USB tethering (Android phones) and of many adapters: control
//! messages go to the device as "encapsulated commands" over endpoint 0, every Ethernet frame
//! travels behind a 44-byte header over the bulk endpoints. Everything read here was written by
//! the device: lengths and offsets are checked against the buffer before use.

use crate::ecm::{FRAME_MAX, FRAME_MIN};

pub const PACKET: u32 = 1;
pub const INIT: u32 = 2;
pub const QUERY: u32 = 4;
pub const SET: u32 = 5;
/// A completion carries the type of its request with this bit.
pub const DONE: u32 = 0x8000_0000;
/// The address the manufacturer gave the adapter.
pub const OID_ADDRESS: u32 = 0x0101_0101;
pub const OID_FILTER: u32 = 0x0001_010e;
/// Frames to the adapter's own address, all multicast and broadcast.
pub const FILTER: u32 = 0b1101;
/// Bytes of the header before a frame.
pub const HEADER: usize = 44;
/// Largest transfer announced to the device: one frame with its header.
pub const TRANSFER_MAX: u32 = (HEADER + FRAME_MAX) as u32;

fn put(out: &mut Vec<u8>, words: &[u32]) {
    for w in words {
        out.extend(w.to_le_bytes());
    }
}

fn word(b: &[u8], at: usize) -> Option<u32> {
    let w = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

/// The message that starts the protocol (version 1.0).
pub fn init(id: u32) -> Vec<u8> {
    let mut m = Vec::new();
    put(&mut m, &[INIT, 24, id, 1, 0, TRANSFER_MAX]);
    m
}

/// Asks for the value of `oid` (no input: length and offset 0 – QEMU's adapter refuses an offset
/// that points behind the message).
pub fn query(id: u32, oid: u32) -> Vec<u8> {
    let mut m = Vec::new();
    put(&mut m, &[QUERY, 28, id, oid, 0, 0, 0]);
    m
}

/// Sets `oid` to one word (the offset of the value counts from the request id).
pub fn set(id: u32, oid: u32, value: u32) -> Vec<u8> {
    let mut m = Vec::new();
    put(&mut m, &[SET, 32, id, oid, 4, 20, 0, value]);
    m
}

/// Whether `b` is the successful completion of the request `kind` with the id `id`.
pub fn completed(b: &[u8], kind: u32, id: u32) -> bool {
    word(b, 0) == Some(kind | DONE) && word(b, 8) == Some(id) && word(b, 12) == Some(0)
}

/// The address in the completion of a query for [`OID_ADDRESS`].
pub fn address(b: &[u8], id: u32) -> Option<[u8; 6]> {
    if !completed(b, QUERY, id) || word(b, 16)? < 6 {
        return None;
    }
    let at = (word(b, 20)? as usize).checked_add(8)?;
    let m: [u8; 6] = b.get(at..at.checked_add(6)?)?.try_into().ok()?;
    (m[0] & 1 == 0 && m != [0; 6]).then_some(m)
}

/// The header for a frame of `len` bytes.
pub fn header(len: usize) -> [u8; HEADER] {
    let mut h = [0u8; HEADER];
    h[..4].copy_from_slice(&PACKET.to_le_bytes());
    h[4..8].copy_from_slice(&((HEADER + len) as u32).to_le_bytes());
    h[8..12].copy_from_slice(&36u32.to_le_bytes());
    h[12..16].copy_from_slice(&(len as u32).to_le_bytes());
    h
}

/// The first frame in what the device sent and the bytes of its whole message; `None` when the
/// bytes are no packet message that fits.
pub fn frame(b: &[u8]) -> Option<(&[u8], usize)> {
    let total = word(b, 4)? as usize;
    if word(b, 0)? != PACKET || total < HEADER || total > b.len() {
        return None;
    }
    let at = (word(b, 8)? as usize).checked_add(8)?;
    let len = word(b, 12)? as usize;
    let end = at.checked_add(len).filter(|e| *e <= total)?;
    let f = b
        .get(at..end)
        .filter(|_| (FRAME_MIN..=FRAME_MAX).contains(&len))?;
    Some((f, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_have_their_lengths() {
        assert_eq!(init(7).len(), 24);
        assert_eq!(&query(7, OID_ADDRESS)[..8], &[4, 0, 0, 0, 28, 0, 0, 0]);
        let s = set(9, OID_FILTER, FILTER);
        assert_eq!(
            (s.len(), word(&s, 4), word(&s, 28)),
            (32, Some(32), Some(FILTER))
        );
    }

    fn answer(kind: u32, id: u32, status: u32, rest: &[u32]) -> Vec<u8> {
        let mut m = Vec::new();
        put(
            &mut m,
            &[kind | DONE, 16 + rest.len() as u32 * 4, id, status],
        );
        put(&mut m, rest);
        m
    }

    #[test]
    fn completions_are_checked() {
        assert!(completed(&answer(INIT, 1, 0, &[]), INIT, 1));
        assert!(!completed(&answer(INIT, 2, 0, &[]), INIT, 1));
        assert!(!completed(&answer(INIT, 1, 0xc000_0001, &[]), INIT, 1));
        assert!(!completed(&answer(SET, 1, 0, &[]), INIT, 1));
        assert!(!completed(&[2, 0, 0], INIT, 1));
        // length 6 at offset 16 (from the request id): the address follows the header
        let mut a = answer(QUERY, 3, 0, &[6, 16]);
        a.extend([0x40, 0x54, 0, 0x12, 0x34, 0x56]);
        assert_eq!(address(&a, 3), Some([0x40, 0x54, 0, 0x12, 0x34, 0x56]));
        assert_eq!(address(&a[..a.len() - 1], 3), None);
        assert_eq!(address(&answer(QUERY, 3, 0, &[6, u32::MAX]), 3), None);
        assert_eq!(address(&answer(QUERY, 3, 0, &[4, 16]), 3), None);
        a[24] = 0x41;
        assert_eq!(address(&a, 3), None);
    }

    #[test]
    fn frames_stay_inside_their_message() {
        let data = [0xabu8; 60];
        let mut m = header(60).to_vec();
        m.extend(data);
        assert_eq!(frame(&m), Some((&data[..], 104)));
        assert_eq!(frame(&m[..103]), None);
        let mut long = m.clone();
        long[12..16].copy_from_slice(&61u32.to_le_bytes());
        assert_eq!(frame(&long), None);
        let mut far = m.clone();
        far[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(frame(&far), None);
        let mut other = m.clone();
        other[0] = 7;
        assert_eq!(frame(&other), None);
        assert_eq!(frame(&header(4)), None);
    }
}
