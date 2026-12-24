//! The tunnel on the Ultar kernel (`docs/integration/vpn-sperre.md`): the kernel takes no changes
//! over netlink, the interface is set up through `/sys/class/net/<if>/ultar_ipv4`; and it has a lock,
//! `/sys/kernel/ultar/vpn`, that lets nothing around a full tunnel.
//!
//! The lock is the kernel's: it holds when the tunnel breaks, when this service ends and starts
//! again, and when the device changes from one network to another. Only switching the VPN off (or
//! deleting the tunnel) opens it. A tunnel for some networks only (`AllowedIPs` without `0.0.0.0/0`) has none.
//!
//! It holds over a restart of the device as well: the kernel begins locked (`start`) when it was locked
//! when the device went off, and waits for this service's first word.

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
    /// the tunnel names its own name servers
    dns: bool,
}

impl Kernel {
    /// The Ultar kernel's controls below `root`; `None` on another kernel.
    pub fn at(root: &Path, conf: &TunnelConf) -> Option<Kernel> {
        control(root).exists().then(|| Kernel {
            root: root.to_owned(),
            full: conf.allowed.iter().any(|(n, p)| n.is_ipv4() && *p == 0),
            dns: conf.dns.iter().any(IpAddr::is_ipv4),
        })
    }

    fn lock(&self, line: &str) -> Result<(), TunnelError> {
        std::fs::write(control(&self.root), line).map_err(io)
    }

    /// The server's name is looked for: only that may leave. Under a tunnel for some networks nothing is
    /// locked, also not what a full one used before (or the start of the device) left locked: the name
    /// would never be found.
    pub fn looking(&self) -> Result<(), TunnelError> {
        self.lock(if self.full { "dns" } else { "aus" })
    }

    /// The server is at `at` (also after it moved).
    pub fn server(&self, at: &SocketAddr) -> Result<(), TunnelError> {
        // an IPv6 server: the kernel's tunnel knows none, and without a way for it the lock stays
        let IpAddr::V4(ip) = at.ip() else {
            return Err(TunnelError::Kernel(NetError::Kernel(EAFNOSUPPORT)));
        };
        let word = if self.full { "nur" } else { "weg" };
        let names = if self.full && !self.dns { " namen" } else { "" };
        self.lock(&format!("{word} {ip} {}{names}", at.port()))
    }

    /// Address, MTU and routes of interface `name`. The kernel's tunnel carries IPv4; what the file says
    /// about IPv6 is left out (the lock keeps IPv6 from going around the tunnel).
    pub fn configure(&self, name: &str, conf: &TunnelConf) -> Result<(), TunnelError> {
        let file = self
            .root
            .join("sys/class/net")
            .join(name)
            .join("ultar_ipv4");
        for line in lines(conf).ok_or(TunnelError::Kernel(NetError::Kernel(EAFNOSUPPORT)))? {
            std::fs::write(&file, line).map_err(io)?;
        }
        Ok(())
    }
}

/// What is written to the interface, in this order; `None`: the tunnel has no IPv4 address.
fn lines(conf: &TunnelConf) -> Option<Vec<String>> {
    let (address, prefix) = conf.addresses.iter().find(|(a, _)| a.is_ipv4())?;
    let mut v = vec![
        format!("mtu {}", conf.mtu.unwrap_or(DEFAULT_MTU).clamp(576, 1500)),
        format!("static {address}/{prefix}"),
    ];
    let route = |net: &IpAddr, prefix: u8| format!("route add {net}/{prefix} {ROUTER} 1");
    for (net, prefix) in conf.allowed.iter().filter(|(n, _)| n.is_ipv4()) {
        if *prefix == 0 {
            // two halves: more exact than the default route of any card
            v.extend(halves(false).iter().map(|(n, p)| route(n, *p)));
        } else {
            v.push(route(net, *prefix));
        }
    }
    Some(v)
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
        assert!(k.server(&"[2001:db8::1]:51820".parse().unwrap()).is_err());
        assert_eq!(now(), "nur 198.51.100.7 51820", "the lock stays");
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
            assert_eq!(std::fs::read_to_string(control(&r)).unwrap(), "aus", "{before}");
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
        let v = lines(&conf("0.0.0.0/0, ::/0", "MTU = 1380")).unwrap();
        assert_eq!(
            v,
            [
                "mtu 1380",
                "static 10.9.0.2/32",
                "route add 0.0.0.0/1 192.0.0.8 1",
                "route add 128.0.0.0/1 192.0.0.8 1",
            ]
        );
        let v = lines(&conf("10.9.0.0/24, fd00::/64", "")).unwrap();
        assert_eq!(v[2..], ["route add 10.9.0.0/24 192.0.0.8 1"]);
    }
}
