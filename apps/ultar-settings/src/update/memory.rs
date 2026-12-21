//! Clicks of "What the helper knows" (boards HelperMemory, CompactHelperMemory): open and leave
//! the page, change one entry in place, forget one entry or all of them – forgetting asks in a
//! dialog first. Only Settings may change the list (`agent.memory*` in the bus policy); the
//! helper itself cannot.

use super::{ask, close, dialog_error, Ctl, Outcome};
use crate::action::Act;
use crate::service::Ports;
use crate::state::{DialogPurpose, State, SubPage};
use crate::view::memory_entries;
use ultar_bus::messages::agent_memory::MemoryKind;
use ultar_bus::Text;
use ultar_ui::event::ActionKind;
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::Tone;

/// Reads the notes and tasks (`None`: no helper on this device).
pub fn load(state: &mut State, ports: &mut Ports) {
    state.status.helper.memory = ports.assistant.memory.list().ok();
    let list = state.status.helper.memory.as_ref();
    // an entry being changed that is gone (forgotten elsewhere) is no longer changed
    let still = |kind: MemoryKind, id: u32| {
        list.is_some_and(|l| {
            memory_entries(l)
                .iter()
                .any(|e| e.kind == kind && e.id == id)
        })
    };
    if let Some((kind, id, _)) = state.status.helper.editing {
        if !still(kind, id) {
            state.status.helper.editing = None;
        }
    }
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::MemoryOpen
            | Act::MemoryBack
            | Act::MemoryEdit(_)
            | Act::MemoryField
            | Act::MemorySave
            | Act::MemoryCancel
            | Act::MemoryForget(_)
            | Act::MemoryForgetAll
    )
}

fn reload(c: &mut Ctl<'_>, toast: Option<(Tone, Text)>) -> Outcome {
    load(c.state, c.ports);
    Outcome {
        rebuild: true,
        toast,
        ..Outcome::default()
    }
}

fn save(c: &mut Ctl<'_>) -> Outcome {
    let Some((kind, id, text)) = c.state.status.helper.editing.clone() else {
        return Outcome::default();
    };
    match c.ports.assistant.memory.edit(kind, id, text.trim()) {
        Ok(()) => {
            c.state.status.helper.editing = None;
            let said = Text::key("app.settings.memory.saved");
            reload(c, Some((Tone::Success, said)))
        }
        // the line stays open with the words typed, the toast says why
        Err(e) => Outcome {
            toast: Some((Tone::Danger, e.text())),
            ..Outcome::default()
        },
    }
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, node: NodeId, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Submitted, TextChanged};
    let entry = |state: &State, i: usize| crate::view::memory_shown(state).get(i).cloned();
    match (act, kind) {
        (Act::MemoryOpen, Activated) => {
            c.state.sub = SubPage::HelperMemory;
            c.state.status.helper.editing = None;
            reload(c, None)
        }
        (Act::MemoryBack, Activated) => {
            c.state.sub = SubPage::None;
            c.state.status.helper.editing = None;
            reload(c, None)
        }
        (Act::MemoryEdit(i), Activated) => match entry(c.state, i) {
            Some(e) => {
                c.state.status.helper.editing = Some((e.kind, e.id, e.text));
                Outcome::rebuild()
            }
            None => Outcome::default(),
        },
        (Act::MemoryField, TextChanged) => {
            let typed = c.ui.text(node).map(str::to_owned).unwrap_or_default();
            if let Some(editing) = c.state.status.helper.editing.as_mut() {
                editing.2 = typed;
            }
            Outcome::default()
        }
        (Act::MemoryField, Submitted) | (Act::MemorySave, Activated) => save(c),
        (Act::MemoryCancel, Activated) => {
            c.state.status.helper.editing = None;
            Outcome::rebuild()
        }
        (Act::MemoryForget(i), Activated) => match entry(c.state, i) {
            Some(e) => ask(c.state, DialogPurpose::MemoryForget(e.kind, e.id)),
            None => Outcome::default(),
        },
        (Act::MemoryForgetAll, Activated) => ask(c.state, DialogPurpose::MemoryForgetAll),
        _ => Outcome::default(),
    }
}

/// "Forget" in the dialog: the one entry, or every note and every task.
pub fn dialog_ok(c: &mut Ctl<'_>, purpose: DialogPurpose) -> Outcome {
    let memory = &mut c.ports.assistant.memory;
    let result = match purpose {
        DialogPurpose::MemoryForget(kind, id) => memory.forget(kind, Some(id)),
        _ => memory
            .forget(MemoryKind::Note, None)
            .and_then(|n| memory.forget(MemoryKind::Task, None).map(|t| n + t)),
    };
    if let Err(e) = result {
        return dialog_error(c.state, e.text());
    }
    close(c.state);
    c.state.status.helper.editing = None;
    let said = Text::key("app.settings.memory.forgotten");
    Outcome {
        dialog: true,
        ..reload(c, Some((Tone::Success, said)))
    }
}
