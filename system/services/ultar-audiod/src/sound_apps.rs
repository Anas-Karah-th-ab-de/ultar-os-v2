//! The parts of the sound server Settings › Sound asks for: the volume of each app that
//! plays (`audio.app_streams`, `audio.set_app_volume`) and the microphone's level while a
//! page watches it (`audio.watch_level`, a lease like `audio.capture`).

use super::{Cmd, Sound};
use std::time::{Duration, Instant};
use ultar_bus::messages::app_set::MAX_APP_ID;
use ultar_bus::messages::audio::{AppVolume, AudioOutcome, LEVEL_LEASE_SECS};

/// How long a watch of the level lasts without being renewed.
pub const LEVEL_LEASE: Duration = Duration::from_secs(LEVEL_LEASE_SECS as u64);

impl Sound {
    /// `audio.watch_level` of `caller`; `false` when there is no card to watch
    /// or the microphone is switched off.
    pub fn watch_level(&mut self, caller: &str, on: bool, now: Instant) -> bool {
        if on && !(self.card && self.mic_on) {
            return false;
        }
        if on {
            self.level.insert(caller.to_owned(), now + LEVEL_LEASE);
        } else {
            self.level.remove(caller);
        }
        self.send_level();
        true
    }

    fn send_level(&self) {
        let _ = self
            .tx
            .send(Cmd::Level(self.level.keys().cloned().collect()));
    }

    /// Ends the watches that were not renewed.
    pub(super) fn expire_level(&mut self, now: Instant) {
        let before = self.level.len();
        self.level.retain(|_, until| *until > now);
        if self.level.len() != before {
            self.send_level();
        }
    }

    /// The apps that play or record now, with their volume.
    pub fn app_streams(&self) -> Vec<AppVolume> {
        (self.streams.apps_now().into_iter())
            .map(|app| AppVolume {
                percent: self.streams.volume_of(&app),
                app,
            })
            .collect()
    }

    /// `audio.set_app_volume`: the volume of `app` (also of streams it opens later).
    pub fn set_app_volume(&mut self, app: &str, percent: u8) -> AudioOutcome {
        if percent > 100 || app.is_empty() || app.len() > MAX_APP_ID {
            return AudioOutcome::Invalid;
        }
        self.streams.set_volume(app, percent);
        let holders = self.streams.holders_of(app);
        let _ = self
            .tx
            .send(Cmd::AppVolume(holders, u16::from(percent) * 10));
        AudioOutcome::Done
    }

    /// Every app's volume to the engine again (the launcher told new user ids).
    pub(super) fn send_volumes(&self) {
        for (app, percent) in self.streams.volumes() {
            let holders = self.streams.holders_of(app);
            let _ = self
                .tx
                .send(Cmd::AppVolume(holders, u16::from(*percent) * 10));
        }
    }

    /// The streams that belong to `app`.
    pub fn holders_of(&self, app: &str) -> Vec<crate::engine::Holder> {
        self.streams.holders_of(app)
    }

    /// The outputs and the microphone beside the ones in use.
    pub fn set_routes(&self, routes: crate::engine::Routes) {
        let _ = self.tx.send(Cmd::Routes(routes));
    }

    /// The apps turned down (kept by the service across restarts).
    pub fn app_volumes(&self) -> Vec<(String, u8)> {
        self.streams.volumes().to_vec()
    }
}
