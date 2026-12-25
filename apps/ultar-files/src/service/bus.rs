//! The ports over `ultar-bus`.
//!
//! Uses the launcher's `launcher.start` (version 2) and the drive service's `volumes.*`
//! contracts of `ultar_bus::messages` (the mirrored copy of the files branch is gone).

use super::{
    Closed, Device, ForeignEvent, ForeignPort, LauncherPort, MeshPort, Mounted, PickPort,
    PortError, VolumesPort,
};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::{BusError, Client, ErrorCode, TypedSubscription};

/// Timeout of every call.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// Timeout of `foreign.inspect`: the service reads the file in a cell of its own.
pub const INSPECT_TIMEOUT: Duration = Duration::from_secs(60);
/// Store app (offers to install a missing app).
pub const STORE: &str = "org.ultar.store";
/// The bus identity of the service that sends files to the person's devices.
pub const MESH_IDENTITY: &str = "system.mesh";

/// The launcher's and the drive service's own contracts.
pub mod contract {
    pub use ultar_bus::messages::foreign::{Choices, Inspect, Install, InstallFrom, Progress};
    pub use ultar_bus::messages::launcher::{
        launcher_id, FileTicket, Resolve, ResolveReply, Role, Start, ERROR_UNKNOWN_APP,
    };
    pub use ultar_bus::messages::mesh::{Capability, MeshState, SendFile, SendOutcome};
    pub use ultar_bus::messages::volumes::{
        Eject, EjectOutcome, FileSystem, Format, FormatOutcome, VolumesState,
    };
    pub use ultar_bus::messages::volumes_crypt::{Encrypted, Unlock, UnlockOutcome};
}

/// Files' name of an app the launcher resolves as `id` (the inverse of [`contract::launcher_id`]).
fn shell_id(id: &str) -> String {
    if id.contains('.') {
        id.to_owned()
    } else {
        format!("org.ultar.{id}")
    }
}

fn port_error(e: &BusError) -> PortError {
    match e {
        BusError::Remote(ErrorCode::Service(contract::ERROR_UNKNOWN_APP)) => {
            PortError::NotInstalled
        }
        BusError::Remote(ErrorCode::Service(_)) => PortError::Refused,
        _ => PortError::Unavailable,
    }
}

/// The picker's answer over the bus (`files.picked`).
pub struct BusPick(pub Client);

impl PickPort for BusPick {
    fn picked(&mut self, answer: ultar_bus::messages::filepick::Picked) -> Result<(), PortError> {
        self.0.publish(&answer).map_err(|e| port_error(&e))
    }
}

/// The launcher over the bus.
pub struct BusLauncher(pub Client);

impl LauncherPort for BusLauncher {
    fn resolve(&mut self, uri: &str) -> Result<Option<String>, PortError> {
        let ask = contract::Resolve {
            uri: uri.to_owned(),
        };
        let reply = self.0.call(&ask, TIMEOUT).map_err(|e| port_error(&e))?;
        Ok(reply.app.map(|id| shell_id(&id)))
    }

    fn open(
        &mut self,
        app: &str,
        uri: &str,
        activation_token: Option<u64>,
    ) -> Result<(), PortError> {
        let start = contract::Start {
            // the launcher knows the system apps by their one-part id (`org.ultar.editor` → `editor`)
            app: contract::launcher_id(app).to_owned(),
            role: contract::Role::Ui,
            activation_token,
            uri: Some(uri.to_owned()),
            new_window: false,
        };
        self.0
            .call(&start, TIMEOUT)
            .map(|_| ())
            .map_err(|e| port_error(&e))
    }

    fn start(&mut self, app: &str, activation_token: Option<u64>) -> Result<(), PortError> {
        let start = contract::Start {
            app: contract::launcher_id(app).to_owned(),
            role: contract::Role::Ui,
            activation_token,
            uri: None,
            new_window: false,
        };
        self.0
            .call(&start, TIMEOUT)
            .map(|_| ())
            .map_err(|e| port_error(&e))
    }
}

/// The service for apps from other systems over the bus: every call runs on a thread of
/// its own (reading a file takes seconds), job steps come from `foreign.progress`.
pub struct BusForeign {
    bus: Client,
    tx: Sender<ForeignEvent>,
    rx: Receiver<ForeignEvent>,
    progress: Option<TypedSubscription<contract::Progress>>,
}

impl BusForeign {
    /// Follows `foreign.progress` (subscribed before the first install, so no step is missed).
    pub fn new(bus: Client) -> BusForeign {
        let progress = bus.subscribe().ok();
        let (tx, rx) = channel();
        BusForeign {
            bus,
            tx,
            rx,
            progress,
        }
    }
}

