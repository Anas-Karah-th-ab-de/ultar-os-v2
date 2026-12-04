//! `audio.streams`: the apps with an open stream, by their launcher ids. The engine names
//! the holders ([`Holder`]); an app on a profile's socket is known there by its user id
//! only, and the launcher's list (asked for anyway, to let those apps in) gives the name.

use crate::engine::Holder;
use crate::service::AudioService;
use ultar_bus::messages::audio::AudioStreams;
use ultar_bus::messages::launcher::AppStatus;
use ultar_svckit::Bus;

/// What was told last and what it is made from.
#[derive(Default)]
pub struct Told {
    /// The launcher's apps: user id and id.
    names: Vec<(u32, String)>,
    holders: Vec<Holder>,
    told: Option<AudioStreams>,
    /// The volume of each app the person turned down (Settings › Sound), 0–99.
    volumes: Vec<(String, u8)>,
}

impl Told {
    /// The launcher listed the apps.
    pub fn listed(&mut self, apps: &[AppStatus]) {
        self.names = apps.iter().map(|a| (a.uid, a.app.clone())).collect();
    }

    /// The engine named the holders of now.
    pub fn held(&mut self, holders: Vec<Holder>) {
        self.holders = holders;
    }

    fn name<'a>(&'a self, holder: &'a Holder) -> Option<&'a str> {
        match holder {
            Holder::App(id) => Some(id.as_str()),
            // an app the launcher lists no more is removed: there is nobody to keep awake
            Holder::Uid(uid) => (self.names.iter())
                .find(|(of, _)| of == uid)
                .map(|(_, id)| id.as_str()),
        }
    }

    /// The apps with an open stream now (launcher ids, sorted, each once).
    pub fn apps_now(&self) -> Vec<String> {
        AudioStreams::of(self.holders.iter().filter_map(|h| self.name(h))).apps
    }

    /// Everything that is the app `app` at the sound server: its own socket and its user id.
    pub fn holders_of(&self, app: &str) -> Vec<Holder> {
        let uids = (self.names.iter()).filter(|(_, id)| id == app);
        std::iter::once(Holder::App(app.to_owned()))
            .chain(uids.map(|(uid, _)| Holder::Uid(*uid)))
            .collect()
    }

    /// The volume of `app` in percent (100: as it plays).
    pub fn volume_of(&self, app: &str) -> u8 {
        (self.volumes.iter())
            .find(|(a, _)| a == app)
            .map_or(100, |(_, v)| *v)
    }

    /// Notes the volume of `app` (100 drops the entry).
    pub fn set_volume(&mut self, app: &str, percent: u8) {
        self.volumes.retain(|(a, _)| a != app);
        if percent < 100 {
            self.volumes.push((app.to_owned(), percent));
        }
    }

    /// The apps turned down, and how far.
    pub fn volumes(&self) -> &[(String, u8)] {
        &self.volumes
    }

    /// The report to publish now: the first one, and then every one that differs from the
    /// last. `None`: nothing changed.
    pub fn due(&mut self) -> Option<&AudioStreams> {
        let now = AudioStreams::of(self.holders.iter().filter_map(|h| self.name(h)));
        if self.told.as_ref() == Some(&now) {
            return None;
        }
        self.told = Some(now);
        self.told.as_ref()
    }

    /// Publishes `audio.streams` if the set changed or was never told (retained, and
    /// published again by the service's session after a broker restart).
    pub fn tell(&mut self, bus: &Bus<'_, AudioService>) {
        if let Some(streams) = self.due() {
            bus.retain(streams);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, uid: u32) -> AppStatus {
        AppStatus {
            app: id.into(),
            uid,
            profile: "app.foreign".into(),
            version: "1".into(),
            instances: Vec::new(),
            size_bytes: None,
        }
    }

    #[test]
    fn the_report_names_apps_by_their_launcher_ids_and_only_when_it_changes() {
        let mut told = Told::default();
        // the first report says "nobody": the launcher has to hear it once
        assert!(told.due().is_some_and(|s| s.apps.is_empty()));
        assert!(told.due().is_none());
        told.listed(&[app("foreign.apk-chat", 20_007), app("browser", 20_001)]);
        assert!(told.due().is_none(), "a list alone changes nothing");
        // a stream opens on the profile's socket: the real app, not `app.foreign`
        told.held(vec![Holder::Uid(20_007)]);
        assert_eq!(told.due().unwrap().apps, ["foreign.apk-chat"]);
        // a second stream of the same app, and the same set again: nothing is sent
        told.held(vec![Holder::Uid(20_007)]);
        assert!(told.due().is_none());
        told.held(vec![Holder::App("browser".into()), Holder::Uid(20_007)]);
        assert_eq!(told.due().unwrap().apps, ["browser", "foreign.apk-chat"]);
        // a user the launcher does not list is no app: never a wrong name
        told.held(vec![Holder::Uid(20_099)]);
        assert!(told.due().is_some_and(|s| s.apps.is_empty()));
        // closed
        told.held(Vec::new());
        assert!(told.due().is_none());
    }

    #[test]
    fn an_app_is_its_socket_and_its_user_id_and_keeps_its_volume() {
        let mut told = Told::default();
        told.listed(&[app("foreign.apk-chat", 20_007), app("browser", 20_001)]);
        told.held(vec![Holder::Uid(20_007), Holder::App("browser".into())]);
        assert_eq!(told.apps_now(), ["browser", "foreign.apk-chat"]);
        let chat = told.holders_of("foreign.apk-chat");
        assert_eq!(
            chat,
            [Holder::App("foreign.apk-chat".into()), Holder::Uid(20_007)]
        );
        assert_eq!(told.volume_of("browser"), 100);
        told.set_volume("browser", 30);
        assert_eq!(told.volume_of("browser"), 30);
        told.set_volume("browser", 100);
        assert!(told.volumes().is_empty());
    }
}
