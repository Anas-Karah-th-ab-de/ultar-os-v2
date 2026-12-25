//! The lock screen's status icon from `net.state`, its line "Encrypted · start chain checked"
//! from `security.state` (only when proven, rule R8) and "SSH access on" (OFFEN-PLAN 7.6), and how the app shows in debug output.

use super::lock::{Feeds, LockApp};
use crate::lock::Network;
use ultar_bus::messages::call::CallState;
use ultar_bus::messages::media::MediaState;
use ultar_bus::messages::net::NetState;
use ultar_bus::messages::power::PowerActions;
use ultar_bus::messages::security::{lock_line, ssh_line, SecurityFacts};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::Changed;
use ultar_bus::messages::shell::ShellPerson;
use ultar_bus::Client;

impl Feeds {
    /// The lock screen's subscriptions (none without the bus).
    pub(super) fn new(client: Option<&Client>) -> Feeds {
        Feeds {
            power: client.and_then(|c| c.subscribe::<PowerActions>().ok()),
            media: client.and_then(|c| c.subscribe::<MediaState>().ok()),
            settings: client.and_then(|c| c.subscribe::<Changed>().ok()),
            call: client.and_then(|c| c.subscribe::<CallState>().ok()),
            session: client.and_then(|c| c.subscribe::<SessionState>().ok()),
            shell: client.and_then(|c| c.subscribe::<ShellPerson>().ok()),
            net: client.and_then(|c| c.subscribe::<NetState>().ok()),
            security: client.and_then(|c| c.subscribe::<SecurityFacts>().ok()),
            settings_known: false,
            next_settings_ms: 0,
            emergency: None,
            pack_dirs: ultar_ui::pack::DIRS.map(str::to_owned).to_vec(),
        }
    }
}

impl LockApp {
    /// Reads the waiting `net.state` notices; `true` when the icon changes.
    pub(super) fn read_net(&mut self) -> bool {
        let mut changed = false;
        while let Some(Ok(Some(n))) = self.feeds.net.as_ref().map(|s| s.try_recv()) {
            let wifi = n
                .wifi_link
                .as_ref()
                .is_some_and(|l| l.state == ultar_bus::messages::net::LinkState::Connected);
            let now = if n.wired_connected() {
                Network::Cable
            } else if wifi || n.ssid.is_some() {
                Network::Wifi
            } else {
                Network::Offline
            };
            changed |= self.state.svc.network != now;
            self.state.svc.network = now;
        }
        while let Some(Ok(Some(f))) = self.feeds.security.as_ref().map(|s| s.try_recv()) {
            let secured = lock_line(Some(&f));
            changed |= self.state.svc.secured != secured;
            self.state.svc.secured = secured;
            let ssh = ssh_line(Some(&f));
            changed |= self.state.svc.ssh != ssh;
            self.state.svc.ssh = ssh;
        }
        changed
    }
}

impl std::fmt::Debug for LockApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LockApp")
            .field("state", &self.state)
            .field("high_contrast", &self.look.high_contrast)
            .finish_non_exhaustive()
    }
}