impl ForeignPort for BusForeign {
    fn inspect(&mut self, path: &str) {
        let (bus, tx) = (self.bus.clone(), self.tx.clone());
        let ask = contract::Inspect {
            path: path.to_owned(),
        };
        std::thread::spawn(move || {
            let answer = bus
                .call(&ask, INSPECT_TIMEOUT)
                .map(|r| r.outcome)
                .map_err(|e| port_error(&e));
            let _ = tx.send(ForeignEvent::Inspected(answer));
        });
    }

    fn install(&mut self, path: &str, choices: contract::Choices) {
        let (bus, tx) = (self.bus.clone(), self.tx.clone());
        let ask = contract::Install {
            from: contract::InstallFrom::File(path.to_owned()),
            choices,
        };
        std::thread::spawn(move || {
            let answer = bus
                .call(&ask, TIMEOUT)
                .map(|r| r.outcome)
                .map_err(|e| port_error(&e));
            let _ = tx.send(ForeignEvent::Started(answer));
        });
    }

    fn poll(&mut self) -> Vec<ForeignEvent> {
        let mut out: Vec<ForeignEvent> = self.rx.try_iter().collect();
        if let Some(sub) = &self.progress {
            while let Ok(Some(p)) = sub.try_recv() {
                out.push(ForeignEvent::Progress(p));
            }
        }
        out
    }
}

/// The device mesh over the bus, with the launcher's ticket for the file the person chose.
pub struct BusMesh {
    bus: Client,
    state: Option<TypedSubscription<contract::MeshState>>,
    devices: Vec<Device>,
}

impl BusMesh {
    /// Follows `mesh.state` (without it: no device is offered).
    pub fn new(bus: Client) -> BusMesh {
        let state = bus.subscribe().ok();
        BusMesh {
            bus,
            state,
            devices: Vec::new(),
        }
    }
}

/// The devices of `state` "Send to" names: paired, keeping files – connected or not (a
/// device that is not connected is shown greyed out).
fn takers(state: &contract::MeshState) -> Vec<Device> {
    let takes = |p: &&ultar_bus::messages::mesh::Peer| {
        p.paired && p.capabilities.contains(&contract::Capability::Files)
    };
    let device = |p: &ultar_bus::messages::mesh::Peer| Device {
        id: p.id.clone(),
        name: p.name.clone(),
        kind: p.kind,
        reachable: p.reachable,
    };
    let peers = state.peers.iter().filter(|_| state.enabled);
    peers.filter(takes).map(device).collect()
}

impl MeshPort for BusMesh {
    fn devices(&mut self) -> Vec<Device> {
        if let Some(sub) = &self.state {
            while let Ok(Some(state)) = sub.try_recv() {
                self.devices = takers(&state);
            }
        }
        self.devices.clone()
    }

    fn send(&mut self, place: &str, device: &str) -> Result<bool, PortError> {
        // the person chose this file here: the launcher opens it and makes the ticket
        // only the mesh can redeem, once
        let chosen = contract::FileTicket {
            place: place.to_owned(),
            service: MESH_IDENTITY.to_owned(),
        };
        let made = self.bus.call(&chosen, TIMEOUT);
        let ticket = made.map_err(|e| port_error(&e))?.ticket;
        let send = contract::SendFile {
            device: device.to_owned(),
            ticket,
        };
        match self.bus.call(&send, TIMEOUT).map_err(|e| port_error(&e))? {
            contract::SendOutcome::Offered { .. } => Ok(true),
            contract::SendOutcome::NoTarget => Ok(false),
            _ => Err(PortError::Refused),
        }
    }
}

/// The drive service over the bus.
pub struct BusVolumes {
    bus: Client,
    state: Option<TypedSubscription<contract::VolumesState>>,
    closed: Vec<Closed>,
}

/// The encrypted drives of `encrypted` that are closed.
fn closed(encrypted: Vec<contract::Encrypted>) -> Vec<Closed> {
    let closed = encrypted.into_iter().filter(|e| !e.open);
    let of = |e: contract::Encrypted| Closed {
        id: e.id,
        kind: e.kind,
        size_bytes: e.size_bytes,
        internal: e.internal,
    };
    closed.map(of).collect()
}

impl BusVolumes {
    /// Follows `volumes.state` (without it: no drives are shown).
    pub fn new(bus: Client) -> BusVolumes {
        let state = bus.subscribe().ok();
        BusVolumes {
            bus,
            state,
            closed: Vec::new(),
        }
    }
}

impl VolumesPort for BusVolumes {
    fn eject(&mut self, id: &str) -> Result<bool, PortError> {
        let reply = self
            .bus
            .call(&contract::Eject { id: id.to_owned() }, TIMEOUT)
            .map_err(|e| port_error(&e))?;
        match reply.outcome {
            contract::EjectOutcome::Done => Ok(true),
            contract::EjectOutcome::Busy => Ok(false),
            contract::EjectOutcome::Unknown | contract::EjectOutcome::Failed => {
                Err(PortError::Refused)
            }
        }
    }

