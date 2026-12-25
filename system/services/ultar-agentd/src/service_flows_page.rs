//! The person's page of the routines (Settings › Assistant › Routines, board *HelperFlows*,
//! OFFEN-PLAN 5.10): `agent.flows` lists them, `agent.flow_put` keeps one, `agent.flow_switch`
//! switches one on or off, `agent.flow_delete` removes one. Only Settings asks (bus policy).
//!
//! A routine that starts by itself is kept only after the person agreed in the system dialog:
//! the dialog shows its name, its trigger and every step verbatim, and the agreement is kept
//! with the routine for exactly that trigger. Keeping, switching and deleting are written to the
//! audit log (`agent.audit.flow`: what, whether it was agreed, whether it went; no name, no words).

use super::super::AgentService;
use crate::flows::{self, Consent, Flow, Store, Trigger};
use crate::toolbox::BusTools;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use ultar_bus::messages::agent_flows::{
    FlowDelete, FlowDone, FlowInfo, FlowList, FlowPut, FlowPutOutcome, FlowPutReply, FlowSwitch,
    FlowTrigger, Flows, MAX_NAME, MAX_WORDS,
};
use ultar_bus::messages::folder_watch::is_id;
use ultar_bus::messages::sysdialog::ActionSubject;
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

/// The helper's trigger of a trigger on the bus (`None`: not one it keeps – a folder without a
/// watch id, a time out of range).
pub(crate) fn trigger_of(t: &FlowTrigger) -> Option<Trigger> {
    Some(match t {
        FlowTrigger::Manual => Trigger::Manual,
        FlowTrigger::Every { minutes } => {
            let ok = (flows::MIN_EVERY..=7 * 24 * 60).contains(minutes);
            ok.then_some(Trigger::Every(*minutes))?
        }
        FlowTrigger::Daily { minute } => (*minute < 24 * 60).then_some(Trigger::Daily(*minute))?,
        FlowTrigger::Message => Trigger::Message,
        FlowTrigger::Device => Trigger::Device,
        FlowTrigger::Folder { id, name } => {
            let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
            is_id(id).then(|| Trigger::Folder {
                id: id.clone(),
                name,
            })?
        }
    })
}

/// The trigger as the bus says it.
pub(crate) fn bus_trigger(t: &Trigger) -> FlowTrigger {
    match t {
        Trigger::Manual => FlowTrigger::Manual,
        Trigger::Every(minutes) => FlowTrigger::Every { minutes: *minutes },
        Trigger::Daily(minute) => FlowTrigger::Daily { minute: *minute },
        Trigger::Message => FlowTrigger::Message,
        Trigger::Device => FlowTrigger::Device,
        Trigger::Folder { id, name } => FlowTrigger::Folder {
            id: id.clone(),
            name: name.clone(),
        },
    }
}

/// One step as a line: `tool arg=value …`.
fn step_line(step: &flows::Step) -> String {
    let args: Vec<String> = step.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{} {}", step.tool, args.join(" "))
        .trim()
        .to_owned()
}

/// Every routine, as the page shows it.
pub(crate) fn list(store: &Store) -> FlowList {
    let flows = store.list().into_iter().map(|f| FlowInfo {
        id: flows::id_of(&f.name),
        agreed: f.trigger == Trigger::Manual
            || f.consent.as_ref().is_some_and(|c| c.trigger == f.trigger),
        on: f.enabled,
        trigger: bus_trigger(&f.trigger),
        steps: f.steps.iter().map(step_line).collect(),
        last: store.last(&f.name),
        name: f.name,
    });
    FlowList {
        kept_nowhere: false,
        flows: flows.collect(),
    }
}

/// The routine `put` asks for, or why not.
pub(crate) fn flow_of(put: &FlowPut) -> Result<Flow, FlowPutReply> {
    let refused = |why: &str, part: Option<String>| FlowPutReply {
        outcome: FlowPutOutcome::Refused(why.to_owned()),
        not_understood: part,
    };
    if put.name.trim().is_empty() || put.name.len() > MAX_NAME || put.words.len() > MAX_WORDS {
        return Err(refused("name or words too long or empty", None));
    }
    let trigger = trigger_of(&put.trigger).ok_or_else(|| refused("no such trigger", None))?;
    let steps = flows::steps_from_words(&put.words)
        .map_err(|part| refused("a step is not understood", Some(part)))?;
    let flow = Flow {
        name: put.name.trim().to_owned(),
        trigger,
        steps,
        consent: None,
        enabled: true,
    };
    match flows::fault(&flow) {
        Some(why) => Err(refused(&why, None)),
        None => Ok(flow),
    }
}

