//! Clicks of the Wi-Fi and VPN parts of the quick settings (CLICKS qs.wifi.list, qs.vpn,
//! qs.vpn.list): the networks page, the join dialog and the VPN connections. The typed
//! password never enters the shell's state: the app takes it out of the field and hands it
//! to [`Shell::join_with`], which puts it into the one `net.join` call.

use super::bar::{launch, SETTINGS};
use super::sheets::service;
use super::{Effect, Opening, Outcome, Shell};
use crate::model::quick::TileId;
use crate::model::services::Call;
use crate::model::wifi::{self, NetworkClick};
use crate::model::{Open, QuickPage};
use crate::view::Target;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{JoinOutcome, WifiSecurity};
use ultar_netui::join::{Joined, HIDDEN_SECURITY};
use ultar_ui::event::ActionKind;

/// Settings > Network > VPN (where `.conf` files are imported).
pub const VPN_SETTINGS: &str = "network/vpn";

fn show(s: &mut Shell, page: QuickPage, calls: Vec<Call>) -> Outcome {
    s.d.open = Open::Quick(page);
    let mut out = service(None);
    out.effects.extend(calls.into_iter().map(Effect::Service));
    out
}

/// qs.wifi.list / qs.vpn.list: the page of the tile's list part.
pub(super) fn more(s: &mut Shell, id: TileId) -> Option<Outcome> {
    match id {
        // The networks page asks for a fresh list and the saved names (without the network
        // service the page only says so).
        TileId::Wifi => Some(wifi_page(s)),
        TileId::Vpn => Some(show(s, QuickPage::Vpn, Vec::new())),
        _ => None,
    }
}

/// The Wi-Fi page; it asks the network service for the networks when there is one.
pub(super) fn wifi_page(s: &mut Shell) -> Outcome {
    let calls = if s.d.svc.net.is_some() {
        vec![Call::Networks, Call::Known, Call::Saved]
    } else {
        Vec::new()
    };
    show(s, QuickPage::Wifi, calls)
}

/// shell.status on the network symbol: the Wi-Fi page directly (again: closed).
pub(super) fn wifi_from_bar(s: &mut Shell) -> Outcome {
    if s.d.open == Open::Quick(QuickPage::Wifi) {
        return s.close();
    }
    let mut out = wifi_page(s);
    out.bar = true;
    out
}

/// qs.vpn: the last used connection on or off; without one, Settings > Network > VPN;
/// without the VPN service its page, which says so.
pub(super) fn vpn_tile(s: &mut Shell) -> Outcome {
    match &s.d.svc.vpn {
        Some(v) if v.profiles.is_empty() => {
            launch(s, SETTINGS, Opening::settings_page(VPN_SETTINGS))
        }
        Some(v) => service(Some(Call::SetVpn(!wifi::vpn_on(v), None))),
        None => show(s, QuickPage::Vpn, Vec::new()),
    }
}

/// A click on the networks page, the join dialog or the VPN page; `None`: not one of them.
pub(super) fn on_popup(s: &mut Shell, target: &Target, kind: &ActionKind) -> Option<Outcome> {
    Some(match (target, kind) {
        // Back in the join dialog: to the networks.
        (Target::QuickBack, ActionKind::Activated)
            if s.d.open == Open::Quick(QuickPage::WifiJoin) =>
        {
            cancel(s)
        }
        (Target::WifiRadio, ActionKind::Toggled(on)) => service(Some(Call::SetWifi(*on))),
        (Target::WifiNetwork(ssid), ActionKind::Activated) => network(s, ssid),
        (Target::WifiForget(_), ActionKind::Activated) if !super::sheets::forgets(s) => {
            Outcome::none()
        }
        (Target::WifiForget(ssid), ActionKind::Activated) => {
            let mut out = service(Some(Call::Forget(ssid.clone())));
            out.effects.push(Effect::Service(Call::Known));
            out.effects.push(Effect::Service(Call::Networks));
            out
        }
        (Target::WifiSettings, ActionKind::Activated) => {
            launch(s, SETTINGS, Opening::settings_page("wifi"))
        }
        // The same calls as Settings › Wi-Fi (S03): leave, connect automatically, hidden.
        (Target::WifiDisconnect, ActionKind::Activated) => service(Some(Call::Disconnect)),
        (Target::WifiAuto(ssid), ActionKind::Toggled(on)) => {
            let mut out = service(Some(Call::SetAutoConnect(ssid.clone(), *on)));
            out.effects.push(Effect::Service(Call::Saved));
            out
        }
        (Target::WifiHidden, ActionKind::Activated) => {
            s.d.svc.wifi.ask_hidden();
            s.d.svc.more.hidden_problem = None;
            show(s, QuickPage::WifiJoin, Vec::new())
        }
        (Target::HiddenSecurity, ActionKind::Selected(i)) => {
            if let Some(security) = HIDDEN_SECURITY.get(*i) {
                s.d.svc.wifi.set_hidden_security(*security);
            }
            service(None)
        }
        (Target::JoinRemember, ActionKind::Toggled(on)) => {
            s.d.svc.wifi.set_remember(*on);
            service(None)
        }
        (Target::JoinCancel, ActionKind::Activated) => cancel(s),
        (Target::VpnSwitch, ActionKind::Toggled(on)) => service(Some(Call::SetVpn(*on, None))),
        (Target::VpnProfile(name), ActionKind::Activated) => {
            service(Some(Call::SetVpn(true, Some(name.clone()))))
        }
        (Target::VpnSettings, ActionKind::Activated) => {
            launch(s, SETTINGS, Opening::settings_page(VPN_SETTINGS))
        }
        _ => return None,
    })
}

