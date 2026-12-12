//! What the Wi-Fi core needs from the kernel, as traits: the radio
//! ([`WifiDriver`], nl80211 on Linux) and the IP side ([`IpLayer`]: the DHCP
//! socket, addresses and routes through rtnetlink). Tests put an access point
//! and a DHCP server behind them.

use std::net::{IpAddr, Ipv4Addr};
use std::os::fd::BorrowedFd;
use std::path::Path;
use ultar_hal_linux::net::{Interfaces, Ipv4State};
use ultar_hal_netlink::nl80211::{Bss, ConnectParams, Nl80211, WifiEvent, WifiInterface};
use ultar_hal_netlink::rtnl::{Origin, Route, Rtnl};
use ultar_hal_netlink::udp::DhcpSocket;
use ultar_hal_netlink::NetError;
use ultar_netproto::dhcp::Lease;

/// Metric of the Wi-Fi default route (wired links win).
pub const WIFI_METRIC: u32 = 600;

/// The radio.
pub trait WifiDriver: Send {
    /// Station interfaces.
    fn interfaces(&mut self) -> Result<Vec<WifiInterface>, NetError>;
    /// Starts a scan.
    fn trigger_scan(&mut self, ifindex: u32) -> Result<(), NetError>;
    /// Starts a scan that also probes for each of `ssids` by name (hidden networks). A
    /// driver without directed probes scans for every network that sends its name.
    fn trigger_scan_for(&mut self, ifindex: u32, ssids: &[Vec<u8>]) -> Result<(), NetError> {
        let _ = ssids;
        self.trigger_scan(ifindex)
    }
    /// Results of the last scan.
    fn scan_results(&mut self, ifindex: u32) -> Result<Vec<Bss>, NetError>;
    /// Associates.
    fn connect(&mut self, ifindex: u32, p: &ConnectParams) -> Result<(), NetError>;
    /// Sends one SAE authentication frame (`data`: transaction, status, SAE fields); the
    /// answers arrive as [`WifiEvent::AuthFrame`].
    fn authenticate(
        &mut self,
        _ifindex: u32,
        _to: &Bss,
        _ssid: &[u8],
        _data: &[u8],
    ) -> Result<(), NetError> {
        Err(NetError::Unavailable)
    }
    /// Associates after the authentication frames succeeded (management frames protected).
    fn associate(&mut self, _ifindex: u32, _p: &ConnectParams) -> Result<(), NetError> {
        Err(NetError::Unavailable)
    }
    /// Leaves.
    fn disconnect(&mut self, ifindex: u32) -> Result<(), NetError>;
    /// Sends an EAPOL frame.
    fn send_eapol(
        &mut self,
        ifindex: u32,
        to: [u8; 6],
        frame: &[u8],
        encrypt: bool,
    ) -> Result<(), NetError>;
    /// Installs a key (pairwise with `peer`, else group).
    fn install_key(
        &mut self,
        ifindex: u32,
        peer: Option<[u8; 6]>,
        index: u8,
        key: &[u8],
        rsc: &[u8; 8],
    ) -> Result<(), NetError>;
    /// Opens the port.
    fn authorize(&mut self, ifindex: u32, peer: [u8; 6]) -> Result<(), NetError>;
    /// Signal of the access point (dBm).
    fn signal(&mut self, ifindex: u32, peer: [u8; 6]) -> Result<Option<i8>, NetError>;
    /// Next event (no wait).
    fn next_event(&mut self) -> Result<Option<WifiEvent>, NetError>;
    /// Descriptor to wait on.
    fn fd(&self) -> Option<BorrowedFd<'_>>;
    /// A second descriptor to wait on: the EAPOL socket of a kernel without the control port
    /// over nl80211 (Linux before 4.17), while one is open.
    fn eapol_fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
}

