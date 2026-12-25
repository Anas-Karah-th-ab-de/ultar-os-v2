//! The tunnel on the Ultar kernel (`docs/archiv/integration/vpn-sperre.md`): the kernel takes no changes
//! over netlink, the interface is set up through `/sys/class/net/<if>/ultar_ipv4` and `ultar_ipv6`;
//! and it has a lock, `/sys/kernel/ultar/vpn`, that lets nothing around a full tunnel.
//!
//! IPv6 goes through the tunnel while the device uses IPv6 at all (setting `network.ipv6`) and the
//! file names an address of it. Otherwise it goes nowhere: the lock keeps it from going around.
//!
//! The lock is the kernel's: it holds when the tunnel breaks, when this service ends and starts
//! again, and when the device changes from one network to another. Only switching the VPN off (or
//! deleting the tunnel) opens it. A tunnel for some networks only (`AllowedIPs` without `0.0.0.0/0`) has none.
//!
//! It holds over a restart of the device as well: the kernel begins locked (`start`) when it was
//! locked when the device went off, and waits for this service's first word.

use crate::conf::TunnelConf;
use crate::tunnel::{halves, io, TunnelError, DEFAULT_MTU};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use ultar_hal_netlink::NetError;

/// Router of the tunnel's routes: an address nobody has (RFC 7600), the kernel's interface answers for
/// it. With one next hop for everything one neighbour is known instead of one per destination.
const ROUTER: &str = "192.0.0.8";
const EAFNOSUPPORT: i32 = 97;

/// The kernel's lock below `root`.
pub fn control(root: &Path) -> PathBuf {
    root.join("sys/kernel/ultar/vpn")
}

/// Opens the lock (nothing to do on another kernel).
pub fn unlock(root: &Path) {
    let file = control(root);
    if file.exists() {
        let _ = std::fs::write(file, "aus");
    }
}

/// The kernel's side of one tunnel.
#[derive(Debug)]
pub struct Kernel {
    root: PathBuf,
    /// everything goes through the tunnel: the lock holds
    full: bool,
    /// the tunnel names name servers of its own: one with an IPv4 address, one with an IPv6 address
    dns: [bool; 2],
    /// it carries IPv6 (until the interface is there: expected to)
    six: bool,
    /// the state of its IPv6
    state: PathBuf,
}

impl Kernel {
    /// The Ultar kernel's controls below `root`; `None` on another kernel.
    pub fn at(root: &Path, conf: &TunnelConf) -> Option<Kernel> {
        control(root).exists().then(|| Kernel {
            root: root.to_owned(),
            full: conf.allowed.iter().any(|(n, p)| n.is_ipv4() && *p == 0),
            dns: [IpAddr::is_ipv4, IpAddr::is_ipv6].map(|is| conf.dns.iter().any(is)),
            six: conf.addresses.iter().any(|(a, _)| a.is_ipv6()),
            state: PathBuf::new(),
        })
    }

    /// Whether programs may ask the name server of the own network: only when no name server of the
    /// tunnel can be asked – nobody would find an address any more.
    fn names(&self) -> bool {
        self.full && !(self.dns[0] || self.dns[1] && self.six)
    }

    /// Whether the tunnel carries IPv6 now.
    pub fn carries_ipv6(&self) -> bool {
        self.six
    }

    fn lock(&self, line: &str) -> Result<(), TunnelError> {
        std::fs::write(control(&self.root), line).map_err(io)
    }

    /// The server's name is looked for: only that may leave. Under a tunnel for some networks
    /// nothing is locked, also not what a full one used before (or the start of the device) left
    /// locked: the name would never be found.
    pub fn looking(&self) -> Result<(), TunnelError> {
        self.lock(if self.full { "dns" } else { "aus" })
    }

    /// The server is at `at` (also after it moved).
    pub fn server(&self, at: &SocketAddr) -> Result<(), TunnelError> {
        let word = if self.full { "nur" } else { "weg" };
        let names = if self.names() { " namen" } else { "" };
        self.lock(&format!("{word} {} {}{names}", at.ip(), at.port()))
    }

