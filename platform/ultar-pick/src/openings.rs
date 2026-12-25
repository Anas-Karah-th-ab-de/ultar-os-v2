//! Addresses an app is asked to open while it runs (`launcher.opening`,
//! `launcher.take_opening`): the topic says that one waits, the call brings it.

use std::time::Duration;
use ultar_bus::messages::launcher::{OpeningWaits, TakeOpening, TakeOpeningReply};
use ultar_bus::{Client, TypedSubscription};

/// The launcher answers at once; the window never waits longer.
const TIME: Duration = Duration::from_millis(300);

/// What the launcher has for this app.
pub struct Openings {
    bus: Client,
    app: &'static str,
    waits: Option<TypedSubscription<OpeningWaits>>,
}

impl std::fmt::Debug for Openings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Openings").field("app", &self.app).finish()
    }
}

impl Openings {
    /// Follows the launcher for `app` (its id as the launcher knows it, or its full id).
    pub fn follow(bus: Client, app: &'static str) -> Openings {
        let waits = bus.subscribe::<OpeningWaits>().ok();
        let app = ultar_bus::messages::launcher::launcher_id(app);
        Openings { bus, app, waits }
    }

    /// The address that waits, if the launcher said so since the last look.
    pub fn take(&mut self) -> Option<TakeOpeningReply> {
        let waits = self.waits.as_ref()?;
        let mut mine = false;
        while let Ok(Some(said)) = waits.try_recv() {
            mine |= said.app == self.app;
        }
        let asked = mine.then(|| self.bus.call(&TakeOpening {}, TIME).ok())??;
        asked.uri.is_some().then_some(asked)
    }
}