impl WifiDriver for Nl80211 {
    fn interfaces(&mut self) -> Result<Vec<WifiInterface>, NetError> {
        let list = stations(Nl80211::interfaces(self)?);
        // Linux starts a Wi-Fi link down (the RK3128 box: wlan0 of esp8089), and a scan on a down
        // link fails (ENETDOWN): the station's link goes up when it is found. The Ultar kernel's is up.
        if let Ok(mut rtnl) = Rtnl::open() {
            for i in &list {
                let _ = rtnl.set_up(i.index, true);
            }
        }
        // no power saving: the station answers at once (on the box it was on, and pages came
        // slowly); a driver that cannot switch it keeps its own setting
        for i in &list {
            let _ = self.set_power_save(i.index, false);
        }
        Ok(list)
    }
    fn trigger_scan(&mut self, ifindex: u32) -> Result<(), NetError> {
        Nl80211::trigger_scan(self, ifindex)
    }
    fn trigger_scan_for(&mut self, ifindex: u32, ssids: &[Vec<u8>]) -> Result<(), NetError> {
        Nl80211::trigger_scan_for(self, ifindex, ssids)
    }
    fn scan_results(&mut self, ifindex: u32) -> Result<Vec<Bss>, NetError> {
        Nl80211::scan_results(self, ifindex)
    }
    fn connect(&mut self, ifindex: u32, p: &ConnectParams) -> Result<(), NetError> {
        Nl80211::connect(self, ifindex, p)
    }
    fn authenticate(
        &mut self,
        ifindex: u32,
        to: &Bss,
        ssid: &[u8],
        data: &[u8],
    ) -> Result<(), NetError> {
        Nl80211::authenticate(self, ifindex, to.bssid, to.freq_mhz, ssid, data)
    }
    fn associate(&mut self, ifindex: u32, p: &ConnectParams) -> Result<(), NetError> {
        Nl80211::associate(self, ifindex, p)
    }
    fn disconnect(&mut self, ifindex: u32) -> Result<(), NetError> {
        Nl80211::disconnect(self, ifindex)
    }
    fn send_eapol(
        &mut self,
        ifindex: u32,
        to: [u8; 6],
        frame: &[u8],
        encrypt: bool,
    ) -> Result<(), NetError> {
        Nl80211::send_eapol(self, ifindex, to, frame, encrypt)
    }
    fn install_key(
        &mut self,
        ifindex: u32,
        peer: Option<[u8; 6]>,
        index: u8,
        key: &[u8],
        rsc: &[u8; 8],
    ) -> Result<(), NetError> {
        Nl80211::install_key(self, ifindex, peer, index, key, rsc)
    }
    fn authorize(&mut self, ifindex: u32, peer: [u8; 6]) -> Result<(), NetError> {
        Nl80211::authorize(self, ifindex, peer)
    }
    fn signal(&mut self, ifindex: u32, peer: [u8; 6]) -> Result<Option<i8>, NetError> {
        Nl80211::signal(self, ifindex, peer)
    }
    fn next_event(&mut self) -> Result<Option<WifiEvent>, NetError> {
        Nl80211::next_event(self, None)
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        Some(Nl80211::fd(self))
    }
    fn eapol_fd(&self) -> Option<BorrowedFd<'_>> {
        Nl80211::pae_fd(self)
    }
}

/// The IP side of one interface.
pub trait IpLayer: Send {
    /// Opens the DHCP socket on `ifname`.
    fn open(&mut self, ifname: &str) -> Result<(), NetError>;
    /// Closes it.
    fn close(&mut self);
    /// Sends a DHCP message.
    fn send(&mut self, to: Ipv4Addr, bytes: &[u8]) -> Result<(), NetError>;
    /// A waiting DHCP answer (no wait).
    fn recv(&mut self, buf: &mut [u8]) -> Result<Option<usize>, NetError>;
    /// Puts the lease on `ifname`: address, default route.
    fn configure(&mut self, ifname: &str, lease: &Lease) -> Result<(), NetError>;
    /// Takes every IPv4 address of `ifname` away.
    fn deconfigure(&mut self, ifname: &str) -> Result<(), NetError>;
    /// Descriptor to wait on.
    fn fd(&self) -> Option<BorrowedFd<'_>>;
    /// The kernel runs DHCP on the interface itself: no own client, the lease is read back.
    fn kernel_dhcp(&self) -> bool {
        false
    }
    /// The address the kernel holds on `ifname` (only with [`IpLayer::kernel_dhcp`]).
    fn kernel_lease(&mut self, _ifname: &str) -> Option<Lease> {
        None
    }
}

/// [`IpLayer`] of the Ultar kernel: its DHCP client takes the address as soon as the port of
/// the Wi-Fi link opens; this side reads the interface's IPv4 state back through the HAL.
#[derive(Debug)]
pub struct UltarIp {
    interfaces: Interfaces,
}

impl UltarIp {
    /// The Ultar kernel's IPv4 state below `root`, if this kernel reports one (Linux does not).
    pub fn on(root: &Path) -> Option<UltarIp> {
        let interfaces = Interfaces::new(root);
        interfaces
            .list()
            .iter()
            .any(|i| i.ipv4.is_some())
            .then_some(UltarIp { interfaces })
    }
}

/// The lease in the kernel's IPv4 state (`None` unless it holds an address).
pub fn lease_of(s: &Ipv4State) -> Option<Lease> {
    if s.fixed || s.state != "bound" {
        return None;
    }
    let (a, p) = s.address.as_deref()?.split_once('/')?;
    Some(Lease {
        address: a.parse().ok()?,
        prefix: p.parse().ok()?,
        router: s.gateway.as_deref().and_then(|g| g.parse().ok()),
        dns: s
            .dns
            .iter()
            .filter_map(|d| d.parse().ok())
            .take(3)
            .collect(),
        server: Ipv4Addr::UNSPECIFIED,
        seconds: s.lease_secs.unwrap_or(0),
    })
}

