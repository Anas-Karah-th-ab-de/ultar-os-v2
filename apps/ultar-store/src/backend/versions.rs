//! The versions of an installed app and the way back over the bus (`launcher.history`,
//! `launcher.rollback`; OFFEN-PLAN 2.13). The launcher asks an administrator in the system
//! dialog before it goes back for the Store, so the call may take as long as a removal.

use super::{bus_error, SystemBackend, UNINSTALL_TIMEOUT};
use crate::action::StoreEvent;
use crate::error::{BackendError, StoreError};
use crate::versions::{AppHistory, HistoryLine, VersionEvent};
use std::collections::BTreeMap;
use ultar_bus::messages::launcher::{self, HistoryKind};

/// The launcher's history in the Store's words.
pub fn history_of(app: &str, reply: launcher::HistoryReply) -> AppHistory {
    AppHistory {
        app: app.to_string(),
        lines: reply
            .entries
            .into_iter()
            .map(|e| HistoryLine {
                at: e.at,
                event: match e.kind {
                    HistoryKind::Installed => VersionEvent::Installed,
                    HistoryKind::Updated => VersionEvent::Updated,
                    HistoryKind::RolledBack => VersionEvent::RolledBack,
                    HistoryKind::Removed => VersionEvent::Removed,
                },
                version: e.version,
            })
            .collect(),
        rollback: reply.rollback,
    }
}

impl SystemBackend {
    /// The version each of `apps` was taken back from, where that happened last.
    pub(super) fn held_back(&self, apps: &[launcher::AppStatus]) -> BTreeMap<String, String> {
        let left = |a: &launcher::AppStatus| {
            let app = a.app.clone();
            let reply = self.call(&launcher::History { app }).ok()?;
            let from = history_of(&a.app, reply).held()?.to_owned();
            Some((a.app.clone(), from))
        };
        apps.iter().filter_map(left).collect()
    }

    /// `launcher.history`: an unreachable launcher shows no versions (no list from before
    /// stands in for it).
    pub(super) fn run_history(&self, app: String, send: &mut dyn FnMut(StoreEvent)) {
        let history = match self.call(&launcher::History { app: app.clone() }) {
            Ok(reply) => history_of(&app, reply),
            Err(_) => AppHistory {
                app,
                ..AppHistory::default()
            },
        };
        send(StoreEvent::History(history));
    }

    /// `launcher.rollback`: done only when the launcher says so.
    pub(super) fn run_rollback(&self, app: String, send: &mut dyn FnMut(StoreEvent)) {
        let back = launcher::Rollback { app: app.clone() };
        let answer = match self.bus.as_ref() {
            Some(bus) => bus.call(&back, UNINSTALL_TIMEOUT).map_err(bus_error),
            None => Err(BackendError::NoLauncher),
        };
        send(StoreEvent::OperationDone {
            app,
            result: answer.map(|_| ()).map_err(StoreError::Backend),
        });
    }
}