/// What the system dialog shows for keeping `flow`: its name, its trigger and every step.
pub(crate) fn subject(flow: &Flow) -> ActionSubject {
    let when = flows::trigger_words(&flow.trigger);
    let steps: Vec<String> = flow.steps.iter().map(step_line).collect();
    let steps = steps.join("; ");
    ActionSubject::new(
        "flow_save",
        &[("name", &flow.name), ("when", &when), ("steps", &steps)],
    )
}

fn kept(flow: &Flow, store: &Store) -> FlowPutReply {
    let outcome = match store.save(flow, super::super::now()) {
        Ok(()) => FlowPutOutcome::Kept,
        Err(why) => FlowPutOutcome::Refused(why),
    };
    FlowPutReply {
        outcome,
        not_understood: None,
    }
}

/// Asks the person in the system dialog to agree to `flow` starting by itself and keeps it with
/// that agreement – or keeps nothing. Written to the audit log either way.
fn agree_and_keep(
    tools: &BusTools<'_>,
    mut flow: Flow,
    store: &Store,
    audit_log: &crate::audit::Audit,
) -> FlowPutReply {
    let action = subject(&flow);
    let agreed = tools
        .confirmed_by_administrator(&action)
        .is_some_and(|approval| approval.spend(&action));
    let reply = if agreed {
        flow.consent = Some(Consent {
            trigger: flow.trigger.clone(),
            at: super::super::now(),
        });
        kept(&flow, store)
    } else {
        FlowPutReply {
            outcome: FlowPutOutcome::NotConfirmed,
            not_understood: None,
        }
    };
    let ok = reply.outcome == FlowPutOutcome::Kept;
    audit_log.write(
        Record::new(Level::Notice, crate::audit::KEY_FLOW)
            .word("what", "put")
            .flag("agreed", agreed)
            .flag("ok", ok),
    );
    reply
}

impl AgentService {
    fn audit_flow(&self, what: &'static str, agreed: bool, ok: bool) {
        let record = Record::new(Level::Notice, crate::audit::KEY_FLOW)
            .word("what", what)
            .flag("agreed", agreed)
            .flag("ok", ok);
        self.guard.audit.write(record);
    }

    /// Answers `agent.flows`, `agent.flow_put`, `agent.flow_switch` and `agent.flow_delete`; any
    /// other request comes back unanswered.
    pub(in crate::service) fn flows_request(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        let m = request.method().to_owned();
        let store = self.flows();
        if m == Flows::METHOD {
            let reply = store.map_or_else(
                || FlowList {
                    kept_nowhere: true,
                    flows: Vec::new(),
                },
                |s| list(&s),
            );
            let _ = request.reply(&reply);
        } else if m == FlowSwitch::METHOD {
            let Ok(asked) = request.decode::<FlowSwitch>() else {
                let _ = request.fail(ErrorCode::BadPayload);
                return None;
            };
            let ok = store.is_some_and(|s| s.switch(&asked.id, asked.on));
            self.audit_flow(if asked.on { "on" } else { "off" }, false, ok);
            let _ = request.reply(&FlowDone { ok });
        } else if m == FlowDelete::METHOD {
            let Ok(asked) = request.decode::<FlowDelete>() else {
                let _ = request.fail(ErrorCode::BadPayload);
                return None;
            };
            let ok = store.is_some_and(|s| {
                s.get(&asked.id)
                    .is_some_and(|f| flows::id_of(&f.name) == asked.id)
                    && s.delete(&asked.id)
            });
            self.audit_flow("delete", false, ok);
            let _ = request.reply(&FlowDone { ok });
        } else if m == FlowPut::METHOD {
            self.flow_put(request, store, bus);
        } else {
            return Some(request);
        }
        None
    }