    fn format(&mut self, id: &str, name: &str, wipe: bool) -> Result<bool, PortError> {
        let ask = contract::Format {
            id: id.to_owned(),
            label: name.to_owned(),
            wipe,
            // the quick question of Files keeps FAT32; the app "Drives" offers the choice
            fs: contract::FileSystem::Fat32,
            encrypt: false,
        };
        // unmounting can take a moment; the work itself runs after the answer
        let reply = self.bus.call(&ask, TIMEOUT).map_err(|e| port_error(&e))?;
        Ok(reply.outcome == contract::FormatOutcome::Started)
    }

    fn changed(&mut self) -> Option<Vec<Mounted>> {
        let sub = self.state.as_ref()?;
        let mut last = None;
        while let Ok(Some(state)) = sub.try_recv() {
            last = Some(state);
        }
        last.map(|s| {
            self.closed = closed(s.encrypted);
            s.mounted
                .into_iter()
                .map(|m| Mounted {
                    id: m.id,
                    label: m.label,
                    kind: m.kind,
                    size_bytes: m.size_bytes,
                    uri: m.uri,
                    internal: m.internal,
                    read_only: m.read_only,
                })
                .collect()
        })
    }

    fn closed(&mut self) -> Vec<Closed> {
        self.closed.clone()
    }

    fn unlock(&mut self, id: &str) -> Result<bool, PortError> {
        let ask = contract::Unlock { id: id.to_owned() };
        let reply = self.bus.call(&ask, TIMEOUT).map_err(|e| port_error(&e))?;
        match reply.outcome {
            contract::UnlockOutcome::Asked => Ok(true),
            contract::UnlockOutcome::Busy => Ok(false),
            contract::UnlockOutcome::Unknown => Err(PortError::Refused),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::contract::*;
    use ultar_bus::messages::launcher::{InstanceState, StartReply};
    use ultar_bus::messages::volumes::Mounted;
    use ultar_bus::{decode, encode, Call, Message};

    #[test]
    fn send_to_names_paired_devices_that_keep_files_and_says_which_are_connected() {
        use ultar_bus::messages::mesh::{DeviceKind, Peer};
        let peer = |id: &str, paired, reachable, capabilities: &[Capability]| Peer {
            id: id.into(),
            name: id.to_uppercase(),
            kind: DeviceKind::Desktop,
            capabilities: capabilities.to_vec(),
            paired,
            reachable,
            rights: Vec::new(),
        };
        let mut state = MeshState {
            enabled: true,
            id: "me".into(),
            name: "Me".into(),
            peers: vec![
                peer("pc", true, true, &[Capability::Files, Capability::Screen]),
                peer("seen", false, true, &[Capability::Files]),
                peer("away", true, false, &[Capability::Files]),
                peer("speaker", true, true, &[Capability::AudioOut]),
            ],
        };
        let ids =
            |s: &MeshState| -> Vec<String> { super::takers(s).into_iter().map(|d| d.id).collect() };
        // a device seen but not paired, or one that keeps no files, is not named; a paired
        // one that is away is named, greyed out (board ExplorerSendTo)
        assert_eq!(ids(&state), ["pc", "away"]);
        let takers = super::takers(&state);
        assert_eq!(takers[0].name, "PC");
        assert!(takers[0].reachable && !takers[1].reachable);
        state.enabled = false;
        assert!(ids(&state).is_empty());
        assert_eq!(
            (FileTicket::SERVICE, FileTicket::METHOD),
            ("launcher", "file_ticket")
        );
        assert_eq!((SendFile::SERVICE, SendFile::METHOD), ("mesh", "send_file"));
    }

    #[test]
    fn the_contracts_are_the_services_own() {
        let s = Start {
            app: "org.ultar.office".into(),
            role: Role::Ui,
            activation_token: Some(7),
            uri: Some("files://documents/a.docx".into()),
            new_window: false,
        };
        assert_eq!(<Start as Message>::VERSION, 2);
        assert_eq!((Start::SERVICE, Start::METHOD), ("launcher", "start"));
        assert_eq!(decode::<Start>(&encode(&s).unwrap()).unwrap(), s);
        let v = VolumesState {
            mounted: vec![Mounted {
                id: "sdb1".into(),
                name: "USB".into(),
                uri: "file:///m/USB".into(),
                internal: false,
                ..Mounted::default()
            }],
            ..VolumesState::default()
        };
        assert_eq!(decode::<VolumesState>(&encode(&v).unwrap()).unwrap(), v);
        let reply = decode::<StartReply>(&[1, 42, 0, 1]).unwrap();
        assert!(reply.opened && reply.state == InstanceState::Running && reply.pid == 42);
    }
}
