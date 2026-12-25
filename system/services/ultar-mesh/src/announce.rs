//! Where a device says that it is there. The broadcast to everybody (255.255.255.255) leaves
//! through one card only, the one with the way to the internet: a device on cable and Wi-Fi was
//! never found from its other network (two installed devices beside each other, 2026-12-25). So
//! each network this device is in gets the announcement at its own broadcast address as well.

use nix::ifaddrs::getifaddrs;
use nix::net::if_::InterfaceFlags;
use nix::sys::socket::SockaddrStorage;
use std::net::{Ipv4Addr, SocketAddr};

/// Most networks a device announces itself in.
const MOST: usize = 16;

/// The broadcast address of the network of `ip`; `None` when nobody else can be in it (the one
/// address of a tunnel) or it has no bounds.
fn broadcast_of(ip: Ipv4Addr, mask: Ipv4Addr) -> Option<Ipv4Addr> {
    let (ip, mask) = (u32::from(ip), u32::from(mask));
    let others = mask != 0 && mask.count_zeros() >= 2;
    others.then(|| Ipv4Addr::from(ip | !mask))
}

/// The broadcast addresses of the networks this device is in now.
fn networks() -> Vec<Ipv4Addr> {
    let v4 = |a: &Option<SockaddrStorage>| a.as_ref()?.as_sockaddr_in().map(|a| a.ip());
    let Ok(cards) = getifaddrs() else {
        return Vec::new();
    };
    let mut out: Vec<Ipv4Addr> = cards
        .filter(|c| c.flags.contains(InterfaceFlags::IFF_UP))
        .filter(|c| !c.flags.contains(InterfaceFlags::IFF_LOOPBACK))
        .filter_map(|c| broadcast_of(v4(&c.address)?, v4(&c.netmask)?))
        .collect();
    out.sort_unstable();
    out.dedup();
    out.truncate(MOST);
    out
}

/// Where the announcement for `to` goes: to `to`, and when that is everybody, into each network.
pub(crate) fn targets(to: SocketAddr) -> Vec<SocketAddr> {
    let mut out = vec![to];
    if to.ip() == Ipv4Addr::BROADCAST {
        let each = networks().into_iter();
        out.extend(each.map(|network| SocketAddr::from((network, to.port()))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_has_a_broadcast_address_and_a_single_address_has_none() {
        let of = |ip: [u8; 4], mask: [u8; 4]| broadcast_of(ip.into(), mask.into());
        let lan = of([10, 77, 0, 84], [255, 255, 255, 0]);
        assert_eq!(lan, Some([10, 77, 0, 255].into()));
        let small = of([192, 168, 4, 9], [255, 255, 255, 248]);
        assert_eq!(small, Some([192, 168, 4, 15].into()));
        assert_eq!(of([10, 8, 0, 2], [255; 4]), None, "a tunnel");
        assert_eq!(of([10, 8, 0, 2], [255, 255, 255, 254]), None, "two ends");
        assert_eq!(of([10, 8, 0, 2], [0; 4]), None, "no bounds");
    }

    #[test]
    fn everybody_means_each_network_and_a_named_address_only_itself() {
        let one = SocketAddr::from(([192, 0, 2, 7], 47810));
        assert_eq!(targets(one), [one]);
        let all = targets(SocketAddr::from((Ipv4Addr::BROADCAST, 47810)));
        assert_eq!(all[0].ip(), Ipv4Addr::BROADCAST);
        assert_eq!(all.len(), 1 + networks().len());
        assert!(all
            .iter()
            .all(|to| to.port() == 47810 && !to.ip().is_loopback()));
    }
}
