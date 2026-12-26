//! Clicks of Settings › Assistant › Routines (board *HelperFlows*, OFFEN-PLAN 5.10): the list
//! with on/off, "New routine" with the four triggers (a folder is chosen in Files and watched by
//! the folder watch – never typed), the steps in the person's words, and a routine with Delete.
//! A routine that starts by itself is agreed to in the system dialog: the helper asks there when
//! it is kept; without a yes nothing is kept.

use super::{ask, close, dialog_error, fields, Ctl, Outcome};
use crate::action::Act;
use crate::service::Ports;
use crate::state::flows::{time_trigger, Draft, TriggerKind, TRIGGERS};
use crate::state::{DialogPurpose, State, SubPage};
use ultar_bus::messages::agent_flows::{FlowPut, FlowPutOutcome, FlowTrigger};
use ultar_bus::messages::filepick::{Picked, Purpose};
use ultar_bus::{Text, TextArg};
use ultar_dialog_core::named::on_a_drive;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Reads the routines.
pub fn load(state: &mut State, ports: &mut Ports) {
    let flows = &mut state.status.helper.flows;
    match ports.assistant.flows.list() {
        Ok(list) => {
            flows.list = Some(list);
            flows.error = None;
        }
        Err(e) => {
            flows.list = None;
            flows.error = Some(e.text());
        }
    }
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::FlowsOpen
            | Act::FlowsBack
            | Act::FlowNew
            | Act::FlowToggle(_)
            | Act::FlowOpen(_)
            | Act::FlowTrigger
            | Act::FlowFolder
            | Act::FlowCancel
            | Act::FlowNext
    )
}

fn reload(c: &mut Ctl<'_>, result: Result<(), crate::service::PortError>) -> Outcome {
    load(c.state, c.ports);
    Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}

/// Opens Files to choose the watched folder ([`picked`] takes the answer).
fn choose_folder(c: &mut Ctl<'_>) -> Outcome {
    let ticket = super::panel::new_ticket();
    match c.ports.picker.open(Purpose::Folder, &ticket) {
        Ok(()) => {
            c.state.status.helper.flows.pick = Some(ticket);
            Outcome::default()
        }
        Err(_) => Outcome::toast(Tone::Danger, "app.settings.place.unavailable"),
    }
}

/// Takes the picker's answer with the waiting ticket: the folder watch watches the chosen folder
/// and answers its id, which the routine keeps with the name the person saw. "Cancelled" and
/// other answers change nothing.
pub(super) fn picked(state: &mut State, ports: &mut Ports, answers: &[Picked]) -> Option<Outcome> {
    let ticket = state.status.helper.flows.pick.clone()?;
    let answer = answers.iter().find(|a| a.ticket == ticket)?;
    state.status.helper.flows.pick = None;
    let choice = answer.choice.as_ref()?;
    match ports.assistant.flows.watch(&choice.path) {
        Ok(id) => {
            state.status.helper.flows.draft.folder = Some((id, choice.name.clone()));
            Some(Outcome::dialog())
        }
        Err(e) => Some(Outcome::error(&e)),
    }
}

fn next(c: &mut Ctl<'_>) -> Outcome {
    let draft = &c.state.status.helper.flows.draft;
    if draft.trigger == TriggerKind::Folder && draft.folder.is_none() {
        return dialog_error(c.state, Text::key("app.settings.flows.folder.none"));
    }
    ask(c.state, DialogPurpose::FlowSteps)
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    match (act, kind) {
        (Act::FlowsOpen, ActionKind::Activated) => {
            c.state.sub = SubPage::HelperFlows;
            load(c.state, c.ports);
            Outcome::rebuild()
        }
        (Act::FlowsBack, ActionKind::Activated) => {
            c.state.sub = SubPage::None;
            Outcome::rebuild()
        }
        (Act::FlowNew, ActionKind::Activated) => {
            c.state.status.helper.flows.draft = Draft::default();
            ask(c.state, DialogPurpose::FlowTrigger)
        }
        (Act::FlowToggle(n), ActionKind::Toggled(on)) => {
            let id = c
                .state
                .status
                .helper
                .flows
                .flows()
                .get(n)
                .map(|f| f.id.clone());
            match id {
                Some(id) => {
                    let result = c.ports.assistant.flows.switch(&id, on);
                    reload(c, result)
                }
                None => Outcome::default(),
            }
        }
        (Act::FlowOpen(n), ActionKind::Activated)
            if n < c.state.status.helper.flows.flows().len() =>
        {
            let flow = c.state.status.helper.flows.flows().get(n);
            // a step on a drive is shown by the drive's name
            if flow.is_some_and(|f| on_a_drive(&f.steps)) {
                c.state.more.drives = c.ports.system.drives().unwrap_or_default();
            }
            ask(c.state, DialogPurpose::FlowOpen(n))
        }
        (Act::FlowTrigger, ActionKind::Selected(i)) => {
            if let Some(t) = TRIGGERS.get(i) {
                c.state.status.helper.flows.draft.trigger = *t;
            }
            Outcome::dialog()
        }
        (Act::FlowFolder, ActionKind::Activated) => choose_folder(c),
        (Act::FlowCancel, ActionKind::Activated | ActionKind::Closed) => close(c.state),
        (Act::FlowNext, ActionKind::Activated) => next(c),
        _ => Outcome::default(),
    }
}

