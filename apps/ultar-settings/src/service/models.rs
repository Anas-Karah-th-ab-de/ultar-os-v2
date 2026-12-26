//! The model packs behind the section "Set up the helper" on Settings › Assistant, as a port:
//! over the bus ([`BusModels`]) and for tests ([`FakeModels`]). The page only asks: the
//! model-pack service asks an administrator itself and checks every part.

use super::bus::{call, Retained};
use super::fake::Shared;
use super::{PortError, PortResult};
use std::time::Duration;
use ultar_bus::messages::model::{Install, ModelState, Phase, Refusal, Remove, Scan, Started};
use ultar_bus::{Client, Text};
use ultar_i18n::Lang;

const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// What the section asks of the model-pack service.
pub trait ModelsPort {
    /// The packs and the job (`Err`: no model-pack service on this device).
    fn state(&mut self) -> PortResult<ModelState>;
    /// Installs a pack (the service asks an administrator first, and names it in `lang`).
    fn install(&mut self, id: &str, lang: Lang) -> PortResult<()>;
    /// Looks at the drives again.
    fn scan(&mut self) -> PortResult<()>;
    /// Removes an installed pack (the service asks as for an installation).
    fn remove(&mut self, id: &str, lang: Lang) -> PortResult<()>;
}

/// The message for a refused call.
pub fn refusal_key(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Busy => "app.settings.models.error.busy",
        Refusal::DoesNotFit => "app.settings.models.error.fit",
        Refusal::Unknown | Refusal::None => "app.settings.models.error.gone",
    }
}

fn started(reply: PortResult<Started>) -> PortResult<()> {
    match reply? {
        Started { ok: true, .. } => Ok(()),
        not => Err(PortError::Refused(Text::key(refusal_key(not.refusal)))),
    }
}

/// `model` over the bus.
pub struct BusModels {
    client: Client,
    state: Retained<ModelState>,
}

impl std::fmt::Debug for BusModels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusModels")
    }
}

impl BusModels {
    /// Subscribes to `model.state`.
    pub fn new(client: &Client) -> BusModels {
        BusModels {
            client: client.clone(),
            state: Retained::new(client),
        }
    }
}

impl ModelsPort for BusModels {
    fn state(&mut self) -> PortResult<ModelState> {
        self.state.get()
    }

    fn install(&mut self, id: &str, lang: Lang) -> PortResult<()> {
        let (id, lang) = (id.to_owned(), lang.code().to_owned());
        started(call(&self.client, &Install { id, lang }, CALL_TIMEOUT))
    }

    fn scan(&mut self) -> PortResult<()> {
        started(call(&self.client, &Scan {}, CALL_TIMEOUT))
    }

    fn remove(&mut self, id: &str, lang: Lang) -> PortResult<()> {
        let (id, lang) = (id.to_owned(), lang.code().to_owned());
        started(call(&self.client, &Remove { id, lang }, CALL_TIMEOUT))
    }
}

/// The model-pack service of the test world (`World::system.helper.models`): an installation is
/// confirmed and done at once.
#[derive(Debug, Clone)]
pub struct FakeModels(pub Shared);

impl ModelsPort for FakeModels {
    fn state(&mut self) -> PortResult<ModelState> {
        let world = self.0.borrow();
        world
            .system
            .helper
            .models
            .clone()
            .ok_or(PortError::Unavailable)
    }

    fn install(&mut self, id: &str, lang: Lang) -> PortResult<()> {
        let mut world = self.0.borrow_mut();
        world
            .log
            .push(format!("model.install {id} {}", lang.code()));
        let state = world
            .system
            .helper
            .models
            .as_mut()
            .ok_or(PortError::Unavailable)?;
        let Some(pack) = state.packs.iter_mut().find(|p| p.id == id) else {
            return started(Ok(Started {
                ok: false,
                refusal: Refusal::Unknown,
            }));
        };
        pack.installed = true;
        state.phase = Phase::Done;
        state.job = id.to_owned();
        Ok(())
    }

    fn scan(&mut self) -> PortResult<()> {
        self.0.borrow_mut().log.push("model.scan".into());
        Ok(())
    }

    fn remove(&mut self, id: &str, lang: Lang) -> PortResult<()> {
        let mut world = self.0.borrow_mut();
        world.log.push(format!("model.remove {id} {}", lang.code()));
        let state = world
            .system
            .helper
            .models
            .as_mut()
            .ok_or(PortError::Unavailable)?;
        match state.packs.iter_mut().find(|p| p.id == id && p.installed) {
            Some(pack) => {
                pack.installed = false;
                state.phase = Phase::Done;
                state.job = id.to_owned();
                Ok(())
            }
            None => started(Ok(Started {
                ok: false,
                refusal: Refusal::Unknown,
            })),
        }
    }
}