/// A network row: join (open or saved), ask for the password, or leave the connected one.
fn network(s: &mut Shell, ssid: &str) -> Outcome {
    match s.d.svc.wifi.click(ssid) {
        NetworkClick::Join(ssid) => service(Some(Call::Join(ssid, None, true))),
        NetworkClick::AskPassword(ssid, security) => {
            s.d.svc.wifi.ask_password(&ssid, security);
            show(s, QuickPage::WifiJoin, Vec::new())
        }
        // a company's network asks for more than a password: Settings has the whole form
        NetworkClick::AskSignIn(_) => launch(s, SETTINGS, Opening::settings_page("wifi")),
        NetworkClick::Disconnect => service(Some(Call::Disconnect)),
        NetworkClick::Nothing => Outcome::none(),
    }
}

/// The join dialog closes without joining (Cancel, Back, Esc).
pub(super) fn cancel(s: &mut Shell) -> Outcome {
    s.d.svc.wifi.cancel_join();
    show(s, QuickPage::Wifi, Vec::new())
}

impl Shell {
    /// Join dialog: Connect or Enter with the typed password (taken out of the field by
    /// the app; an empty one is not sent). Nothing while a try runs.
    pub fn join_with(&mut self, secret: Secret) -> Outcome {
        if self.d.svc.wifi.joining.as_ref().is_some_and(|j| j.hidden) {
            return self.join_hidden_with(secret);
        }
        let Some((ssid, remember)) = self.d.svc.wifi.begin_join(!secret.is_empty()) else {
            return Outcome::none();
        };
        service(Some(Call::Join(ssid, Some(secret), remember)))
    }

    /// The hidden-network step: the typed name (kept by [`Shell::on_hidden_name`]), the
    /// chosen security and the password go into one `net.join_hidden`; a missing name or
    /// password is said at its field instead.
    fn join_hidden_with(&mut self, secret: Secret) -> Outcome {
        let typed = self
            .d
            .svc
            .wifi
            .joining
            .as_ref()
            .map(|j| j.ssid.clone())
            .unwrap_or_default();
        match self.d.svc.wifi.begin_hidden(&typed, !secret.is_empty()) {
            Ok(Some((ssid, security, remember))) => {
                self.d.svc.more.hidden_problem = None;
                let secret = (security != WifiSecurity::Open).then_some(secret);
                service(Some(Call::JoinHidden(ssid, security, secret, remember)))
            }
            Ok(None) => Outcome::none(),
            Err(problem) => {
                self.d.svc.more.hidden_problem = Some(problem);
                service(None)
            }
        }
    }

    /// Text typed into the hidden network's name field: kept in the step (a name is no
    /// secret), so that choosing the security keeps it.
    pub fn on_hidden_name(&mut self, text: &str) -> Outcome {
        if let Some(j) = self
            .d
            .svc
            .wifi
            .joining
            .as_mut()
            .filter(|j| j.hidden && !j.busy)
        {
            j.ssid = text.chars().take(wifi::MAX_SSID).collect();
        }
        Outcome::none()
    }

    /// The answer of `net.join` (`None`: the service did not answer). Connected: back to
    /// the networks, which are asked for again; otherwise the dialog says why. A join
    /// without the dialog that needs a password opens the dialog. The flag: the shell must
    /// say in a notice that joining failed (no dialog shows it).
    pub fn joined(&mut self, ssid: &str, outcome: Option<JoinOutcome>) -> (Outcome, bool) {
        let out = self.joined_outcome(ssid, outcome);
        let silent = out.is_some();
        (out.unwrap_or_else(|| service(None)), !silent)
    }

    fn joined_outcome(&mut self, ssid: &str, outcome: Option<JoinOutcome>) -> Option<Outcome> {
        let shown = self.d.open == Open::Quick(QuickPage::WifiJoin);
        match self.d.svc.wifi.joined(ssid, outcome) {
            Joined::Connected if shown => Some(show(
                self,
                QuickPage::Wifi,
                vec![Call::Networks, Call::Known],
            )),
            Joined::Connected => Some(service(Some(Call::Networks))),
            Joined::Failed => Some(service(None)),
            Joined::AskPassword => Some(show(self, QuickPage::WifiJoin, Vec::new())),
            Joined::Unexpected => None,
        }
    }
}