/// The trigger of the draft with the time the person typed (`None`: no such time).
fn trigger(draft: &Draft, time: &str) -> Option<FlowTrigger> {
    Some(match draft.trigger {
        TriggerKind::Time => time_trigger(time)?,
        TriggerKind::Device => FlowTrigger::Device,
        TriggerKind::Message => FlowTrigger::Message,
        TriggerKind::Folder => {
            let (id, name) = draft.folder.clone()?;
            FlowTrigger::Folder { id, name }
        }
    })
}

/// "Save" of the steps: the helper keeps the routine – after the person's yes in the system
/// dialog when it starts by itself.
fn save(c: &mut Ctl<'_>) -> Outcome {
    let f = fields(c);
    let timed = c.state.status.helper.flows.draft.trigger == TriggerKind::Time;
    let (name, time, words) = match (timed, f.as_slice()) {
        (true, [name, time, words, ..]) => (name.clone(), time.clone(), words.clone()),
        (false, [name, words, ..]) => (name.clone(), String::new(), words.clone()),
        _ => return Outcome::default(),
    };
    let Some(trigger) = trigger(&c.state.status.helper.flows.draft, &time) else {
        return dialog_error(c.state, Text::key("app.settings.flows.time.bad"));
    };
    let put = FlowPut {
        name: name.trim().to_owned(),
        trigger,
        words,
    };
    match c.ports.assistant.flows.put(put) {
        Ok(reply) => match (reply.outcome, reply.not_understood) {
            (FlowPutOutcome::Kept, _) => {
                close(c.state);
                let out = reload(c, Ok(()));
                Outcome {
                    dialog: true,
                    toast: Some((Tone::Success, Text::key("app.settings.flows.kept"))),
                    ..out
                }
            }
            (FlowPutOutcome::NotConfirmed, _) => {
                dialog_error(c.state, Text::key("app.settings.flows.not_agreed"))
            }
            (_, Some(part)) => {
                let text =
                    Text::key("app.settings.flows.not_understood").with(TextArg::Verbatim(part));
                dialog_error(c.state, text)
            }
            (FlowPutOutcome::Refused(_), None) => {
                dialog_error(c.state, Text::key("app.settings.flows.refused"))
            }
        },
        Err(e) => dialog_error(c.state, e.text()),
    }
}

/// Delete in the routine's dialog; its folder is no longer watched when no other routine uses it.
fn delete(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let flows = c.state.status.helper.flows.flows().to_vec();
    let Some(flow) = flows.get(n) else {
        return close(c.state);
    };
    let result = c.ports.assistant.flows.delete(&flow.id);
    if let (Ok(()), FlowTrigger::Folder { id, .. }) = (&result, &flow.trigger) {
        let used = flows.iter().enumerate().any(|(i, f)| {
            i != n && matches!(&f.trigger, FlowTrigger::Folder { id: other, .. } if other == id)
        });
        if !used {
            let _ = c.ports.assistant.flows.unwatch(id);
        }
    }
    close(c.state);
    Outcome {
        dialog: true,
        ..reload(c, result)
    }
}

/// The primary button of one of this page's dialogs.
pub fn dialog_ok(c: &mut Ctl<'_>, purpose: DialogPurpose) -> Outcome {
    match purpose {
        DialogPurpose::FlowSteps => save(c),
        DialogPurpose::FlowOpen(n) => delete(c, n),
        DialogPurpose::FlowTrigger => next(c),
        _ => close(c.state),
    }
}
