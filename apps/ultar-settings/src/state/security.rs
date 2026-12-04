//! What Privacy & security shows above its rows (UI plan §3.3): the facts the system proved,
//! the updater's state, and the change history of settingsd.

use ultar_bus::messages::security::{SecurityFacts, UpdateHint};
use ultar_bus::messages::settings_history::HistoryEntry;
use ultar_bus::Text;

/// The security overview and the change history.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SecurityView {
    /// `security.state`, if reported.
    pub facts: Option<SecurityFacts>,
    /// The updater's state, if reported.
    pub update: Option<UpdateHint>,
    /// The changes, newest first.
    pub history: Vec<HistoryEntry>,
    /// Why the history could not be read.
    pub history_error: Option<Text>,
}