impl IpLayer for UltarIp {
    fn open(&mut self, _ifname: &str) -> Result<(), NetError> {
        Ok(())
    }
    fn close(&mut self) {}
    fn send(&mut self, _to: Ipv4Addr, _bytes: &[u8]) -> Result<(), NetError> {
        Ok(())
    }
    fn recv(&mut self, _buf: &mut [u8]) -> Result<Option<usize>, NetError> {
        Ok(None)
    }
    fn configure(&mut self, _ifname: &str, _lease: &Lease) -> Result<(), NetError> {
        Ok(())
    }
    fn deconfigure(&mut self, _ifname: &str) -> Result<(), NetError> {
        Ok(())
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
    fn kernel_dhcp(&self) -> bool {
        true
    }
    fn kernel_lease(&mut self, ifname: &str) -> Option<Lease> {
        let list = self.interfaces.list();
        let ipv4 = list.iter().find(|i| i.name == ifname)?.ipv4.as_ref()?;
        lease_of(ipv4)
    }
}

/// [`IpLayer`] of Linux.
#[derive(Debug, Default)]
pub struct LinuxIp {
    socket: Option<DhcpSocket>,
}

impl IpLayer for LinuxIp {
    fn open(&mut self, ifname: &str) -> Result<(), NetError> {
        self.socket = Some(DhcpSocket::open(ifname)?);
        Ok(())
    }
    fn close(&mut self) {
        self.socket = None;
    }
    fn send(&mut self, to: Ipv4Addr, bytes: &[u8]) -> Result<(), NetError> {
        self.socket
            .as_ref()
            .ok_or(NetError::NoDevice)?
            .send(to, bytes)
    }
    fn recv(&mut self, buf: &mut [u8]) -> Result<Option<usize>, NetError> {
        match &self.socket {
            Some(s) => s.recv(buf),
            None => Ok(None),
        }
    }
    fn configure(&mut self, ifname: &str, lease: &Lease) -> Result<(), NetError> {
        let mut rtnl = Rtnl::open()?;
        let link = rtnl.link(ifname)?;
        rtnl.flush_v4(link.index)?;
        rtnl.add_address(link.index, IpAddr::V4(lease.address), lease.prefix)?;
        if let Some(router) = lease.router {
            rtnl.add_route(&Route {
                dst: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
                prefix: 0,
                gateway: Some(IpAddr::V4(router)),
                oif: link.index,
                metric: WIFI_METRIC,
                origin: Origin::Dhcp,
            })?;
        }
        Ok(())
    }
    fn deconfigure(&mut self, ifname: &str) -> Result<(), NetError> {
        let mut rtnl = Rtnl::open()?;
        let link = rtnl.link(ifname)?;
        rtnl.flush_v4(link.index)
    }
    fn fd(&self) -> Option<BorrowedFd<'_>> {
        use std::os::fd::AsFd;
        self.socket.as_ref().map(|s| s.as_fd())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ultar_kernel_lease_is_read_back() {
        let text = "mode=dhcp\nstate=bound\nactive=0\nlink_changes=1\naddress=172.25.88.2/24\n\
                    gateway=172.25.88.209\ndns=172.25.88.209 9.9.9.9\nserver=172.25.88.209\nlease=3599\n";
        let l = lease_of(&Ipv4State::parse(text)).unwrap();
        assert_eq!(l.address, Ipv4Addr::new(172, 25, 88, 2));
        assert_eq!(l.prefix, 24);
        assert_eq!(l.router, Some(Ipv4Addr::new(172, 25, 88, 209)));
        assert_eq!(
            l.dns,
            vec![Ipv4Addr::new(172, 25, 88, 209), Ipv4Addr::new(9, 9, 9, 9)]
        );
        assert_eq!(l.seconds, 3599);
        assert_eq!(
            lease_of(&Ipv4State::parse("mode=dhcp\nstate=selecting\n")),
            None
        );
    }
}

/// The interfaces for a connection: a driver's Wi-Fi Direct companion (`p2p0` beside `wlan0`, as
/// esp8089 on the TV box makes it) is left out while a proper station is there - the box had
/// connected through p2p0, a virtual interface of the same radio, and pages came slowly.
pub fn stations(list: Vec<WifiInterface>) -> Vec<WifiInterface> {
    let is_p2p = |i: &WifiInterface| i.name.starts_with("p2p");
    if list.iter().any(|i| !is_p2p(i)) {
        list.into_iter().filter(|i| !is_p2p(i)).collect()
    } else {
        list
    }
}

#[cfg(test)]
mod station_tests {
    use super::*;

    fn named(index: u32, name: &str) -> WifiInterface {
        WifiInterface {
            index,
            name: name.into(),
            mac: [0; 6],
        }
    }

    #[test]
    fn the_wi_fi_direct_companion_is_left_out_beside_a_station() {
        let got = stations(vec![named(5, "p2p0"), named(4, "wlan0")]);
        assert_eq!(got.iter().map(|i| i.index).collect::<Vec<_>>(), [4]);
        // alone it stays (better than no Wi-Fi)
        assert_eq!(stations(vec![named(5, "p2p0")]).len(), 1);
    }
}
