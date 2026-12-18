//! Rules of a USB Bluetooth controller (Bluetooth Core, Vol 4 Part B, "USB Transport Layer"): which
//! interface it is, and how the pieces that arrive on its endpoints become whole HCI packets.
//!
//! Events come on the interrupt IN endpoint, ACL data on bulk IN; a packet may span several USB
//! transfers and a transfer may end inside the next packet, so both streams are cut by the length
//! fields of their headers. Commands go out on endpoint 0 (class request to the device), ACL data
//! on bulk OUT. What crosses to the kernel is an H4 record: the type octet, then the packet.

use crate::Interface;

/// H4 type octets.
pub const H4_COMMAND: u8 = 0x01;
pub const H4_ACL: u8 = 0x02;
pub const H4_EVENT: u8 = 0x04;
/// Largest ACL payload taken (as the kernel's node).
pub const MAX_ACL_DATA: usize = 1021;
/// Largest piece kept while a packet is put together (a longer stream is broken).
const ASM_MAX: usize = 4 + MAX_ACL_DATA;

/// The endpoints of a Bluetooth primary controller: `(address, max packet, interval)` of the
/// event endpoint, `(address, max packet)` of bulk IN and bulk OUT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub events: (u8, u16, u8),
    pub acl_in: (u8, u16),
    pub acl_out: (u8, u16),
}

/// The Bluetooth controller among the interfaces (class `e0`, subclass 01, protocol 01), if
/// its interface 0 has all three endpoints.
pub fn layout(ifs: &[Interface]) -> Option<Layout> {
    let i = ifs
        .iter()
        .find(|i| (i.class, i.sub, i.proto) == (0xe0, 0x01, 0x01))?;
    let find = |dir_in: bool, kind: u8| {
        i.eps
            .iter()
            .find(|e| (e.0 & 0x80 != 0) == dir_in && e.1 & 3 == kind)
            .copied()
    };
    let (ev, bin, bout) = (find(true, 3)?, find(true, 2)?, find(false, 2)?);
    let mps = |p: u16| p.clamp(8, 1024);
    Some(Layout {
        events: (ev.0, mps(ev.2), ev.3),
        acl_in: (bin.0, mps(bin.2)),
        acl_out: (bout.0, mps(bout.2)),
    })
}

/// One incoming stream (events or ACL data) put together into whole packets.
#[derive(Debug, Default)]
pub struct Stream {
    asm: Vec<u8>,
    /// Pieces thrown away because the stream did not line up.
    pub broken: u64,
}

impl Stream {
    /// Adds what one transfer brought; returns the whole H4 records it finished (`acl`: the
    /// stream of bulk IN, otherwise events).
    pub fn put(&mut self, acl: bool, data: &[u8]) -> Vec<Vec<u8>> {
        if self.asm.len() + data.len() > ASM_MAX + 1024 {
            self.asm.clear();
            self.broken += 1;
            return Vec::new();
        }
        self.asm.extend_from_slice(data);
        let (hdr, max) = if acl { (4, MAX_ACL_DATA) } else { (2, 255) };
        let mut out = Vec::new();
        while self.asm.len() >= hdr {
            let len = if acl {
                u16::from_le_bytes([self.asm[2], self.asm[3]]) as usize
            } else {
                self.asm[1] as usize
            };
            if len > max {
                // a broken or hostile device: nothing after this lines up
                self.asm.clear();
                self.broken += 1;
                break;
            }
            if self.asm.len() < hdr + len {
                break;
            }
            let rest = self.asm.split_off(hdr + len);
            let mut rec = Vec::with_capacity(1 + hdr + len);
            rec.push(if acl { H4_ACL } else { H4_EVENT });
            rec.extend_from_slice(&std::mem::replace(&mut self.asm, rest));
            out.push(rec);
        }
        out
    }

    /// Forgets a half packet (after an endpoint reset).
    pub fn reset(&mut self) {
        self.asm.clear();
    }
}

