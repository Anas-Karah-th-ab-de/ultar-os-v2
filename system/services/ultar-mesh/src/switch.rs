//! The switch of the mesh (`mesh.set_enabled`): off until the person switches it on, and kept in the
//! service's state (`switch`). After a restart of the device, or of this service when it was ended by
//! a fault, the mesh is as the person left it. Until 2026-12-24 nobody kept it: the mesh was off after
//! every start, and paired devices never saw each other again until somebody thought of the switch.

use crate::net::Net;
use crate::secure::Keys;
use crate::service::MeshService;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_service::log::{Level, Record};
use ultar_svckit::{store, Bus};

/// The name of the state file: there while the mesh is on.
const FILE: &str = "switch";
/// The port was taken: how soon listening is tried again.
const AGAIN: Duration = Duration::from_secs(10);

/// What is this device's own: its key pair, and whether its person switched the mesh on.
pub(crate) struct Own {
    pub(crate) keys: Keys,
    file: PathBuf,
    /// The mesh is on and does not listen: tried again then.
    again: Option<Instant>,
}

impl Own {
    /// `keys` with the switch kept below `state`.
    pub(crate) fn new(keys: Keys, state: &Path) -> Self {
        Self {
            keys,
            file: state.join(FILE),
            again: None,
        }
    }

    fn on(&self) -> bool {
        store::load(&self.file).unwrap_or(false)
    }

    /// Keeps the switch; `false`: it will not stand like this after a restart. Switching off takes
    /// the file away, which needs no room on the disk.
    fn keep(&self, on: bool) -> bool {
        if on {
            return self.on() || store::save(&self.file, &true).is_ok();
        }
        let _ = std::fs::remove_file(&self.file);
        !self.on()
    }
}

impl MeshService {
    fn open_net(&mut self, bus: &Bus<'_, Self>) {
        self.own.again = None;
        if self.net.is_some() {
            return;
        }
        let (keys, events, listen) = (&self.own.keys, &self.events, &self.listen);
        let started = Net::start(keys.clone(), listen.bind, listen.announce, events.clone());
        let Ok(mut net) = started else {
            self.own.again = Some(Instant::now() + AGAIN);
            bus.log(Record::new(Level::Warn, "mesh.listen_failed"));
            return;
        };
        if let Some(login) = listen.relay.clone() {
            net.use_relay(login);
        }
        for peer in &listen.peers {
            net.connect(*peer);
        }
        self.net = Some(net);
    }

    fn set_enabled(&mut self, on: bool, bus: &Bus<'_, Self>) -> bool {
        if on {
            let effects = self.runtime.set_enabled(true);
            self.host(effects, bus);
            self.launcher.apps_soon();
            self.look_for_apps(Instant::now(), bus);
            self.open_net(bus);
            self.start_clip(bus);
            return self.net.is_some();
        }
        self.own.again = None;
        self.clip.bridge = None;
        if let Some(net) = self.net.take() {
            net.stop();
        }
        let effects = self.runtime.set_enabled(false);
        self.host(effects, bus);
        true
    }

    /// `mesh.set_enabled`: as the person says, now and after the next start.
    pub(crate) fn switch(&mut self, on: bool, bus: &Bus<'_, Self>) -> bool {
        if !self.own.keep(on) {
            bus.log(Record::new(Level::Warn, "mesh.switch_not_kept"));
        }
        self.set_enabled(on, bus)
    }

    /// The service starts: the mesh is as the person left it (off on a new device).
    pub(crate) fn switch_as_left(&mut self, bus: &Bus<'_, Self>) {
        let on = self.own.on();
        let _ = self.set_enabled(on, bus);
    }

    /// Listens as soon as the port is free, when it was taken.
    pub(crate) fn listen_again(&mut self, now: Instant, bus: &Bus<'_, Self>) {
        if self.own.again.is_some_and(|at| now >= at) {
            self.open_net(bus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_kept_and_a_new_device_is_off() {
        let dir = std::env::temp_dir().join(format!("mesh-switch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let own = || Own::new(Keys::generate().unwrap(), &dir);
        assert!(!own().on(), "off until the person switches it on");
        assert!(own().keep(true) && own().on());
        assert!(own().keep(true), "twice is no fault");
        assert!(own().keep(false) && !own().on());
        assert!(own().keep(false));
        // a damaged file is no yes
        std::fs::write(dir.join(FILE), b"\xff\xff").unwrap();
        assert!(!own().on());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
