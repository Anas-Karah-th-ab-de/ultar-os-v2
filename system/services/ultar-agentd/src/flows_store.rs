//! The flows on disk: each one a file, beside it when it last ran and, while something is wrong
//! with it, where it came to a stand.

use super::{due, fault, fires, id_of, Event, Flow, Report, MAX_FLOWS};
use crate::tools;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ultar_bus::messages::agent::StepOutcome;

/// Where a flow that started by itself came to a stand. Kept next to it until it goes well or the
/// person changes it: they are told once, not at every run.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Stuck {
    /// When (Unix seconds).
    pub at: u64,
    /// At which step (from 1).
    pub step: usize,
    /// The sentence of the catalogue that says why.
    pub why: String,
}

impl Stuck {
    /// Where `report` ended at `at` (`None`: it went through).
    pub fn of(report: &Report, at: u64) -> Option<Self> {
        let why = match report.outcome() {
            _ if report.ok => return None,
            StepOutcome::NotConfirmed => "agent.flow.why.unconfirmed",
            StepOutcome::NotAllowed => "agent.flow.why.closed",
            _ => tools::fixed_answer(&report.told).unwrap_or("agent.flow.why.failed"),
        };
        Some(Self {
            at,
            step: report.done + 1,
            why: why.to_owned(),
        })
    }
}

/// The flows on disk.
#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// The flows kept in `dir/flows`.
    pub fn open(dir: &Path) -> Self {
        Self {
            dir: dir.join("flows"),
        }
    }

    /// The sets of apps the same person keeps ([`crate::usual`]), next to their flows.
    pub fn usual(&self) -> crate::usual::Shelf {
        crate::usual::Shelf::open(self.dir.parent().unwrap_or(&self.dir))
    }

    fn file(&self, id: &str, ext: &str) -> PathBuf {
        self.dir.join(format!("{id}.{ext}"))
    }

    /// Every flow, by name.
    pub fn list(&self) -> Vec<Flow> {
        let Ok(dir) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut flows: Vec<Flow> = dir
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "uflow"))
            .filter_map(|e| std::fs::read_to_string(e.path()).ok())
            .filter_map(|t| serde_json::from_str::<Flow>(&t).ok())
            .filter(|f| fault(f).is_none())
            .collect();
        flows.sort_by(|a, b| a.name.cmp(&b.name));
        flows
    }

    /// The flow called `name`.
    pub fn get(&self, name: &str) -> Option<Flow> {
        let text = std::fs::read_to_string(self.file(&id_of(name), "uflow")).ok()?;
        serde_json::from_str::<Flow>(&text)
            .ok()
            .filter(|f| fault(f).is_none())
    }

    /// Keeps `flow` (replacing the one of the same name) and counts it as run at `now`.
    pub fn save(&self, flow: &Flow, now: u64) -> Result<(), String> {
        if let Some(why) = fault(flow) {
            return Err(why);
        }
        let id = id_of(&flow.name);
        if self.get(&flow.name).is_none() && self.list().len() >= MAX_FLOWS {
            return Err(format!("there are already {MAX_FLOWS} flows"));
        }
        let text = serde_json::to_string_pretty(flow).map_err(|_| "not writable".to_owned())?;
        let part = self.file(&id, "part");
        let kept = std::fs::create_dir_all(&self.dir).is_ok()
            && std::fs::write(&part, text).is_ok()
            && std::fs::rename(&part, self.file(&id, "uflow")).is_ok();
        if !kept {
            return Err("the flow could not be written".to_owned());
        }
        self.went_well(&flow.name);
        self.ran(&flow.name, now);
        Ok(())
    }

    /// Removes the flow called `name`; whether there was one.
    pub fn delete(&self, name: &str) -> bool {
        let id = id_of(name);
        let _ = std::fs::remove_file(self.file(&id, "last"));
        self.went_well(name);
        !id.is_empty() && std::fs::remove_file(self.file(&id, "uflow")).is_ok()
    }

    /// When the flow called `name` last ran (0: never).
    pub fn last(&self, name: &str) -> u64 {
        let text = std::fs::read_to_string(self.file(&id_of(name), "last"));
        text.ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0)
    }

    /// Notes that the flow called `name` ran at `now`.
    pub fn ran(&self, name: &str, now: u64) {
        let _ = std::fs::write(self.file(&id_of(name), "last"), now.to_string());
    }

    /// Where the flow called `name` came to a stand (`None`: nothing is wrong with it).
    pub fn stuck(&self, name: &str) -> Option<Stuck> {
        let text = std::fs::read_to_string(self.file(&id_of(name), "stuck")).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Notes where the flow called `name` came to a stand; whether the person has yet to be told.
    pub fn stands(&self, name: &str, stuck: &Stuck) -> bool {
        let first = self.stuck(name).is_none();
        let text = serde_json::to_string(stuck).unwrap_or_default();
        let _ = std::fs::write(self.file(&id_of(name), "stuck"), text);
        first
    }

    /// Nothing is wrong (any more) with the flow called `name`.
    pub fn went_well(&self, name: &str) {
        let _ = std::fs::remove_file(self.file(&id_of(name), "stuck"));
    }

    /// The flows due at `now`, `offset_s` seconds east of UTC – of those the person agreed
    /// to start by themselves.
    pub fn due(&self, now: u64, offset_s: i32) -> Vec<Flow> {
        let mut flows = self.list();
        flows.retain(|f| f.starts_itself() && due(&f.trigger, self.last(&f.name), now, offset_s));
        flows
    }

    /// Switches the flow with `id` on or off; whether there is one and it was written.
    pub fn switch(&self, id: &str, on: bool) -> bool {
        let Some(mut flow) = self.get(id).filter(|f| id_of(&f.name) == id) else {
            return false;
        };
        flow.enabled = on;
        if on {
            // a new start: the person is told again when it comes to a stand
            self.went_well(id);
        }
        let Ok(text) = serde_json::to_string_pretty(&flow) else {
            return false;
        };
        let part = self.file(id, "part");
        std::fs::write(&part, text).is_ok()
            && std::fs::rename(&part, self.file(id, "uflow")).is_ok()
    }

    /// The flows `event` starts – of those the person agreed to start by themselves.
    pub fn fired(&self, event: &Event) -> Vec<Flow> {
        let mut flows = self.list();
        flows.retain(|f| f.starts_itself() && fires(&f.trigger, event));
        flows
    }
}