/// What a record from the kernel is: a command (its bytes without the type) or ACL data.
#[derive(Debug, PartialEq, Eq)]
pub enum Out<'a> {
    Command(&'a [u8]),
    Acl(&'a [u8]),
}

/// Checks one record the kernel passed on (it checked it already; checked again here, the
/// device must not get a malformed packet from a broken queue).
pub fn out(rec: &[u8]) -> Option<Out<'_>> {
    match rec.split_first()? {
        (&H4_COMMAND, p) if p.len() >= 3 && p.len() == 3 + p[2] as usize => Some(Out::Command(p)),
        (&H4_ACL, p) if p.len() >= 4 => {
            let n = u16::from_le_bytes([p[2], p[3]]) as usize;
            (n <= MAX_ACL_DATA && p.len() == 4 + n).then_some(Out::Acl(p))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(class: (u8, u8, u8), eps: Vec<(u8, u8, u16, u8)>) -> Interface {
        Interface {
            number: 0,
            class: class.0,
            sub: class.1,
            proto: class.2,
            eps,
        }
    }

    #[test]
    fn finds_the_controller() {
        let eps = vec![(0x81, 3, 16, 1), (0x82, 2, 64, 0), (0x02, 2, 64, 0)];
        let l = layout(&[
            iface((3, 1, 1), vec![(0x83, 3, 8, 10)]),
            iface((0xe0, 1, 1), eps.clone()),
        ]);
        assert_eq!(
            l,
            Some(Layout {
                events: (0x81, 16, 1),
                acl_in: (0x82, 64),
                acl_out: (0x02, 64)
            })
        );
        // without bulk OUT, or another class: none
        assert_eq!(layout(&[iface((0xe0, 1, 1), eps[..2].to_vec())]), None);
        assert_eq!(layout(&[iface((0xe0, 1, 2), eps)]), None);
    }

    #[test]
    fn events_across_transfers() {
        let mut s = Stream::default();
        // Command Complete of HCI_Reset in two pieces of 4 and 2 octets
        assert!(s.put(false, &[0x0e, 0x04, 0x01, 0x03]).is_empty());
        let got = s.put(false, &[0x0c, 0x00]);
        assert_eq!(got, vec![vec![4, 0x0e, 0x04, 0x01, 0x03, 0x0c, 0x00]]);
        // two events in one piece, the second one cut
        let got = s.put(false, &[0x13, 0x01, 0x07, 0x0f, 0x04]);
        assert_eq!(got, vec![vec![4, 0x13, 0x01, 0x07]]);
        let got = s.put(false, &[0x00, 0x01, 0x03, 0x0c]);
        assert_eq!(got, vec![vec![4, 0x0f, 0x04, 0x00, 0x01, 0x03, 0x0c]]);
        assert_eq!(s.broken, 0);
    }

    #[test]
    fn acl_and_broken_streams() {
        let mut s = Stream::default();
        let mut pkt = vec![0x01, 0x20, 0x05, 0x00];
        pkt.extend_from_slice(b"hallo");
        let got = s.put(true, &pkt);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0][0], H4_ACL);
        assert_eq!(&got[0][1..], &pkt[..]);
        // a length beyond the largest payload: the stream is dropped
        assert!(s.put(true, &[0x01, 0x20, 0xff, 0x7f, 1, 2]).is_empty());
        assert_eq!(s.broken, 1);
        // and starts afresh with the next packet
        assert_eq!(s.put(true, &[0x01, 0x20, 0x00, 0x00]).len(), 1);
    }

    #[test]
    fn records_to_the_device() {
        assert_eq!(
            out(&[1, 0x03, 0x0c, 0]),
            Some(Out::Command(&[0x03, 0x0c, 0][..]))
        );
        assert_eq!(out(&[1, 0x03, 0x0c, 1]), None);
        assert_eq!(
            out(&[2, 1, 0x20, 1, 0, 9]),
            Some(Out::Acl(&[1, 0x20, 1, 0, 9][..]))
        );
        assert_eq!(out(&[2, 1, 0x20, 2, 0, 9]), None);
        assert_eq!(out(&[4, 0x0e, 0]), None);
        assert_eq!(out(&[]), None);
    }
}
