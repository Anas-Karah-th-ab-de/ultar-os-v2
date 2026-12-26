//! The helper's routines behind Settings › Assistant › Routines (board *HelperFlows*,
//! OFFEN-PLAN 5.10), as a port: over the bus ([`BusFlows`]: `agent.flows*` and the folder watch
//! `folders.*`) and for tests ([`FakeFlows`]). Settings never types a path: a folder comes from
//! the picker and goes to the folder watch, which answers an id; the helper only gets that id.

use super::bus::call;
use super::fake::Shared;
use super::{PortError, PortResult};
use std::time::Duration;
use ultar_bus::messages::agent_flows::{
    FlowDelete, FlowDone, FlowInfo, FlowList, FlowPut, FlowPutOutcome, FlowPutReply, FlowSwitch,
    Flows,
};
use ultar_bus::messages::folder_watch::{Unwatch, Watch, Watching};
use ultar_bus::messages::sysdialog::ActionSubject;
use ultar_bus::{Client, Text};

const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// Keeping a routine that starts by itself waits for the person in the system dialog.
const PUT_TIMEOUT: Duration = Duration::from_secs(130);

/// What the page asks of the helper and the folder watch.
pub trait FlowsPort {
    /// The routines.
    fn list(&mut self) -> PortResult<FlowList>;
    /// Keeps a routine (the helper asks the system dialog first when it starts by itself).
    fn put(&mut self, put: FlowPut) -> PortResult<FlowPutReply>;
    /// Switches a routine on or off.
    fn switch(&mut self, id: &str, on: bool) -> PortResult<()>;
    /// Deletes a routine.
    fn delete(&mut self, id: &str) -> PortResult<()>;
    /// Has the folder at `path` (the picker's answer) watched: its id.
    fn watch(&mut self, path: &str) -> PortResult<String>;
    /// Stops watching a folder.
    fn unwatch(&mut self, id: &str) -> PortResult<()>;
}

/// The folder watch did not take the folder: not one of the person's areas.
pub const FOLDER_REFUSED: &str = "app.settings.flows.folder.refused";

fn done(reply: PortResult<FlowDone>) -> PortResult<()> {
    match reply {
        Ok(FlowDone { ok: true }) => Ok(()),
        Ok(_) => Err(PortError::Refused(Text::key("app.settings.error.failed"))),
        Err(e) => Err(e),
    }
}

/// `agent` and `folders` over the bus.
pub struct BusFlows {
    client: Client,
}

impl std::fmt::Debug for BusFlows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusFlows")
    }
}

impl BusFlows {
    /// The port over `client`.
    pub fn new(client: &Client) -> BusFlows {
        BusFlows {
            client: client.clone(),
        }
    }
}

fn watched(reply: Watching) -> PortResult<String> {
    match reply {
        Watching::Id(id) => Ok(id),
        Watching::NotAllowed => Err(PortError::Refused(Text::key(FOLDER_REFUSED))),
        Watching::TooMany => Err(PortError::Refused(Text::key(
            "app.settings.flows.folder.too_many",
        ))),
    }
}

impl FlowsPort for BusFlows {
    fn list(&mut self) -> PortResult<FlowList> {
        call(&self.client, &Flows {}, CALL_TIMEOUT)
    }

    fn put(&mut self, put: FlowPut) -> PortResult<FlowPutReply> {
        call(&self.client, &put, PUT_TIMEOUT)
    }

    fn switch(&mut self, id: &str, on: bool) -> PortResult<()> {
        let id = id.to_owned();
        done(call(&self.client, &FlowSwitch { id, on }, CALL_TIMEOUT))
    }

    fn delete(&mut self, id: &str) -> PortResult<()> {
        let id = id.to_owned();
        done(call(&self.client, &FlowDelete { id }, CALL_TIMEOUT))
    }

    fn watch(&mut self, path: &str) -> PortResult<String> {
        let path = path.to_owned();
        watched(call(&self.client, &Watch { path }, CALL_TIMEOUT)?)
    }

    fn unwatch(&mut self, id: &str) -> PortResult<()> {
        let id = id.to_owned();
        call(&self.client, &Unwatch { id }, CALL_TIMEOUT).map(|_| ())
    }
}

/// The id the fake folder watch gives every folder it takes.
pub const FAKE_FOLDER_ID: &str = "0123456789abcdef";