    /// Address, MTU and routes of interface `name` of the tunnel to `server`.
    pub fn configure(
        &mut self,
        name: &str,
        conf: &TunnelConf,
        server: &SocketAddr,
    ) -> Result<(), TunnelError> {
        let of = self.root.join("sys/class/net").join(name);
        for line in lines(conf) {
            std::fs::write(of.join("ultar_ipv4"), line).map_err(io)?;
        }
        let four = conf.addresses.iter().any(|(a, _)| a.is_ipv4());
        self.state = of.join("ultar_ipv6");
        match line6(conf).map(|l| std::fs::write(&self.state, l)) {
            Some(Err(e)) if !four => return Err(io(e)),
            None if !four => return Err(TunnelError::Kernel(NetError::Kernel(EAFNOSUPPORT))),
            _ => {}
        }
        self.look_again(server)
    }

    /// Whether IPv6 was switched on or off since: which name servers can be asked depends on it.
    pub fn look_again(&mut self, server: &SocketAddr) -> Result<(), TunnelError> {
        let state = std::fs::read_to_string(&self.state).unwrap_or_default();
        let before = (self.names(), self.six);
        self.six = state.lines().any(|l| l == "state=on");
        if before.0 != self.names() {
            self.server(server)?;
        }
        Ok(())
    }
}

/// The MTU, and what the interface is told about IPv4, in this order.
fn lines(conf: &TunnelConf) -> Vec<String> {
    let mtu = conf.mtu.unwrap_or(DEFAULT_MTU).clamp(576, 1500);
    let mut v = vec![format!("mtu {mtu}")];
    let Some((address, prefix)) = conf.addresses.iter().find(|(a, _)| a.is_ipv4()) else {
        return v;
    };
    v.push(format!("static {address}/{prefix}"));
    let route = |net: &IpAddr, prefix: u8| format!("route add {net}/{prefix} {ROUTER} 1");
    for (net, prefix) in conf.allowed.iter().filter(|(n, _)| n.is_ipv4()) {
        if *prefix == 0 {
            // two halves: more exact than the default route of any card
            v.extend(halves(false).iter().map(|(n, p)| route(n, *p)));
        } else {
            v.push(route(net, *prefix));
        }
    }
    v
}

