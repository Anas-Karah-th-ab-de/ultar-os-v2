//! Which card a core drives, and what the others are at ([`crate::wifi::cards`]).

use super::{ScanState, WifiCore};
use ultar_bus::messages::net::{JoinOutcome, NetOutcome};
use ultar_hal_netlink::nl80211::WifiInterface;

/// This card among others.
#[derive(Default)]
pub(super) struct Among {
    /// Its interface is given from outside.
    given: bool,
    /// Networks that are not its to join by itself.
    pub(super) taken: Vec<Vec<u8>>,
}

impl WifiCore {
    pub(super) fn find_interface(&mut self) {
        if self.iface.is_none() && !self.among.given {
            self.iface = self.interfaces().into_iter().next();
        }
    }

    /// Every card the kernel has.
    pub(in crate::wifi) fn interfaces(&mut self) -> Vec<WifiInterface> {
        let list = self.driver.as_mut().and_then(|d| d.interfaces().ok());
        list.unwrap_or_default()
    }

    /// The card this core drives.
    pub(in crate::wifi) fn interface(&self) -> Option<&WifiInterface> {
        self.iface.as_ref()
    }

    /// From now on this core drives `card` and looks for none itself.
    pub(in crate::wifi) fn hold(&mut self, card: Option<WifiInterface>) {
        self.among.given = true;
        if self.iface != card {
            self.leave(JoinOutcome::NoDevice);
            self.end_scan(Err(NetOutcome::NoDevice));
            self.scan = ScanState::default();
            self.iface = card;
            self.reconnect_at = Some(0);
        }
    }

    /// The network it is in, or on its way to.
    pub(in crate::wifi) fn busy_with(&self) -> Option<&[u8]> {
        let link = self.link.as_ref().map(|l| l.ssid.as_slice());
        let join = self.join.as_ref().map(|j| j.ssid.as_slice());
        join.filter(|s| !s.is_empty()).or(link)
    }

    /// Networks this card does not join by itself.
    pub(in crate::wifi) fn leave_alone(&mut self, networks: Vec<Vec<u8>>) {
        self.among.taken = networks;
    }
}
