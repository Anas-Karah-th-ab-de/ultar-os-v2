//! A site whose certificate the engine does not take (OFFEN-PLAN 2.25): in place of its page the
//! window says why, in plain words, and leads back.
//!
//! There is no way past it, not even a hidden one. Someone who reads along on the way to a site
//! shows exactly this picture, and the person has no means to tell the two apart; whoever could
//! click it away would do so just then. What is wrong is for the owner of the site to put right.
//! A device in the home network is another matter: hardly one has a certificate somebody vouches
//! for. By its address the browser opens it (`uw.c`, `home_certificate`), so the card of one that
//! was opened by a name leads there.

use super::actions::NOTHING;
use super::{AppError, Browser};
use crate::chrome::refused::{Device, Offer};
use crate::engine::certificate::BadCertificate;
use crate::engine::{TabId, WebEngine};
use crate::model::homes::Kept;
use crate::model::tabs::{By, Tab};
use crate::privacy::gate::sites::Why;
use crate::privacy::guard::{self, Place};
use std::net::IpAddr;
use std::time::{SystemTime, UNIX_EPOCH};

/// What the clock of this device says, in seconds since 1970.
fn clock() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// `url` with the address `ip` in place of the name.
fn at_address(url: &str, ip: IpAddr) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(end);
    let port = match host.rsplit_once(':') {
        Some((_, port)) if port.parse::<u16>().is_ok() => format!(":{port}"),
        _ => String::new(),
    };
    Some(match ip {
        IpAddr::V4(ip) => format!("{scheme}://{ip}{port}{path}"),
        IpAddr::V6(ip) => format!("{scheme}://[{ip}]{port}{path}"),
    })
}

impl<E: WebEngine> Browser<E> {
    /// The engine did not load `url` in `tab`, because of this certificate.
    pub(super) fn bad_certificate(
        &mut self,
        tab: TabId,
        url: String,
        certificate: BadCertificate,
    ) -> Result<(), AppError> {
        let host = crate::url::host_of(&url);
        let Some(t) = self.state.tabs.by_engine(tab) else {
            return Ok(());
        };
        // (the person was quicker and is on the way to another site)
        if crate::url::host_of(&t.url) != host {
            return Ok(());
        }
        t.url = url;
        t.title.clear();
        t.crashed = false;
        t.refuse(Why::Certificate(certificate.flaw(clock())));
        self.engine.load(tab, NOTHING)?;
        Ok(())
    }

    /// What the card offers when the certificate of the page of `tab` is not taken.
    pub(super) fn offer_back(&self, tab: &Tab) -> Offer {
        let named = !matches!(guard::place_of(&tab.url), Some(Place::Address(_)));
        Offer::Back(self.at_home(tab).map(|ip| match named {
            true => Device::Named(ip),
            // (the first one it showed was taken)
            false => Device::Changed,
        }))
    }

    /// The card's way back (`browser.refused.back`): to the page before, or to the start page
    /// when there was none.
    pub(super) fn leave_refused(&mut self) -> Result<(), AppError> {
        let tab = self.state.tabs.active();
        if tab.is_some_and(|t| t.can_back || self.home_back(t)) {
            return self.history_step(true);
        }
        self.leave_home()?;
        if let Some(tab) = self.state.tabs.active_mut() {
            (tab.url, tab.title, tab.refused) = (String::new(), String::new(), None);
        }
        self.refresh()?;
        if let Some(field) = self.chrome.start_search {
            let _ = self.ui.focus(field);
        }
        Ok(())
    }

    /// Opens the device in the home network that was opened by a name at its address
    /// (`browser.local.address`): it is the one the person allowed.
    pub(super) fn open_address(&mut self) -> Result<(), AppError> {
        let tab = self.state.tabs.active().cloned();
        let ip = tab.as_ref().and_then(|t| self.at_home(t));
        let url = tab.zip(ip).and_then(|(t, ip)| at_address(&t.url, ip));
        let (Some(ip), Some(url)) = (ip, url) else {
            return Ok(());
        };
        self.state.homes.allow(&ip.to_string(), ip, Kept::Now);
        self.load_for(&url, By::Person)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_takes_the_place_of_the_name_alone() {
        let router: IpAddr = "192.168.0.1".parse().unwrap();
        let sixth: IpAddr = "fd00::1".parse().unwrap();
        for (url, ip, wants) in [
            ("https://fritz.box/", router, "https://192.168.0.1/"),
            ("https://fritz.box", router, "https://192.168.0.1"),
            (
                "https://nas.local:5001/a/b?c=d:1#e",
                router,
                "https://192.168.0.1:5001/a/b?c=d:1#e",
            ),
            (
                "https://nas.local:5001?x",
                sixth,
                "https://[fd00::1]:5001?x",
            ),
        ] {
            assert_eq!(at_address(url, ip).as_deref(), Some(wants));
        }
        assert_eq!(at_address("about:blank", router), None);
    }
}
