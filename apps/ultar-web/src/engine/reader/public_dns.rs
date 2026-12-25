//! Names on the direct route (the TV box, `ultar-web --direct`): resolved by the system, and
//! only addresses on the internet are kept. Without Tor a name could otherwise lead a page to
//! this device or the local network (DNS rebinding past the guard, which sees only the name).

use crate::privacy::gate::home::{outside, System};
use crate::privacy::guard::local_ip;
use std::net::SocketAddr;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

/// The system's resolver, keeping only public addresses.
#[derive(Debug, Default)]
pub struct PublicResolver {
    system: DefaultResolver,
}

impl Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let all = self.system.resolve(uri, config, timeout)?;
        let mut kept = self.empty();
        for addr in outside(&System, &all) {
            kept.push(addr);
        }
        if kept.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(kept)
    }
}

/// The addresses of `all` a page may reach, as far as they say it themselves ([`outside`] asks
/// the network, too). The tests' own server on this machine passes in test builds only.
pub fn public(all: &[SocketAddr]) -> Vec<SocketAddr> {
    all.iter()
        .copied()
        .filter(|a| !local_ip(a.ip()) || (cfg!(test) && a.ip().is_loopback()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_internet_addresses_are_kept() {
        let all: Vec<SocketAddr> = [
            "93.184.215.14:443",
            "192.168.1.1:443",
            "10.0.0.7:80",
            "169.254.1.1:80",
            "[fd00::1]:443",
            "[2606:2800:21f:cb07:6820:80da:af6b:8b2c]:443",
            "[::ffff:192.168.0.1]:80",
        ]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
        let kept = public(&all);
        assert_eq!(
            kept,
            vec![all[0], all[5]],
            "the router, the LAN and link-local stay out"
        );
    }
}