    /// `agent.flow_put`: a manual routine is kept at once; one that starts by itself only after
    /// the person agreed in the system dialog (asked in a worker: the dialog waits for them).
    fn flow_put(&mut self, request: IncomingRequest, store: Option<Store>, bus: &Bus<'_, Self>) {
        let Ok(put) = request.decode::<FlowPut>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let Some(store) = store else {
            let _ = request.reply(&FlowPutReply {
                outcome: FlowPutOutcome::Refused("nothing is kept on this device".into()),
                not_understood: None,
            });
            return;
        };
        let flow = match flow_of(&put) {
            Ok(flow) => flow,
            Err(reply) => {
                self.audit_flow("put", false, false);
                let _ = request.reply(&reply);
                return;
            }
        };
        if flow.trigger == Trigger::Manual {
            let reply = kept(&flow, &store);
            self.audit_flow("put", false, reply.outcome == FlowPutOutcome::Kept);
            let _ = request.reply(&reply);
            return;
        }
        let (reach, lately) = (self.reach_words(), self.lately());
        let limits = self.limits.clone();
        let (audit_log, next) = (self.guard.audit.clone(), self.next);
        let started = bus.later(move |client| {
            let tools = BusTools {
                client,
                reach,
                lately,
                id: next,
                shown: flow.name.clone(),
                limits,
                flows: None,
                memory: None,
                stop: Arc::new(AtomicBool::new(false)),
                audit: audit_log.clone(),
                undo: None,
                vain: Default::default(),
            };
            let reply = agree_and_keep(&tools, flow, &store, &audit_log);
            let _ = request.reply(&reply);
            Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
        });
        if !started {
            // the request moved into the worker that did not start: the caller times out
            self.audit_flow("put", false, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(trigger: FlowTrigger, words: &str) -> FlowPut {
        FlowPut {
            name: "Office morning".into(),
            trigger,
            words: words.into(),
        }
    }

    #[test]
    fn a_put_becomes_a_routine_only_when_trigger_and_words_hold() {
        let f = flow_of(&put(
            FlowTrigger::Daily { minute: 450 },
            "set_volume percent=20\nwifi on=true",
        ))
        .unwrap();
        assert_eq!(f.trigger, Trigger::Daily(450));
        assert_eq!(f.steps.len(), 2);
        assert_eq!(f.consent, None, "agreed only in the dialog");
        let folder = FlowTrigger::Folder {
            id: "0123456789abcdef".into(),
            name: "Documents › Invoices".into(),
        };
        assert!(flow_of(&put(folder, "mute on=true")).is_ok());
        // counter-checks
        for bad in [
            FlowTrigger::Every { minutes: 4 },
            FlowTrigger::Daily { minute: 1440 },
            FlowTrigger::Folder {
                id: "/home/p/Invoices".into(),
                name: "x".into(),
            },
        ] {
            assert!(
                flow_of(&put(bad.clone(), "mute on=true")).is_err(),
                "{bad:?}"
            );
        }
        let not = flow_of(&put(FlowTrigger::Message, "mute on=true; fly to the moon")).unwrap_err();
        assert_eq!(not.not_understood.as_deref(), Some("fly to the moon"));
        assert!(
            flow_of(&put(FlowTrigger::Message, "flow_delete name=x")).is_err(),
            "no flow tools"
        );
        assert!(flow_of(&put(FlowTrigger::Message, "")).is_err(), "no steps");
        let long = FlowPut {
            name: "x".repeat(MAX_NAME + 1),
            ..put(FlowTrigger::Manual, "mute on=true")
        };
        assert!(flow_of(&long).is_err());
    }

    #[test]
    fn the_dialog_names_routine_trigger_and_every_step() {
        let f = flow_of(&put(
            FlowTrigger::Message,
            "mute on=true; set_volume percent=20",
        ))
        .unwrap();
        let s = subject(&f);
        assert_eq!(s.tool, "flow_save");
        let args: Vec<(&str, &str)> = s
            .args
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(
            args,
            [
                ("name", "Office morning"),
                ("when", "on message"),
                ("steps", "mute on=true; set_volume percent=20")
            ]
        );
        for t in [
            FlowTrigger::Manual,
            FlowTrigger::Every { minutes: 15 },
            FlowTrigger::Daily { minute: 450 },
            FlowTrigger::Message,
            FlowTrigger::Device,
            FlowTrigger::Folder {
                id: "0123456789abcdef".into(),
                name: "In".into(),
            },
        ] {
            assert_eq!(bus_trigger(&trigger_of(&t).unwrap()), t);
        }
    }
}