/// What the test world's helper and folder watch hold (`World::system.helper.flows`).
#[derive(Debug, Clone, Default)]
pub struct FlowsWorld {
    /// The routines (`None`: no helper).
    pub flows: Option<Vec<FlowInfo>>,
    /// The person says yes in the system dialog.
    pub agree: bool,
    /// The folders watched: id, path.
    pub watched: Vec<(String, String)>,
}

/// `tool arg=value` as the helper tells a step.
pub fn step(words: &str) -> ActionSubject {
    let mut words = words.split(' ');
    let tool = words.next().unwrap_or_default();
    let args: Vec<(&str, &str)> = words.filter_map(|arg| arg.split_once('=')).collect();
    ActionSubject::new(tool, &args)
}

/// The helper and folder watch of the test world.
#[derive(Debug, Clone)]
pub struct FakeFlows(pub Shared);

impl FakeFlows {
    fn log(&self, line: String) {
        self.0.borrow_mut().log.push(line);
    }
}

impl FlowsPort for FakeFlows {
    fn list(&mut self) -> PortResult<FlowList> {
        let world = self.0.borrow();
        let flows = world.system.helper.flows.flows.clone();
        flows
            .map(|flows| FlowList {
                kept_nowhere: false,
                flows,
            })
            .ok_or(PortError::Unavailable)
    }

    fn put(&mut self, put: FlowPut) -> PortResult<FlowPutReply> {
        self.log(format!(
            "agent.flow_put {} {:?} {}",
            put.name, put.trigger, put.words
        ));
        let mut world = self.0.borrow_mut();
        let agree = world.system.helper.flows.agree;
        let Some(flows) = world.system.helper.flows.flows.as_mut() else {
            return Err(PortError::Unavailable);
        };
        if put.words.contains("moon") {
            return Ok(FlowPutReply {
                outcome: FlowPutOutcome::Refused("not understood".into()),
                not_understood: Some(put.words),
            });
        }
        let manual = put.trigger == ultar_bus::messages::agent_flows::FlowTrigger::Manual;
        if !manual && !agree {
            return Ok(FlowPutReply {
                outcome: FlowPutOutcome::NotConfirmed,
                not_understood: None,
            });
        }
        let id = put.name.to_lowercase().replace(' ', "-");
        flows.retain(|f| f.id != id);
        flows.push(FlowInfo {
            id,
            name: put.name,
            trigger: put.trigger,
            on: true,
            agreed: true,
            steps: put.words.lines().map(step).collect(),
            last: 0,
            stuck: None,
        });
        Ok(FlowPutReply {
            outcome: FlowPutOutcome::Kept,
            not_understood: None,
        })
    }

    fn switch(&mut self, id: &str, on: bool) -> PortResult<()> {
        self.log(format!("agent.flow_switch {id} {on}"));
        let mut world = self.0.borrow_mut();
        let flows = world.system.helper.flows.flows.as_mut();
        let flow = flows.and_then(|f| f.iter_mut().find(|f| f.id == id));
        flow.map(|f| f.on = on).ok_or(PortError::Unavailable)
    }

    fn delete(&mut self, id: &str) -> PortResult<()> {
        self.log(format!("agent.flow_delete {id}"));
        let mut world = self.0.borrow_mut();
        let flows = world.system.helper.flows.flows.as_mut();
        let removed = flows.is_some_and(|f| {
            let before = f.len();
            f.retain(|f| f.id != id);
            f.len() < before
        });
        if removed {
            Ok(())
        } else {
            Err(PortError::Unavailable)
        }
    }

    fn watch(&mut self, path: &str) -> PortResult<String> {
        self.log(format!("folders.watch {path}"));
        // as the service: only a folder of the person's areas
        if !path.starts_with("/data/ultar/areas/") {
            return Err(PortError::Refused(Text::key(FOLDER_REFUSED)));
        }
        let mut world = self.0.borrow_mut();
        let watched = &mut world.system.helper.flows.watched;
        if !watched.iter().any(|(_, p)| p == path) {
            watched.push((FAKE_FOLDER_ID.to_owned(), path.to_owned()));
        }
        Ok(FAKE_FOLDER_ID.to_owned())
    }

    fn unwatch(&mut self, id: &str) -> PortResult<()> {
        self.log(format!("folders.unwatch {id}"));
        self.0
            .borrow_mut()
            .system
            .helper
            .flows
            .watched
            .retain(|(i, _)| i != id);
        Ok(())
    }
}
