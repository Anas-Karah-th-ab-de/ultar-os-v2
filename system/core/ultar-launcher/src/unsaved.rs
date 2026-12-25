//! What a program from another system could not bring back into the person's file lies in the
//! folder [`UNSAVED`] of that app (`ultar-wayland`, `src/files/kept.rs`: the file could not be
//! written, or the cell was ended before the copy was whole). Only the app's log said so; here the
//! person hears of it: which file, of which app, and in which folder it lies.
//!
//! The bridge in the cell puts each name on a list in the app's data. The launcher looks for it when
//! the cell is gone, when the bridge says that an earlier run left something, and after a sign-in:
//! when the device goes off or the person leaves nobody is there to be told. The cell is the app
//! itself, so nothing of the list is trusted – it is read without following a link and only up to a
//! bound, and which app it is about the launcher knows from where it lies.

use crate::appid::AppId;
use crate::launcher::{lock, Launcher};
use crate::places::walk::{self, Rule};
use rustix::fs::{unlinkat, AtFlags};
use std::io::Read;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::cellfiles::{UNSAVED, UNSAVED_LIST};
use ultar_bus::messages::notify::{Action, Body, Category, Post, Urgency, OPEN_APP};
use ultar_bus::{Text, TextArg};
use ultar_i18n::plain_name;
use ultar_service::log::{Level, Record};

/// The app in which the person finds the folder ([`crate::places`]).
const FILES: &str = "files";
/// Longest list that is read, in bytes.
const MAX_LIST: u64 = 16 * 1024;
/// Longest name that is shown whole, in characters.
const MAX_NAME: usize = 80;
/// Longest line of several names, in bytes.
const MAX_LINE: usize = 400;
/// How long the notification service may take.
const WAIT: Duration = Duration::from_secs(5);

/// `line` of the list as a name that can be shown: everything in it is seen.
fn shown(line: &str) -> String {
    let name = plain_name(line.trim());
    match name.char_indices().nth(MAX_NAME) {
        Some((at, _)) => format!("{}…", &name[..at]),
        None => name.into_owned(),
    }
}

/// The names on the list in the app's data `dir`.
fn names(dir: &OwnedFd, rule: Rule) -> Vec<String> {
    let mut bytes = Vec::new();
    if let Ok((list, _)) = walk::open_file(dir, UNSAVED_LIST, rule) {
        let _ = list.take(MAX_LIST).read_to_end(&mut bytes);
    }
    let mut names: Vec<String> = Vec::new();
    for name in String::from_utf8_lossy(&bytes).lines().map(shown) {
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// As many of `names` as fit into one line.
fn line_of(names: &[String]) -> String {
    let mut line = String::new();
    for name in names {
        if line.len() + name.len() > MAX_LINE {
            return line + " …";
        }
        if !line.is_empty() {
            line.push_str(" · ");
        }
        line.push_str(name);
    }
    line
}

/// What the person is told about the files `names` of the app `app`.
fn post(app: String, names: &[String]) -> Post {
    let place = |key: &str| {
        Text::key(key)
            .with(TextArg::Verbatim(app))
            .with(TextArg::Verbatim(UNSAVED.to_owned()))
    };
    let (title, body) = match names {
        [name] => (
            Text::key("launcher.unsaved.one").with(TextArg::Verbatim(name.clone())),
            place("launcher.unsaved.where"),
        ),
        several => (
            Text::key("launcher.unsaved.several"),
            place("launcher.unsaved.where_all").with(TextArg::Verbatim(line_of(several))),
        ),
    };
    Post {
        urgency: Urgency::Normal,
        category: Category::App,
        app_id: FILES.to_owned(),
        title,
        body: Body::Localized(body),
        actions: vec![Action {
            id: OPEN_APP.to_owned(),
            label: Text::key("launcher.unsaved.open"),
        }],
    }
}

impl Launcher {
    /// [`Self::tell_unsaved`] on a thread of its own: those that hear of the end of a cell have
    /// little stack (reading a manifest needs more) and other work.
    pub(crate) fn tell_unsaved_aside(self: &Arc<Self>, app: &AppId) {
        let (launcher, app) = (Arc::clone(self), app.clone());
        let _ = std::thread::Builder::new()
            .name("ultar-launcher-unsaved".into())
            .spawn(move || launcher.tell_unsaved(&app));
    }

    /// Tells the person which of their files `app` could not save. While nobody is there to hear
    /// it, or nobody to say it to, the list stays for the next time.
    pub fn tell_unsaved(&self, app: &AppId) {
        let here = {
            let core = lock(&self.core);
            !core.stopping && core.people.may_start()
        };
        let bus = lock(&self.bus).clone();
        let (true, Some(bus), Ok((dir, owner))) = (here, bus, self.area_root(app.as_str())) else {
            return;
        };
        let rule = Rule {
            owner: Some(owner),
            hidden: true,
        };
        let names = names(&dir, rule);
        if names.is_empty() {
            return;
        }
        let post = post(self.named(app.as_str()).name, &names);
        let told = bus.call(&post, WAIT).is_ok();
        if told {
            let _ = unlinkat(&dir, UNSAVED_LIST, AtFlags::empty());
        }
        self.logger.emit(
            Record::new(Level::Info, "launcher.unsaved")
                .id_or_invalid("app", app.as_str())
                .count("files", names.len() as u64)
                .flag("told", told),
        );
    }

    /// The same for every app from another system: somebody signed in.
    pub(crate) fn tell_all_unsaved(&self) {
        let apps: Vec<AppId> = {
            let core = lock(&self.core);
            let installed = core.store.state.apps().filter(|(_, e)| e.installed);
            installed.map(|(id, _)| id.clone()).collect()
        };
        for app in apps.iter().filter(|id| crate::foreign::is_foreign_id(id)) {
            self.tell_unsaved(app);
        }
    }
}

#[cfg(test)]
#[path = "unsaved_tests.rs"]
pub(crate) mod tests;
