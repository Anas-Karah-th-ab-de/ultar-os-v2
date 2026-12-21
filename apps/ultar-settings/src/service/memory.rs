//! The notes and tasks the helper keeps, behind "What the helper knows" on Settings › Assistant
//! (OFFEN-PLAN 5.3a), as a port: over the bus ([`BusMemory`]) and for tests ([`FakeMemory`]).
//! Only Settings may ask (`agent.memory*` in the bus policy); the words are the person's own
//! data and are shown as text.

use super::bus::call;
use super::fake::Shared;
use super::{PortError, PortResult};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;
use ultar_bus::messages::agent_memory::{
    AskForget, Memory, MemoryEdit, MemoryEdited, MemoryForget, MemoryKind, MemoryList, MAX_ENTRY,
};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::{Client, Text};

const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// What the page asks of the helper.
pub trait MemoryPort {
    /// The notes and tasks (`Err`: no helper on this device).
    fn list(&mut self) -> PortResult<MemoryList>;
    /// Changes the words of one entry.
    fn edit(&mut self, kind: MemoryKind, id: u32, text: &str) -> PortResult<()>;
    /// Removes one entry (`Some(id)`) or every entry of the list; how many went.
    fn forget(&mut self, kind: MemoryKind, id: Option<u32>) -> PortResult<u32>;
    /// Asks the person in the system dialog whether to forget `entry` (its words; `None`: every
    /// note and task). The answer comes later ([`MemoryPort::forget_answer`]): the dialog waits
    /// for the person, the page does not.
    fn ask_forget(&mut self, entry: Option<String>) -> PortResult<()>;
    /// The person's answer once it is there (`Ok(true)`: forget).
    fn forget_answer(&mut self) -> Option<PortResult<bool>>;
}

/// The message for an edit the helper refused.
pub fn edited_key(edited: MemoryEdited) -> Option<&'static str> {
    match edited {
        MemoryEdited::Done => None,
        MemoryEdited::NoEntry => Some("app.settings.memory.error.gone"),
        MemoryEdited::BadText => Some("app.settings.memory.error.text"),
        MemoryEdited::Failed => Some("app.settings.error.failed"),
    }
}

fn edited(reply: PortResult<MemoryEdited>) -> PortResult<()> {
    match edited_key(reply?) {
        None => Ok(()),
        Some(key) => Err(PortError::Refused(Text::key(key))),
    }
}

/// `agent.memory*` over the bus.
pub struct BusMemory {
    client: Client,
    /// The question in the system dialog that waits for the person.
    asking: Option<Receiver<PortResult<bool>>>,
}

impl std::fmt::Debug for BusMemory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusMemory")
    }
}

impl BusMemory {
    /// Asks over `client`.
    pub fn new(client: &Client) -> BusMemory {
        BusMemory {
            client: client.clone(),
            asking: None,
        }
    }
}

impl MemoryPort for BusMemory {
    fn list(&mut self) -> PortResult<MemoryList> {
        call(&self.client, &Memory {}, CALL_TIMEOUT)
    }

    fn edit(&mut self, kind: MemoryKind, id: u32, text: &str) -> PortResult<()> {
        let text = text.to_owned();
        edited(call(
            &self.client,
            &MemoryEdit { kind, id, text },
            CALL_TIMEOUT,
        ))
    }

    fn forget(&mut self, kind: MemoryKind, id: Option<u32>) -> PortResult<u32> {
        call(&self.client, &MemoryForget { kind, id }, CALL_TIMEOUT).map(|r| r.removed)
    }

    fn ask_forget(&mut self, entry: Option<String>) -> PortResult<()> {
        if self.asking.is_some() {
            return Err(PortError::Refused(Text::key("app.settings.memory.asking")));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let client = self.client.clone();
        let wait = Duration::from_millis(CALL_TIMEOUT_MS);
        std::thread::Builder::new()
            .name("memory-forget".into())
            .spawn(move || {
                let answer = call(&client, &AskForget { entry }, wait).map(|r| r.forget);
                let _ = tx.send(answer);
            })
            .map_err(|_| PortError::Failed)?;
        self.asking = Some(rx);
        Ok(())
    }

    fn forget_answer(&mut self) -> Option<PortResult<bool>> {
        let answer = match self.asking.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(PortError::Failed),
        };
        self.asking = None;
        Some(answer)
    }
}

/// The helper of the test world (`World::system.helper.memory`).
#[derive(Debug, Clone)]
pub struct FakeMemory(pub Shared);

impl MemoryPort for FakeMemory {
    fn list(&mut self) -> PortResult<MemoryList> {
        let world = self.0.borrow();
        world
            .system
            .helper
            .memory
            .clone()
            .ok_or(PortError::Unavailable)
    }

    fn edit(&mut self, kind: MemoryKind, id: u32, text: &str) -> PortResult<()> {
        let mut world = self.0.borrow_mut();
        // the log names the entry, never its words
        world.log.push(format!("agent.memory_edit {kind:?} {id}"));
        let list = world
            .system
            .helper
            .memory
            .as_mut()
            .ok_or(PortError::Unavailable)?;
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() || text.len() > MAX_ENTRY {
            return edited(Ok(MemoryEdited::BadText));
        }
        let slot = match kind {
            MemoryKind::Note => list
                .notes
                .iter_mut()
                .find(|n| n.id == id)
                .map(|n| &mut n.text),
            MemoryKind::Task => list
                .tasks
                .iter_mut()
                .find(|t| t.id == id)
                .map(|t| &mut t.text),
        };
        match slot {
            Some(words) => {
                *words = text;
                Ok(())
            }
            None => edited(Ok(MemoryEdited::NoEntry)),
        }
    }

    fn forget(&mut self, kind: MemoryKind, id: Option<u32>) -> PortResult<u32> {
        let mut world = self.0.borrow_mut();
        world
            .log
            .push(format!("agent.memory_forget {kind:?} {id:?}"));
        let list = world
            .system
            .helper
            .memory
            .as_mut()
            .ok_or(PortError::Unavailable)?;
        let before = (list.notes.len(), list.tasks.len());
        match kind {
            MemoryKind::Note => list.notes.retain(|n| id.is_some_and(|id| n.id != id)),
            MemoryKind::Task => list.tasks.retain(|t| id.is_some_and(|id| t.id != id)),
        }
        let after = (list.notes.len(), list.tasks.len());
        let gone = (before.0 - after.0) + (before.1 - after.1);
        Ok(u32::try_from(gone).unwrap_or(u32::MAX))
    }

    /// The system dialog of the test world answers at once with `World::system.helper.forget`
    /// (`None`: no dialog service).
    fn ask_forget(&mut self, entry: Option<String>) -> PortResult<()> {
        let mut world = self.0.borrow_mut();
        let which = if entry.is_some() { "one" } else { "all" };
        world.log.push(format!("sysdialog.memory_forget {which}"));
        let answer = world.system.helper.forget.ok_or(PortError::Unavailable);
        world.system.helper.asked = Some(answer);
        Ok(())
    }

    fn forget_answer(&mut self) -> Option<PortResult<bool>> {
        self.0.borrow_mut().system.helper.asked.take()
    }
}
