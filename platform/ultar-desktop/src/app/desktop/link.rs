//! The desktop's bus connection: ports and the topics it follows (settings, notifications,
//! power, device capabilities). Without a bus every service part stays disabled.

use crate::model::Desktop;
use crate::ports::bus::{BusPorts, CALL_TIMEOUT};
use crate::ports::SettingsPort;
use std::path::Path;
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::devices::{Availability, Capabilities};
use ultar_bus::messages::notify::{List, Posted};
use ultar_bus::messages::power::{PowerProfile, PowerState};
use ultar_bus::messages::settings::{Changed, SettingValue};
use ultar_bus::messages::shell::{ShellPerson, ShellWindows};
use ultar_bus::{Client, ClientOptions, Kept, TypedSubscription};
use ultar_surface::proto::ShellWindow;

pub use super::settings::{
    apply_setting, brightness_key, BAR_POSITION, DOCK_SIZE, FOLLOWED, THEME_PACK,
};

/// The bar's place a pack's arrangement asks for (`None`: it leaves that to the setting).
pub fn pack_bar(layout: ultar_ui::pack::Layout) -> Option<crate::model::BarPlace> {
    use ultar_ui::pack::BarEdge;
    layout.desktop_bar.map(|edge| match edge {
        BarEdge::Bottom => crate::model::BarPlace::Bottom,
        BarEdge::Top => crate::model::BarPlace::Top,
    })
}

/// Ports and subscriptions.
pub struct Link {
    /// The ports.
    pub ports: BusPorts,
    changed: Option<TypedSubscription<Changed>>,
    posted: Option<TypedSubscription<Posted>>,
    power: Option<TypedSubscription<PowerState>>,
    caps: Option<TypedSubscription<Capabilities>>,
    services: super::topics::ServiceTopics,
    /// What was last told: the apps that show a window (light sleep), whose desktop this is.
    shown: Kept<ShellWindows>,
    /// `shell.places` and `shell.arrange`: the windows' places for the helper.
    pub(super) door: super::places::Door,
    pub(super) person: Kept<ShellPerson>,
    /// `account.removed`: whose things the shell deletes.
    pub(super) removed: Option<TypedSubscription<RemovedAccounts>>,
}

impl Link {
    /// Connects as `name` (the socket decides the identity).
    pub fn connect(path: &Path, name: &str) -> Option<Link> {
        let client = Client::connect(path, ClientOptions::named(name)).ok()?;
        Some(Link {
            changed: client.subscribe::<Changed>().ok(),
            posted: client.subscribe::<Posted>().ok(),
            power: client.subscribe::<PowerState>().ok(),
            caps: client.subscribe::<Capabilities>().ok(),
            services: super::topics::ServiceTopics::subscribe(&client),
            door: super::places::Door::open(&client),
            removed: client.subscribe().ok(),
            ports: BusPorts::new(client),
            shown: Kept::default(),
            person: Kept::default(),
        })
    }

    /// The compositor's window list changed: tells the launcher which apps show a window
    /// (`shell.windows`), only when that set changed – a focus or a title changes nothing.
    pub fn show(&mut self, windows: &[ShellWindow]) {
        self.shown
            .set(self.ports.client(), crate::ports::bus::shown_apps(windows));
    }

    /// Tells again what the broker does not have (it was restarted, there was no connection).
    pub fn keep_told(&mut self) {
        self.shown.flush(self.ports.client());
        self.person.flush(self.ports.client());
    }

    /// Reads the followed settings once (and learns whether the service answers).
    pub fn read_settings(&self, d: &mut Desktop) {
        d.presence.settings = false;
        for key in FOLLOWED {
            if let Ok(value) = self.ports.get(key) {
                d.presence.settings = true;
                apply_setting(d, key, &value);
            }
        }
    }

    /// Reads once what the system said before this shell was there ([`Notes::take_open`]).
    ///
    /// [`Notes::take_open`]: crate::model::notes::Notes::take_open
    pub fn read_notes(&self, d: &mut Desktop, now: u64) {
        if let Ok(open) = self.ports.client().call(&List {}, CALL_TIMEOUT) {
            d.notes.take_open(open.notes, now);
        }
    }

    /// Where the bar goes: a theme pack in use that names the place decides (its
    /// `[layout] desktop_bar`), else the setting (`None`: not set, or no answer).
    pub fn bar_place(&self) -> Option<crate::model::BarPlace> {
        if let Some(place) = pack_bar(ultar_ui::pack::layout()) {
            return Some(place);
        }
        match self.ports.get(BAR_POSITION) {
            Ok(SettingValue::Text(word)) => crate::model::BarPlace::from_setting(&word),
            _ => None,
        }
    }

    /// Takes what arrived; returns the changed setting keys, whether anything changed and
    /// whether the calendar's day must be asked for again. `now` is when the notifications
    /// arrive (their banners start then).
    pub fn poll(&self, d: &mut Desktop, now: u64) -> (Vec<String>, bool, bool) {
        let mut keys = Vec::new();
        let (mut any, calendar) = self.services.poll(d, now);
        while let Some(Ok(Some(c))) = self.changed.as_ref().map(|s| s.try_recv()) {
            d.presence.settings = true;
            apply_setting(d, &c.key, &c.value);
            keys.push(c.key);
            any = true;
        }
        while let Some(Ok(Some(p))) = self.posted.as_ref().map(|s| s.try_recv()) {
            let (id, banner) = (p.id, p.show.banner);
            d.notes.add(p);
            // A banner where the person's settings allow one (the notification service says
            // so: the app's switches, "do not disturb") and the list is not open anyway.
            if banner && d.open != crate::model::Open::Calendar {
                d.notes.show_banner(id, now);
            }
            any = true;
        }
        while let Some(Ok(Some(p))) = self.power.as_ref().map(|s| s.try_recv()) {
            d.values.battery = p.battery_percent.map(|b| (b.min(100), p.charging));
            d.values.saving = p.profile == PowerProfile::Saver;
            any = true;
        }
        while let Some(Ok(Some(c))) = self.caps.as_ref().map(|s| s.try_recv()) {
            let present = |id: &str| {
                c.get(id)
                    .map(|cap| cap.availability != Availability::Unavailable)
            };
            d.presence.wifi = present("wifi");
            d.presence.bluetooth = present("bluetooth");
            any = true;
        }
        (keys, any, calendar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_that_names_the_bar_place_decides_it() {
        use ultar_ui::pack::{BarEdge, Layout};
        let mut layout = Layout::default();
        assert_eq!(pack_bar(layout), None, "left to the setting");
        layout.desktop_bar = Some(BarEdge::Top);
        assert_eq!(pack_bar(layout), Some(crate::model::BarPlace::Top));
    }
}
