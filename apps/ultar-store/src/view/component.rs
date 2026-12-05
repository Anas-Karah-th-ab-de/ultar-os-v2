//! What the app page shows differently for a runtime component („Linux programs“,
//! „Windows programs“, „Android apps“): it is not started and not removed from the Store,
//! its installation names its phase, and the page says what installing means.

use super::{muted, size_text, MainAction};
use crate::state::{OpState, Store};
use ultar_ui::tokens::TypeSize;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::Label;

/// The main action of a component's page.
pub(crate) fn main_action(store: &Store, id: &str) -> MainAction {
    if store.catalog.runtime.area.is_none() {
        MainAction::NoService
    } else if store.is_installed(id) {
        if store.update_available(id) && store.component_files(id).is_some() {
            MainAction::Update
        } else {
            MainAction::Component
        }
    } else if store.component_blocked(id) {
        MainAction::Blocked
    } else if store.component_files(id).is_some() {
        MainAction::Install
    } else {
        MainAction::Unavailable
    }
}

/// The text shown instead of a button.
pub(crate) const fn state_key(action: MainAction) -> Option<&'static str> {
    match action {
        MainAction::Component => Some("store.component.installed"),
        MainAction::Blocked => Some("store.component.blocked"),
        MainAction::NoService => Some("store.component.no-service"),
        _ => None,
    }
}

/// Whether the running operation of `id` can still be cancelled by the Store (an app's
/// always; a component's until its files are handed to the service).
pub(crate) fn cancellable(store: &Store, id: &str) -> bool {
    store
        .operation
        .as_ref()
        .and_then(|o| o.phase)
        .is_none_or(|phase| !store.is_component(id) || phase.cancellable())
}

/// The lines below the main action: the phase of a running installation, and what
/// installing the component means (size of the download, who confirms).
pub(crate) fn lines(ui: &mut Ui, parent: NodeId, store: &Store, id: &str) -> Result<(), UiError> {
    let Some(component) = store.component(id) else {
        return Ok(());
    };
    let running = store
        .operation
        .as_ref()
        .filter(|o| matches!(o.state(id), Some(OpState::Running(_))))
        .and_then(|o| o.phase);
    if let Some(phase) = running {
        muted(ui, parent, Label::key(phase.key()), TypeSize::S15)?;
    }
    let size = size_text(Some(component.archive.size_archive), ui);
    muted(
        ui,
        parent,
        Label::key_with("store.component.note", &[("size", &size)]),
        TypeSize::S13,
    )?;
    Ok(())
}
