//! The versions of an installed app and the way back (board *StoreVersions*, OFFEN-PLAN 2.13):
//! what the launcher installed of the app (`launcher.history`) and the one version before the
//! last update it keeps, to which `launcher.rollback` returns. Pure data; the launcher owns the
//! history and decides – it asks an administrator in the system dialog every time the Store
//! goes back (`launcher.confirm.rollback`), after the Store's own question.

use std::collections::BTreeMap;

/// What happened to the app (mirrors `ultar_bus::messages::launcher::HistoryKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionEvent {
    /// Installed (also again after a removal).
    Installed,
    /// Updated to a higher version.
    Updated,
    /// Went back to the version before.
    RolledBack,
    /// Removed.
    Removed,
}

/// One line of an app's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryLine {
    /// When (seconds since 1970, UTC).
    pub at: u64,
    /// What happened.
    pub event: VersionEvent,
    /// The version the app had afterwards (removed: the one removed).
    pub version: String,
}

/// The launcher's answer for one app.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppHistory {
    /// App id.
    pub app: String,
    /// Oldest first.
    pub lines: Vec<HistoryLine>,
    /// The version `launcher.rollback` would go back to now (`None`: there is none).
    pub rollback: Option<String>,
}

/// How a version stands on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// The installed version.
    Installed,
    /// Kept on this device: the app can go back to it.
    Kept,
    /// Not kept any more.
    Gone,
}

/// One row of the card "Versions": a version, when it came last, and how it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRow {
    /// The version.
    pub version: String,
    /// The newest line with this version (seconds since 1970).
    pub at: u64,
    /// How it stands.
    pub kept: Kept,
}

impl AppHistory {
    /// The version the person went back from, while that is the last thing that happened to the
    /// app: the Store offers only a newer one – what the question before going back says.
    pub fn held(&self) -> Option<&str> {
        let (last, before) = self.lines.split_last()?;
        let from = before
            .last()
            .filter(|_| last.event == VersionEvent::RolledBack)?;
        Some(&from.version)
    }

    /// The rows of the card, newest first, each version once; the installed version is the
    /// one `installed` names (the launcher's list), the kept one the history's `rollback`.
    pub fn rows(&self, installed: Option<&str>) -> Vec<VersionRow> {
        let mut rows: Vec<VersionRow> = Vec::new();
        for line in self.lines.iter().rev() {
            if rows.iter().any(|r| r.version == line.version) {
                continue;
            }
            let kept = if Some(line.version.as_str()) == installed {
                Kept::Installed
            } else if self.rollback.as_deref() == Some(line.version.as_str()) {
                Kept::Kept
            } else {
                Kept::Gone
            };
            rows.push(VersionRow {
                version: line.version.clone(),
                at: line.at,
                kept,
            });
        }
        rows
    }
}

/// What the app page asks and shows beyond the catalogue: the questions before a removal and
/// before going back, and the versions of the open app.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageAsks {
    /// The app whose removal waits for the person's answer (keep or delete the data).
    pub remove: Option<String>,
    /// The app whose way back waits for the person's answer (`store.rollback`).
    pub rollback: Option<String>,
    /// The versions of the open app, as the launcher last said.
    pub history: Option<AppHistory>,
    /// The apps the person took back to the version before, with the version they left
    /// ([`AppHistory::held`]).
    pub held: BTreeMap<String, String>,
}

impl PageAsks {
    /// The history of `app`, when the launcher answered for it.
    pub fn history_of(&self, app: &str) -> Option<&AppHistory> {
        self.history.as_ref().filter(|h| h.app == app)
    }

    /// The version `app` can go back to now.
    pub fn rollback_version(&self, app: &str) -> Option<&str> {
        self.history_of(app)?.rollback.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: u64, event: VersionEvent, version: &str) -> HistoryLine {
        HistoryLine {
            at,
            event,
            version: version.into(),
        }
    }

    #[test]
    fn rows_are_newest_first_once_per_version() {
        let h = AppHistory {
            app: "media".into(),
            lines: vec![
                line(1, VersionEvent::Installed, "1.3.0"),
                line(2, VersionEvent::Updated, "1.4.1"),
                line(3, VersionEvent::Updated, "1.4.2"),
            ],
            rollback: Some("1.4.1".into()),
        };
        let rows = h.rows(Some("1.4.2"));
        let got: Vec<_> = rows.iter().map(|r| (r.version.as_str(), r.kept)).collect();
        assert_eq!(
            got,
            [
                ("1.4.2", Kept::Installed),
                ("1.4.1", Kept::Kept),
                ("1.3.0", Kept::Gone)
            ]
        );
        // after going back: 1.4.1 is installed, nothing is kept, 1.4.2 is gone
        let mut back = h.clone();
        back.lines.push(line(4, VersionEvent::RolledBack, "1.4.1"));
        back.rollback = None;
        let got: Vec<_> = back
            .rows(Some("1.4.1"))
            .iter()
            .map(|r| (r.version.clone(), r.kept, r.at))
            .collect();
        assert_eq!(got[0], ("1.4.1".to_string(), Kept::Installed, 4));
        assert!(got.iter().all(|r| r.1 != Kept::Kept));
    }

    #[test]
    fn the_page_knows_only_the_history_of_its_app() {
        let asks = PageAsks {
            history: Some(AppHistory {
                app: "media".into(),
                lines: Vec::new(),
                rollback: Some("1.0".into()),
            }),
            ..PageAsks::default()
        };
        assert_eq!(asks.rollback_version("media"), Some("1.0"));
        assert_eq!(asks.rollback_version("office"), None);
    }
}
