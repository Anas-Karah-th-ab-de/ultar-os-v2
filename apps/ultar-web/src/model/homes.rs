//! The addresses in the home network (a router, a printer, a store of files) the person let the
//! browser open: each a name or an address as it was wanted, together with where it led then.
//! A name that leads elsewhere later is another device, and is asked about again.

use super::store::{self, StoreError};
use crate::privacy::guard::{home_ip, public_v6};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::Path;

/// Most remembered addresses.
pub const MAX_HOMES: usize = 200;

/// How long an address may be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// Until the browser ends.
    Now,
    /// From now on, without being asked again.
    Always,
}

/// The addresses that may be opened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Homes {
    allowed: BTreeMap<(String, IpAddr), Kept>,
}

impl Homes {
    /// Whether `host` may be opened while it leads to `ip`, and how long.
    pub fn get(&self, host: &str, ip: IpAddr) -> Option<Kept> {
        self.allowed.get(&(host.to_owned(), ip)).copied()
    }

    /// Whether `host` was allowed, wherever it led.
    pub fn knows(&self, host: &str) -> bool {
        self.allowed.keys().any(|(h, _)| h == host)
    }

    /// The person allowed it. `false` when the list is full.
    pub fn allow(&mut self, host: &str, ip: IpAddr, kept: Kept) -> bool {
        let key = (host.to_owned(), ip);
        if self.allowed.len() >= MAX_HOMES && !self.allowed.contains_key(&key) {
            return false;
        }
        self.allowed.insert(key, kept);
        true
    }

    /// Reads the file; lines `host  address`.
    pub fn load(path: &Path) -> Result<Homes, StoreError> {
        let mut homes = Homes::default();
        for (n, row) in store::read(path)?.into_iter().enumerate() {
            let damaged = StoreError::Damaged(n + 1);
            let [host, ip] = row.as_slice() else {
                return Err(damaged);
            };
            // (whether a public one is still at home, the network says when it is opened)
            let ip = ip.parse::<IpAddr>().ok();
            let ip = ip.filter(|ip| home_ip(*ip) || public_v6(*ip));
            let (Some(ip), true) = (ip, named(host)) else {
                return Err(damaged);
            };
            homes.allow(host, ip, Kept::Always);
        }
        Ok(homes)
    }

    /// Writes what is kept for good.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let kept = self.allowed.iter().filter(|(_, k)| **k == Kept::Always);
        let rows = kept.map(|((host, ip), _)| vec![host.clone(), ip.to_string()]);
        store::write(path, &rows.collect::<Vec<_>>())
    }
}

/// Whether `host` is one as a web address has it.
fn named(host: &str) -> bool {
    let plain = |c: char| c.is_alphanumeric() || "-.:".contains(c);
    !host.is_empty() && host.len() <= 253 && host.chars().all(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_counts_only_while_it_leads_to_the_same_device() {
        let (router, store): (IpAddr, IpAddr) = (
            "192.168.0.1".parse().unwrap(),
            "192.168.0.2".parse().unwrap(),
        );
        let mut homes = Homes::default();
        assert!(!homes.knows("fritz.box"));
        assert!(homes.allow("fritz.box", router, Kept::Always));
        assert!(homes.allow("192.168.0.2", store, Kept::Now));
        assert_eq!(homes.get("fritz.box", router), Some(Kept::Always));
        assert_eq!(homes.get("fritz.box", store), None);
        assert_eq!(homes.get("192.168.0.1", router), None, "not its address");
        assert!(homes.knows("fritz.box") && homes.knows("192.168.0.2"));

        // only what is allowed for good is written
        let dir = std::env::temp_dir().join(format!("ultar-web-homes-{}", std::process::id()));
        let path = dir.join("home.tsv");
        homes.save(&path).unwrap();
        let again = Homes::load(&path).unwrap();
        assert_eq!(again.get("fritz.box", router), Some(Kept::Always));
        assert!(!again.knows("192.168.0.2"));
        // taken back
        homes.allow("fritz.box", router, Kept::Now);
        homes.save(&path).unwrap();
        assert_eq!(Homes::load(&path).unwrap(), Homes::default());
        // a public address, as devices at home have them in IPv6
        let public = "2001:db8:77::1".parse().unwrap();
        homes.allow("fritz.box", public, Kept::Always);
        homes.save(&path).unwrap();
        let again = Homes::load(&path).unwrap();
        assert_eq!(again.get("fritz.box", public), Some(Kept::Always));

        // a file somebody wrote by hand opens neither the internet nor this device
        for bad in [
            "fritz.box\t127.0.0.1\n",
            "fritz.box\t8.8.8.8\n",
            "fritz.box\t::1\n",
            "fritz.box\n",
            "\t192.168.0.1\n",
            "a b\t192.168.0.1\n",
        ] {
            std::fs::write(&path, bad).unwrap();
            assert!(Homes::load(&path).is_err(), "{bad:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
        for i in 0..MAX_HOMES + 1 {
            homes.allow(&format!("h{i}"), router, Kept::Now);
        }
        assert!(!homes.allow("full", router, Kept::Now));
    }
}
