//! The apps the shell offers and how they look: the launcher's list is read at the start,
//! whenever the app grid or the overview opens, and when an app shows a window that the list
//! did not name – at the first start the system's own apps are still registering while the
//! shell comes up, and their tiles in the bar had neither name nor symbol (G1, 24.12.2026).
//! Names and pictures of programs from other systems come from their service on a worker.

use super::link::Link;
use super::{AppError, DesktopApp};
use crate::model::faces::{dress, Face};
use crate::model::Desktop;
use crate::ports::LauncherPort;
use crate::shell::Outcome;
use std::sync::mpsc::{channel, Receiver};

/// Most app ids remembered as "asked".
const MAX_ASKED: usize = 256;

/// What is known about the programs from other systems.
#[derive(Default)]
pub(super) struct Faces {
    known: Vec<Face>,
    answer: Option<Receiver<Vec<Face>>>,
    /// Apps with a window that the launcher did not list when it was asked for them.
    asked: Vec<String>,
}

/// The launcher's apps as they are now, instead of the built-in list (it stays when the
/// launcher has none).
pub(super) fn read_apps(link: &Link, d: &mut Desktop) {
    if let Ok(ids) = link.ports.installed() {
        // the launcher answers (again): a start it was too slow for disabled nothing for good
        d.presence.launcher = true;
        if !ids.is_empty() {
            // the launcher's apps and the shell's own assistant (no package of the launcher)
            d.catalog = crate::model::apps::from_launcher(&ids);
        }
    }
}

impl DesktopApp {
    /// Reads the launcher's apps again.
    pub(super) fn refresh_apps(&mut self) {
        if let Some(link) = &self.link {
            read_apps(link, &mut self.shell.d);
        }
        self.show_faces();
    }

    /// Names and draws the apps that were read and asks for the faces of foreign programs.
    pub(super) fn show_faces(&mut self) {
        self.dress_apps();
        let foreign = |a: &crate::model::apps::AppInfo| a.id.starts_with("foreign.");
        let any = self.shell.d.catalog.iter().any(foreign);
        let Some(link) = self.link.as_ref().filter(|_| any) else {
            return;
        };
        if self.faces.answer.is_some() {
            return;
        }
        let (ports, (tx, rx)) = (link.ports.clone(), channel());
        let thread = std::thread::Builder::new().name("shell-faces".into());
        let started = thread.spawn(move || {
            let _ = tx.send(ports.foreign_faces());
        });
        self.faces.answer = started.is_ok().then_some(rx);
    }

    /// Names and draws the apps as far as their sources are known.
    pub(super) fn dress_apps(&mut self) {
        let d = &mut self.shell.d;
        let store = d.overview.store.as_ref();
        dress(&mut d.catalog, store, &self.faces.known, d.lang);
    }

    /// A window of an app the list does not name: the list is read again, once for every app.
    pub(super) fn follow_new_apps(&mut self) {
        let d = &self.shell.d;
        let unknown = |id: &String| {
            !id.is_empty()
                && !d.catalog.iter().any(|a| &a.id == id)
                && !self.faces.asked.contains(id)
        };
        let ids = d.windows.iter().map(|w| w.app_id.clone());
        let new: Vec<String> = ids.filter(unknown).collect();
        if new.is_empty() || self.faces.asked.len() + new.len() > MAX_ASKED {
            return;
        }
        self.faces.asked.extend(new);
        self.refresh_apps();
    }

    /// The answer about the programs from other systems, once it is there.
    pub(super) fn finish_faces(&mut self) -> Result<(), AppError> {
        let answer = self.faces.answer.as_ref().map(Receiver::try_recv);
        match answer {
            Some(Ok(known)) => {
                self.faces.answer = None;
                if known == self.faces.known {
                    return Ok(());
                }
                self.faces.known = known;
                self.dress_apps();
                self.rebuild(Outcome::surfaces())
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.faces.answer = None;
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