/// What it is told about IPv6; `None`: the tunnel carries none. (IPv6 needs 1280 bytes; `conf` takes
/// no smaller MTU.)
fn line6(conf: &TunnelConf) -> Option<String> {
    let (address, _) = conf.addresses.iter().find(|(a, _)| a.is_ipv6())?;
    let nets = conf.allowed.iter().filter(|(n, _)| n.is_ipv6());
    let nets: Vec<String> = nets.map(|(n, p)| format!("{n}/{p}")).collect();
    Some(format!("tunnel {address} {}", nets.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conf;

    fn conf(allowed: &str, more: &str) -> TunnelConf {
        let private = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
        let public = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";
        let text = format!(
            "[Interface]\nPrivateKey = {private}\nAddress = 10.9.0.2/32, fd00::2/128\n{more}\n\
             [Peer]\nPublicKey = {public}\nEndpoint = 198.51.100.7:51820\nAllowedIPs = {allowed}\n"
        );
        conf::parse(&text).unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn root(name: &str) -> PathBuf {
        let r = std::env::temp_dir().join(format!("vpnd-ultar-{name}-{}", std::process::id()));
        std::fs::create_dir_all(r.join("sys/kernel/ultar")).unwrap();
        r
    }

    #[test]
    fn a_full_tunnel_locks_before_the_server_is_known() {
        let r = root("voll");
        let full = conf("0.0.0.0/0, ::/0", "DNS = 10.9.0.1");
        assert!(Kernel::at(&r, &full).is_none(), "another kernel");
        std::fs::write(control(&r), "aus").unwrap();
        let now = || std::fs::read_to_string(control(&r)).unwrap();
        let k = Kernel::at(&r, &full).unwrap();
        k.looking().unwrap();
        assert_eq!(now(), "dns");
        k.server(&"198.51.100.7:51820".parse().unwrap()).unwrap();
        assert_eq!(now(), "nur 198.51.100.7 51820");
        k.server(&"[2001:db8::1]:51820".parse().unwrap()).unwrap();
        assert_eq!(now(), "nur 2001:db8::1 51820");
        // without a name server of its own the network's may be asked
        let k = Kernel::at(&r, &conf("0.0.0.0/0", "")).unwrap();
        k.server(&"198.51.100.7:51820".parse().unwrap()).unwrap();
        assert_eq!(now(), "nur 198.51.100.7 51820 namen");
        unlock(&r);
        assert_eq!(now(), "aus");
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_tunnel_for_some_networks_locks_nothing() {
        let r = root("teil");
        let k = |r: &Path| Kernel::at(r, &conf("10.9.0.0/24", "")).unwrap();
        // whatever was locked before: a full tunnel, or the kernel since the device was switched on
        for before in ["aus", "nur 192.0.2.9 51820", "start"] {
            std::fs::write(control(&r), before).unwrap();
            k(&r).looking().unwrap();
            assert_eq!(
                std::fs::read_to_string(control(&r)).unwrap(),
                "aus",
                "{before}"
            );
        }
        let k = k(&r);
        k.server(&"198.51.100.7:51820".parse().unwrap()).unwrap();
        assert_eq!(
            std::fs::read_to_string(control(&r)).unwrap(),
            "weg 198.51.100.7 51820"
        );
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn the_interface_gets_address_mtu_and_routes() {
        let full = conf("0.0.0.0/0, ::/0", "MTU = 1380");
        let v = lines(&full);
        assert_eq!(line6(&full).unwrap(), "tunnel fd00::2 ::/0");
        assert_eq!(
            v,
            [
                "mtu 1380",
                "static 10.9.0.2/32",
                "route add 0.0.0.0/1 192.0.0.8 1",
                "route add 128.0.0.0/1 192.0.0.8 1",
            ]
        );
        let some = conf("10.9.0.0/24, fd00::/64, 2001:db8:5::/48", "");
        assert_eq!(lines(&some)[2..], ["route add 10.9.0.0/24 192.0.0.8 1"]);
        let six = line6(&some).unwrap();
        assert_eq!(six, "tunnel fd00::2 fd00::/64,2001:db8:5::/48");
        let mut four = some;
        four.addresses.retain(|(a, _)| a.is_ipv4());
        assert_eq!(line6(&four), None);
    }

    /// The tunnel's only name server has an IPv6 address: with IPv6 off nobody could ask it.
    #[test]
    fn a_name_server_can_be_asked_whatever_ipv6_is() {
        let r = root("namen");
        std::fs::write(control(&r), "aus").unwrap();
        let of = r.join("sys/class/net/ultar-vpn0");
        std::fs::create_dir_all(&of).unwrap();
        let now = || std::fs::read_to_string(control(&r)).unwrap();
        let server = "198.51.100.7:51820".parse().unwrap();
        for (dns, off) in [("fd00::1", " namen"), ("fd00::1, 10.9.0.1", "")] {
            let c = conf("0.0.0.0/0, ::/0", &format!("DNS = {dns}"));
            let mut k = Kernel::at(&r, &c).unwrap();
            k.server(&server).unwrap();
            assert_eq!(now(), "nur 198.51.100.7 51820", "closed until it is known");
            // (this file only keeps what is written; the kernel answers with its state)
            k.configure("ultar-vpn0", &c, &server).unwrap();
            assert_eq!(now(), format!("nur 198.51.100.7 51820{off}"), "IPv6 is off");
            assert!(!k.carries_ipv6());
            std::fs::write(of.join("ultar_ipv6"), "state=on\nmode=tunnel\n").unwrap();
            k.look_again(&server).unwrap();
            assert_eq!(now(), "nur 198.51.100.7 51820", "switched on meanwhile");
            assert!(k.carries_ipv6());
        }
        let _ = std::fs::remove_dir_all(&r);
    }
}
