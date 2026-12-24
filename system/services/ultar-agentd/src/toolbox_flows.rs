//! The tools that keep and run flows ([`crate::flows`]).

use crate::flows::{self, Consent, Flow, Store, Trigger};
use crate::toolbox::{done, subject_of, BusTools};
use crate::tools::{self, Call, Outcome};
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_bus::messages::agent::StepOutcome;

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// One flow in a line for the model.
pub(crate) fn line(flow: &Flow) -> String {
    let steps: Vec<String> = flow
        .steps
        .iter()
        .map(|s| {
            let args: Vec<String> = s.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
            format!("{} {}", s.tool, args.join(" ")).trim().to_owned()
        })
        .collect();
    let when = flows::trigger_words(&flow.trigger);
    format!("{} ({when}): {}", flow.name, steps.join("; "))
}

/// What `flow_save` keeps from `call`: the flow, or why not (in words for the model).
fn flow_of(call: &Call) -> Result<Flow, Outcome> {
    let Some(trigger) = flows::parse_trigger(call.arg("when")) else {
        return Err(done(
            false,
            "when is manual, every 15m, every 2h, daily 07:30, on message or on device (a folder is chosen in Settings)",
        ));
    };
    let Some(steps) = flows::parse_steps(call.arg("steps")) else {
        return Err(done(
            false,
            "steps are written as: tool arg=value; tool arg=value",
        ));
    };
    Ok(Flow {
        name: call.arg("name").trim().to_owned(),
        trigger,
        steps,
        consent: None,
        enabled: true,
    })
}

impl BusTools<'_> {
    /// `flow_save`: keeps the flow. One that starts by itself (any trigger but `manual`) is
    /// kept only after the person agreed in the system dialog, which shows the name, the
    /// trigger and every step verbatim (OFFEN-PLAN 5.10); the agreement is kept with the
    /// flow and holds for exactly that trigger.
    fn save_flow(&self, store: &Store, call: &Call) -> Outcome {
        let mut flow = match flow_of(call) {
            Ok(flow) => flow,
            Err(refused) => return refused,
        };
        if let Some(why) = flows::fault(&flow) {
            return done(false, &why);
        }
        if flow.trigger != Trigger::Manual {
            let Some(tool) = tools::find("flow_save") else {
                return done(false, "no such tool");
            };
            let action = subject_of(tool, call);
            let agreed = self
                .confirmed_by_administrator(&action)
                .is_some_and(|approval| approval.spend(&action));
            if !agreed {
                return (
                    StepOutcome::NotConfirmed,
                    "the person did not agree that this flow starts by itself; it was not kept"
                        .to_owned(),
                );
            }
            flow.consent = Some(Consent {
                trigger: flow.trigger.clone(),
                at: now(),
            });
        }
        match store.save(&flow, now()) {
            Ok(()) => done(true, &format!("kept: {}", line(&flow))),
            Err(why) => done(false, &why),
        }
    }
}

impl BusTools<'_> {
    /// The tools of this file by name.
    pub(crate) fn run_flows(&self, tool: &str, call: &Call) -> Option<Outcome> {
        if !flows::OWN_TOOLS.contains(&tool) {
            return None;
        }
        let Some(store) = &self.flows else {
            return Some(done(false, "flows are not kept on this device"));
        };
        Some(match tool {
            "flows" => {
                let lines: Vec<String> = store.list().iter().map(line).collect();
                if lines.is_empty() {
                    done(true, "there are no flows")
                } else {
                    done(true, &lines.join("\n"))
                }
            }
            "flow_save" => self.save_flow(store, call),
            "flow_run" => match store.get(call.arg("name")) {
                Some(flow) => {
                    let report = flows::run(&flow, self, &self.limits);
                    store.ran(&flow.name, now());
                    let told = format!(
                        "{} of {} steps done. {}",
                        report.done,
                        flow.steps.len(),
                        report.told
                    );
                    done(report.ok, told.trim())
                }
                None => done(false, "no flow of this name"),
            },
            _ => done(store.delete(call.arg("name")), ""),
        })
    }
}
