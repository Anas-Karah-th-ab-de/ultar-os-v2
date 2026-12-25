//! The device mesh behind the page Settings › Mesh, as a port: over the bus ([`BusMesh`])
//! and for tests ([`FakeMesh`]).

use super::bus::{call, Retained};
use super::fake::Shared;
use super::{PortError, PortResult};
use std::time::Duration;
use ultar_bus::messages::mesh::{
    Done, Grant, MeshState, PairBegin, PairCode, PairJoin, RelayStatus, SetEnabled, Unpair,
};
use ultar_bus::messages::mesh_received::{inbox_ok, Inbox, SetInbox};
use ultar_bus::{Client, Text};

const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// What the page asks of the mesh.
pub trait MeshPort {
    /// The mesh as it is now.
    fn state(&mut self) -> PortResult<MeshState>;
    /// Mesh on or off.
    fn set_enabled(&mut self, on: bool) -> PortResult<()>;
    /// This device shows a code.
    fn pair_begin(&mut self) -> PortResult<PairCode>;
    /// The code another device shows was typed here.
    fn pair_join(&mut self, device: &str, code: &str) -> PortResult<()>;
    /// Forgets a device.
    fn unpair(&mut self, device: &str) -> PortResult<()>;
    /// What a paired device may do.
    fn set_grants(&mut self, device: &str, grants: Vec<Grant>) -> PortResult<()>;
    /// The folder for received files as a `files://` place (empty: the downloads); an error
    /// when this device's mesh offers no choice (it keeps them in a folder of its own).
    fn inbox(&mut self) -> PortResult<String>;
    /// Received files go to `place` (a folder of the person's areas) from now on.
    fn set_inbox(&mut self, place: &str) -> PortResult<()>;
    /// The relay and the paired devices in reach that were refused (`mesh.relay`,
    /// OFFEN-PLAN 6.3c); an error when the mesh says nothing about them.
    fn relay(&mut self) -> PortResult<RelayStatus>;
    /// Opens the camera, which reads the QR code of another device and hands its pairing
    /// link back to Settings (`settings://mesh/pair?…`).
    fn scan(&mut self) -> PortResult<()>;
}

/// The camera as the launcher knows it (`apps/ultar-camera/ultar-app.toml`).
pub const CAMERA: &str = "camera";

/// `mesh` over the bus.
pub struct BusMesh {
    client: Client,
    state: Retained<MeshState>,
    relay: Retained<RelayStatus>,
    /// Buys the right to bring up another window from the one the person just pressed in.
    token: Option<Box<dyn Fn() -> Option<u64>>>,
}

impl std::fmt::Debug for BusMesh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusMesh")
    }
}

impl BusMesh {
    /// Subscribes to `mesh.state`.
    pub fn new(client: &Client) -> BusMesh {
        BusMesh {
            client: client.clone(),
            state: Retained::new(client),
            relay: Retained::new(client),
            token: None,
        }
    }

    /// What it opens comes to the front and takes the keyboard, with the token `buy` gives.
    #[must_use]
    pub fn brings_up(mut self, buy: impl Fn() -> Option<u64> + 'static) -> BusMesh {
        self.token = Some(Box::new(buy));
        self
    }
}

fn done(reply: PortResult<Done>, refused: &str) -> PortResult<()> {
    match reply {
        Ok(Done { ok: true }) => Ok(()),
        Ok(_) => Err(PortError::Refused(Text::key(refused))),
        Err(e) => Err(e),
    }
}

impl MeshPort for BusMesh {
    fn state(&mut self) -> PortResult<MeshState> {
        self.state.get()
    }

    fn set_enabled(&mut self, enabled: bool) -> PortResult<()> {
        let reply = call(&self.client, &SetEnabled { enabled }, CALL_TIMEOUT);
        done(reply, "app.settings.mesh.error.port")
    }

    fn pair_begin(&mut self) -> PortResult<PairCode> {
        call(&self.client, &PairBegin, CALL_TIMEOUT)
    }

    fn pair_join(&mut self, device: &str, code: &str) -> PortResult<()> {
        let join = PairJoin {
            device: device.to_owned(),
            code: code.to_owned(),
        };
        // the other device checks the code: longer than a local call
        let reply = call(&self.client, &join, 4 * CALL_TIMEOUT);
        done(reply, "app.settings.mesh.error.code")
    }

    fn unpair(&mut self, device: &str) -> PortResult<()> {
        let device = device.to_owned();
        let reply = call(&self.client, &Unpair { device }, CALL_TIMEOUT);
        done(reply, "app.settings.error.failed")
    }

    fn set_grants(&mut self, device: &str, grants: Vec<Grant>) -> PortResult<()> {
        let set = ultar_bus::messages::mesh::SetRights::of(device, grants); // physical
        let reply = call(&self.client, &set, CALL_TIMEOUT);
        done(reply, "app.settings.error.failed")
    }

    fn inbox(&mut self) -> PortResult<String> {
        call(&self.client, &Inbox, CALL_TIMEOUT).map(|r| r.place)
    }

    fn set_inbox(&mut self, place: &str) -> PortResult<()> {
        let place = place.to_owned();
        let reply = call(&self.client, &SetInbox { place }, CALL_TIMEOUT);
        done(reply, INBOX_REFUSED)
    }

    fn relay(&mut self) -> PortResult<RelayStatus> {
        self.relay.get()
    }

    fn scan(&mut self) -> PortResult<()> {
        let start = ultar_bus::messages::launcher::Start {
            app: CAMERA.to_owned(),
            role: ultar_bus::messages::launcher::Role::Ui,
            activation_token: self.token.as_ref().and_then(|buy| buy()),
            uri: None,
            new_window: false,
        };
        call(&self.client, &start, CALL_TIMEOUT).map(|_| ())
    }
}

