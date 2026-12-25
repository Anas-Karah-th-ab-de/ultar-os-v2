//! Clicks of "What the helper knows" (boards HelperMemory, CompactHelperMemory): open and leave
//! the page, look at one ring, change one entry in place, forget one entry or all of them –
//! forgetting asks the
//! person in the system dialog first (`sysdialog.memory_forget`); the page goes on while the
//! dialog waits, and forgets only after the yes. Only Settings may change the list (`agent.memory*` in the bus policy); the
//! helper itself cannot.

use super::{Ctl, Outcome};
use crate::action::Act;
use crate::service::Ports;
use crate::state::{State, SubPage};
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
    if list.is_none_or(|l| l.notes.is_empty() && l.tasks.is_empty()) {
        state.status.helper.ring = None;
    }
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
            | Act::MemoryRing(_)
            | Act::MemoryRingAll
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

/// Shows only what is on `ring` (`None`: everything). On a narrow page the rings are below the
/// lists: the page goes to its top, where they begin.
fn look_at(c: &mut Ctl<'_>, ring: Option<usize>) -> Outcome {
    c.state.status.helper.ring = ring;
    if let Some(main) = c.view.main.filter(|_| crate::view::compact(c.ui)) {
        let _ = c.ui.set_scroll_offset(main, 0.0);
    }
    Outcome::rebuild()
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, node: NodeId, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Submitted, TextChanged};
    let entry = |state: &State, i: usize| crate::view::memory_shown(state).get(i).cloned();
    match (act, kind) {
        (Act::MemoryRing(i), Activated) => {
            let ring = c.state.status.helper.ring;
            look_at(c, (ring != Some(i)).then_some(i))
        }
        (Act::MemoryRingAll, Activated) => look_at(c, None),
        (Act::MemoryOpen, Activated) => {
            c.state.sub = SubPage::HelperMemory;
            c.state.status.helper.ring = None;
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
            Some(e) => ask(c, Some((e.kind, e.id)), Some(e.text)),
            None => Outcome::default(),
        },
        (Act::MemoryForgetAll, Activated) => ask(c, None, None),
        _ => Outcome::default(),
    }
}

/// Asks in the system dialog whether to forget the entry `which` (with its `words`) or, with
/// `None`, everything; one question at a time.
fn ask(c: &mut Ctl<'_>, which: Option<(MemoryKind, u32)>, words: Option<String>) -> Outcome {
    if c.state.status.helper.forgetting.is_some() {
        return Outcome::default();
    }
    match c.ports.assistant.memory.ask_forget(words) {
        Ok(()) => {
            c.state.status.helper.forgetting = Some(which);
            Outcome::default()
        }
        Err(e) => Outcome {
            toast: Some((Tone::Danger, e.text())),
            ..Outcome::default()
        },
    }
}

/// The person's answer: "Forget" removes the one entry or every note and every task; "Cancel"
/// and no answer keep everything.
pub fn poll(c: &mut Ctl<'_>) -> Option<Outcome> {
    let which = c.state.status.helper.forgetting?;
    let answer = c.ports.assistant.memory.forget_answer()?;
    c.state.status.helper.forgetting = None;
    let memory = &mut c.ports.assistant.memory;
    let result = match (answer, which) {
        (Ok(false), _) => return Some(Outcome::default()),
        (Err(e), _) => Err(e),
        (Ok(true), Some((kind, id))) => memory.forget(kind, Some(id)),
        (Ok(true), None) => memory
            .forget(MemoryKind::Note, None)
            .and_then(|n| memory.forget(MemoryKind::Task, None).map(|t| n + t)),
    };
    let toast = match result {
        Ok(_) => (Tone::Success, Text::key("app.settings.memory.forgotten")),
        Err(e) => (Tone::Danger, e.text()),
    };
    c.state.status.helper.editing = None;
    Some(reload(c, Some(toast)))
}
