//! One person at a time (`docs/archiv/architecture/adr-personen.md`, OFFEN-PLAN 1.6): for each person
//! who comes in front the shell starts anew, with its connections to the compositor and the bus.
//! So nothing one person left in it – notices, recent apps, searches, the names of their files,
//! the helper's sheet, a text copied from it – is there for the next: it went with the old one.
//! While nobody is in front it is nobody's shell and looks at no file.

use super::link::Link;
use super::{DesktopApp, BUS_POLL};
use crate::app::{AppError, Options};
use crate::model::time::SystemClock;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::shell::ShellPerson;
use ultar_surface::proto::SurfaceId;

/// How often nobody's shell looks at the bus: whoever signs in waits for their desktop.
const NOBODY_POLL: Duration = Duration::from_millis(150);

impl Link {
    /// The first picture for `user` (empty: nobody) is drawn: the lock may lift for them.
    fn drawn_for(&mut self, user: &str) {
        let user = (!user.is_empty()).then(|| user.to_owned());
        self.person.set(self.ports.client(), ShellPerson { user });
    }
}

impl DesktopApp {
    /// How often the loop looks at the bus when nothing else happens.
    pub(super) fn bus_poll(&self) -> Duration {
        let wait = match self.shell.d.svc.power.front() {
            Some(None) if self.shell.user.is_empty() => NOBODY_POLL,
            _ => BUS_POLL,
        };
        self.link.as_ref().map_or(wait, |link| link.door.rest(wait))
    }

    /// Who is in front, when this is not their shell (empty: nobody).
    fn somebody_else(&self) -> Option<String> {
        let front = self.shell.d.svc.power.front()?.unwrap_or_default();
        (front != self.shell.user).then(|| front.to_owned())
    }

    /// The bar and the background have their first picture.
    fn drawn(&self) -> bool {
        let shown = |id: SurfaceId| {
            let surface = self.host.surface(id);
            surface.is_some_and(|s| s.window.configure().is_some())
        };
        shown(self.bar) && self.side.background.is_none_or(|(id, _)| shown(id))
    }

    /// What the shell kept for accounts that were removed goes.
    fn forget_removed(&self) {
        let news = self.link.as_ref().and_then(|link| link.removed.as_ref());
        while let Some(Ok(Some(accounts))) = news.map(|news| news.try_recv()) {
            for name in &accounts.names {
                crate::model::history::forget(self.history_dir.as_deref(), name);
            }
        }
    }

    /// Runs until `stop` says so (`None`), the compositor goes or somebody else is in front.
    fn run_for_one(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<String>, AppError> {
        while !stop() {
            self.turn()?;
            self.forget_removed();
            if let Some(next) = self.somebody_else() {
                return Ok(Some(next));
            }
            if self.drawn() {
                let user = &self.shell.user;
                self.link.iter_mut().for_each(|link| link.drawn_for(user));
            }
        }
        Ok(None)
    }
}

/// The options of the shell of `user`: nobody's looks at no folder.
fn options_for(options: &Options, user: &str) -> Options {
    let mut own = options.clone();
    if user.is_empty() {
        own.desk_folder = None;
        own.areas = None;
    }
    own
}

/// Runs the shell on the system clock, anew for every person who comes in front. `user`: whose
/// shell it is until the session service says who is in front.
pub fn run(options: &Options, user: &str, stop: &dyn Fn() -> bool) -> Result<(), AppError> {
    let (mut own, mut user) = (options.clone(), user.to_owned());
    while !stop() {
        // (the shell of the person before is gone, with its surfaces, before the next one starts)
        let clock = Arc::new(SystemClock::default());
        let next = DesktopApp::start(&own, &user, clock)?.run_for_one(stop)?;
        let Some(next) = next else {
            break;
        };
        own = options_for(options, &next);
        user = next;
    }
    Ok(())
}
