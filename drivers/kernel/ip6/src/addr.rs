//! Addresses of both families.
//!
//! **Zones.** A link-local address (`fe80::/10`, `ff02::/16`) means something only together with its
//! interface. Inside the kernel its number stands in bytes 2 and 3 (as in KAME): two devices with the
//! same address on two cards are different everywhere, without a second value beside every address.
//! [`Ip::zoned`] puts it in, [`Ip::wire`] takes it out for a packet or a program.

/// A 128-bit address as it stands in a packet.
pub type V6 = [u8; 16];

/// `::`
pub const ANY: V6 = [0; 16];
/// `::1`
pub const LOOPBACK: V6 = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
/// `ff02::1`, every device on the link.
pub const ALL_NODES: V6 = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
/// `ff02::2`, every router on the link.
pub const ALL_ROUTERS: V6 = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2];
/// `ff02::16`, routers that listen to multicast reports (RFC 3810).
pub const MLD_ROUTERS: V6 = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x16];

/// An address of either family.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Ip {
    /// IPv4
    V4([u8; 4]),
    /// IPv6 (link-local ones with their zone, see the module)
    V6(V6),
}

impl From<[u8; 4]> for Ip {
    fn from(a: [u8; 4]) -> Ip {
        Ip::V4(a)
    }
}

impl Ip {
    /// `0.0.0.0`
    pub const ANY4: Ip = Ip::V4([0; 4]);
    /// `::`
    pub const ANY6: Ip = Ip::V6(ANY);

    /// No address: `0.0.0.0` or `::`.
    pub fn is_any(self) -> bool {
        self == Ip::ANY4 || self == Ip::ANY6
    }

    /// `127.0.0.0/8` or `::1`.
    pub fn is_loopback(self) -> bool {
        match self {
            Ip::V4(a) => a[0] == 127,
            Ip::V6(a) => a == LOOPBACK,
        }
    }

    /// Whether it is an IPv6 address.
    pub fn is_v6(self) -> bool {
        matches!(self, Ip::V6(_))
    }

    /// The loopback address of the same family.
    pub fn loopback(self) -> Ip {
        match self {
            Ip::V4(_) => Ip::V4([127, 0, 0, 1]),
            Ip::V6(_) => Ip::V6(LOOPBACK),
        }
    }

    /// "No address" means this device to a program that connects to it.
    pub fn or_loopback(self) -> Ip {
        if self.is_any() {
            self.loopback()
        } else {
            self
        }
    }

    /// The address a program gave in an IPv6 socket address: a mapped one (`::ffff:a.b.c.d`) **is** the
    /// IPv4 address, so every rule for IPv4 holds for it.
    pub fn from_mapped(a: V6) -> Ip {
        match a {
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, b, c, d, e] => Ip::V4([b, c, d, e]),
            _ => Ip::V6(a),
        }
    }

    /// The 16 bytes an IPv6 socket shows a program (IPv4 mapped, without the zone).
    pub fn to_mapped(self) -> V6 {
        match self {
            Ip::V4([b, c, d, e]) => [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, b, c, d, e],
            Ip::V6(a) => unzoned(a),
        }
    }
}

/// `fe80::/10`
pub fn is_link_local(a: V6) -> bool {
    a[0] == 0xfe && a[1] & 0xc0 == 0x80
}

/// `ff00::/8`
pub fn is_multicast(a: V6) -> bool {
    a[0] == 0xff
}

/// Whether `a` needs a zone: link-local, or multicast of interface or link scope.
pub fn has_zone(a: V6) -> bool {
    is_link_local(a) || is_multicast(a) && matches!(a[1] & 0xf, 1 | 2)
}

/// `fc00::/7`, private networks (RFC 4193).
pub fn is_ula(a: V6) -> bool {
    a[0] & 0xfe == 0xfc
}

/// `a` of interface `nic` with its zone (other addresses unchanged).
pub fn zoned(a: V6, nic: usize) -> V6 {
    let mut z = unzoned(a);
    if has_zone(a) {
        z[2..4].copy_from_slice(&(nic as u16).wrapping_add(1).to_be_bytes());
    }
    z
}

/// `a` as it stands in a packet.
pub fn unzoned(mut a: V6) -> V6 {
    if has_zone(a) {
        a[2..4].copy_from_slice(&[0, 0]);
    }
    a
}

/// The interface in a zoned address (`None`: the address has no zone or it was not given).
pub fn zone(a: V6) -> Option<usize> {
    has_zone(a)
        .then(|| usize::from(u16::from_be_bytes([a[2], a[3]])))
        .and_then(|z| z.checked_sub(1))
}

/// Whether the first `len` bits of `a` and `b` are the same.
pub fn same_prefix(a: V6, b: V6, len: u8) -> bool {
    let len = len.min(128);
    let shift = 128 - u32::from(len);
    let mask = u128::MAX.checked_shl(shift).unwrap_or(0);
    (u128::from_be_bytes(a) ^ u128::from_be_bytes(b)) & mask == 0
}

/// `a` with every bit behind the first `len` cleared.
pub fn masked(a: V6, len: u8) -> V6 {
    let shift = 128 - u32::from(len.min(128));
    (u128::from_be_bytes(a) & u128::MAX.checked_shl(shift).unwrap_or(0)).to_be_bytes()
}

/// The group a device with address `a` listens to for questions after it (RFC 4291 §2.7.1).
pub fn solicited_node(a: V6) -> V6 {
    let mut g = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0xff, 0, 0, 0];
    g[13..].copy_from_slice(&a[13..]);
    g
}

/// The Ethernet address of a multicast group (RFC 2464 §7).
pub fn multicast_mac(group: V6) -> [u8; 6] {
    [0x33, 0x33, group[12], group[13], group[14], group[15]]
}

/// The IPv4 address a translated or tunnelled IPv6 address leads to: NAT64 (`64:ff9b::/96`, RFC
/// 6052), 6to4 (`2002::/16`) and the old compatible form (`::a.b.c.d`). A rule about an IPv4
/// destination holds for it as well.
pub fn embedded_v4(a: V6) -> Option<[u8; 4]> {
    match a {
        [0, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0, b, c, d, e] => Some([b, c, d, e]),
        [0x20, 2, b, c, d, e, ..] => Some([b, c, d, e]),
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, b, c, d, e] if a != ANY && a != LOOPBACK => {
            Some([b, c, d, e])
        }
        _ => None,
    }
}