/// The mesh did not take the folder: not one of the person's own.
pub const INBOX_REFUSED: &str = "app.settings.mesh.inbox.refused";

/// The code the fake mesh shows and accepts.
pub const FAKE_CODE: &str = "482913";

/// What the test world's mesh holds (`World::system.mesh`).
#[derive(Debug, Clone, Default)]
pub struct MeshWorld {
    /// The mesh (`None`: service down).
    pub state: Option<MeshState>,
    /// Its folder for received files (`None`: it offers no choice).
    pub inbox: Option<String>,
    /// What `mesh.relay` says (`None`: nothing published).
    pub relay: Option<RelayStatus>,
}

/// The mesh of the test world (`World::system.mesh`).
#[derive(Debug, Clone)]
pub struct FakeMesh(pub Shared);

impl FakeMesh {
    fn change(&mut self, log: String, f: impl FnOnce(&mut MeshState)) -> PortResult<()> {
        let mut world = self.0.borrow_mut();
        world.log.push(log);
        if let Some(reason) = world.refuse.take() {
            return Err(PortError::Refused(reason));
        }
        world
            .system
            .mesh
            .state
            .as_mut()
            .map(f)
            .ok_or(PortError::Unavailable)
    }
}

impl MeshPort for FakeMesh {
    fn state(&mut self) -> PortResult<MeshState> {
        self.0
            .borrow()
            .system
            .mesh
            .state
            .clone()
            .ok_or(PortError::Unavailable)
    }

    fn set_enabled(&mut self, on: bool) -> PortResult<()> {
        self.change(format!("mesh.set_enabled {on}"), |m| m.enabled = on)
    }

    fn pair_begin(&mut self) -> PortResult<PairCode> {
        self.change("mesh.pair_begin".into(), |_| {})?;
        Ok(PairCode {
            code: FAKE_CODE.into(),
            seconds: 300,
        })
    }

    fn pair_join(&mut self, device: &str, code: &str) -> PortResult<()> {
        if code != FAKE_CODE {
            self.0
                .borrow_mut()
                .log
                .push(format!("mesh.pair_join {device} wrong"));
            return Err(PortError::Refused(Text::key(
                "app.settings.mesh.error.code",
            )));
        }
        self.change(format!("mesh.pair_join {device}"), |m| {
            if let Some(p) = m.peers.iter_mut().find(|p| p.id == device) {
                p.paired = true;
            }
        })
    }

    fn unpair(&mut self, device: &str) -> PortResult<()> {
        self.change(format!("mesh.unpair {device}"), |m| {
            m.peers.retain(|p| p.id != device);
        })
    }

    fn set_grants(&mut self, device: &str, grants: Vec<Grant>) -> PortResult<()> {
        self.change(format!("mesh.set_grants {device} {grants:?}"), |m| {
            if let Some(p) = m.peers.iter_mut().find(|p| p.id == device) {
                p.set_grants(grants);
            }
        })
    }

    fn inbox(&mut self) -> PortResult<String> {
        let world = self.0.borrow();
        let mesh = &world.system.mesh;
        let inbox = mesh.state.as_ref().and(mesh.inbox.clone());
        inbox.ok_or(PortError::Unavailable)
    }

    fn set_inbox(&mut self, place: &str) -> PortResult<()> {
        self.change(format!("mesh.set_inbox {place}"), |_| {})?;
        let mut world = self.0.borrow_mut();
        // as the service: only a folder of the person's areas, and only where it offers one
        match world.system.mesh.inbox.as_mut() {
            Some(inbox) if inbox_ok(place) => {
                place.clone_into(inbox);
                Ok(())
            }
            Some(_) => Err(PortError::Refused(Text::key(INBOX_REFUSED))),
            None => Err(PortError::Unavailable),
        }
    }

    fn relay(&mut self) -> PortResult<RelayStatus> {
        let world = self.0.borrow();
        let mesh = &world.system.mesh;
        mesh.state
            .as_ref()
            .and(mesh.relay.clone())
            .ok_or(PortError::Unavailable)
    }

    fn scan(&mut self) -> PortResult<()> {
        self.change(format!("launcher.start {CAMERA}"), |_| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;
    use ultar_bus::messages::launcher::{InstanceState, Start, StartReply};
    use ultar_bus::{Broker, ClientOptions, FixedIdentity, Identity, Policy};

    /// The camera comes up with the keyboard: the launcher gets the token the window bought for
    /// the press (without one it opened behind Settings).
    #[test]
    fn the_camera_is_opened_with_the_token_of_the_press() {
        let dir = std::env::temp_dir().join(format!("ultar-settings-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("bus.sock");
        let who = Arc::new(FixedIdentity::new(Identity::new("app.settings").unwrap()));
        let _broker = Broker::builder(Policy::allow_all())
            .listen(&socket, who)
            .start()
            .unwrap();
        let client = || Client::connect(&socket, ClientOptions::named("scan")).unwrap();
        let launcher = client();
        let starts = launcher.register("launcher").unwrap();
        let page = client();
        let pressed = std::thread::spawn(move || {
            let mut mesh = BusMesh::new(&page).brings_up(|| Some(77));
            mesh.scan().is_ok()
        });
        let request = starts.recv_timeout(Duration::from_secs(10)).unwrap();
        let start = request.decode::<Start>().unwrap();
        let reply = StartReply {
            state: InstanceState::Running,
            pid: 1,
            already: false,
            opened: true,
        };
        request.reply(&reply).unwrap();
        assert_eq!(start.app, CAMERA);
        assert_eq!(start.activation_token, Some(77));
        assert!(pressed.join().unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
