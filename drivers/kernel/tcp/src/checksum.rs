//! The Internet checksum (RFC 1071) of TCP and UDP over the pseudo header of IPv4 or IPv6: written into what
//! is sent, checked on what a network card delivered.
//!
//! The answer always comes from the bytes. "Already checked by the hardware" marks of a card are
//! not used: no driver of this kernel asks its device for receive offloads (virtio-net does not
//! negotiate `GUEST_CSUM`, so a host must deliver complete checksums; vmxnet3 gets no `uptFeatures`),
//! and a driver process cannot vouch for a frame either.

/// Protocol number of TCP in the IP header.
const TCP: u8 = 6;
/// Protocol number of UDP in the IP header.
const UDP: u8 = 17;

/// Adds `data` as big-endian 16-bit words to `sum` (an odd last byte is padded with zero). Pieces
/// may be added one after the other as long as all but the last have an even length.
fn add(sum: u64, data: &[u8]) -> u64 {
    let mut words = data.chunks_exact(4);
    // four bytes at once: a carry between the two halves is folded back in at the end
    let mut s = words
        .by_ref()
        .filter_map(|w| w.first_chunk::<4>())
        .fold(sum, |s, w| s + u64::from(u32::from_be_bytes(*w)));
    for w in words.remainder().chunks(2) {
        let low = w.get(1).copied().unwrap_or(0);
        s += u64::from(u16::from_be_bytes([w[0], low]));
    }
    s
}

/// The 16-bit one's complement sum.
fn fold(mut s: u64) -> u16 {
    while s >> 16 != 0 {
        s = (s & 0xffff) + (s >> 16);
    }
    s as u16
}

/// The checksum over `data` (ICMP, IPv4 header).
pub fn of(data: &[u8]) -> u16 {
    !fold(add(0, data))
}

/// One's complement sum of the pseudo header and `segment`. The pseudo headers of IPv4 (RFC 9293
/// §3.1) and IPv6 (RFC 8200 §8.1) add up the same things: both addresses, protocol, length.
fn with_pseudo_header(src: &[u8], dst: &[u8], proto: u8, segment: &[u8]) -> u16 {
    let head = u64::from(proto) + segment.len() as u64;
    fold(add(add(add(head, src), dst), segment))
}

/// The checksum of a TCP segment whose checksum field is still zero.
pub fn tcp(src: impl AsRef<[u8]>, dst: impl AsRef<[u8]>, segment: &[u8]) -> u16 {
    !with_pseudo_header(src.as_ref(), dst.as_ref(), TCP, segment)
}

/// Whether a received TCP segment (header and data, without padding of the frame) is undamaged.
/// TCP has no "no checksum": a zero field is right only where the sum says so.
pub fn tcp_ok(src: impl AsRef<[u8]>, dst: impl AsRef<[u8]>, segment: &[u8]) -> bool {
    with_pseudo_header(src.as_ref(), dst.as_ref(), TCP, segment) == 0xffff
}

/// The UDP datagram at the start of `body` (header and data, as long as its length field says) if
/// it is undamaged. `None`: shorter than its header, a length field that does not fit, or a wrong
/// checksum. Over IPv4 a checksum field of zero means the sender made none (RFC 768).
pub fn udp(src: [u8; 4], dst: [u8; 4], body: &[u8]) -> Option<&[u8]> {
    let h: &[u8; 8] = body.first_chunk()?;
    let len = usize::from(u16::from_be_bytes([h[4], h[5]]));
    let datagram = body.get(..len).filter(|d| d.len() >= h.len())?;
    let none = h[6..8] == [0, 0];
    (none || with_pseudo_header(&src, &dst, UDP, datagram) == 0xffff).then_some(datagram)
}

/// [`udp`] over IPv6: there a datagram without a checksum is dropped (RFC 8200 §8.1).
pub fn udp6(src: [u8; 16], dst: [u8; 16], body: &[u8]) -> Option<&[u8]> {
    let h: &[u8; 8] = body.first_chunk()?;
    let len = usize::from(u16::from_be_bytes([h[4], h[5]]));
    let datagram = body.get(..len).filter(|d| d.len() >= h.len())?;
    let right = with_pseudo_header(&src, &dst, UDP, datagram) == 0xffff;
    (h[6..8] != [0, 0] && right).then_some(datagram)
}

/// Writes the checksum of a UDP datagram for IPv6 into it.
pub fn seal_udp6(src: [u8; 16], dst: [u8; 16], datagram: &mut [u8]) {
    if let Some(field) = datagram.get_mut(6..8) {
        field.fill(0);
        // a sum of zero is written as ffff: zero means "none" (RFC 768)
        let c = match !with_pseudo_header(&src, &dst, UDP, datagram) {
            0 => 0xffff,
            c => c,
        };
        datagram[6..8].copy_from_slice(&c.to_be_bytes());
    }
}
