//! The tools that keep and run flows ([`crate::flows`]).

use crate::flows::{self, Flow, Store};
use crate::toolbox::{done, BusTools};
use crate::tools::{Call, Outcome};
use std::time::{SystemTime, UNIX_EPOCH};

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
    let when = flows::trigger_words(flow.trigger);
    format!("{} ({when}): {}", flow.name, steps.join("; "))
}

fn save(store: &Store, call: &Call) -> Outcome {
    let Some(trigger) = flows::parse_trigger(call.arg("when")) else {
        return done(false, "when is manual, every 15m, every 2h or daily 07:30");
    };
    let Some(steps) = flows::parse_steps(call.arg("steps")) else {
        return done(
            false,
            "steps are written as: tool arg=value; tool arg=value",
        );
    };
    let flow = Flow {
        name: call.arg("name").trim().to_owned(),
        trigger,
        steps,
    };
    match store.save(&flow, now()) {
        Ok(()) => done(true, &format!("kept: {}", line(&flow))),
        Err(why) => done(false, &why),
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
            "flow_save" => save(store, call),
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
