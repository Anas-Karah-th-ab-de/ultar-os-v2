//! The tools that keep notes and tasks ([`crate::memory`]).

use crate::memory::{due_in, id_of, Which};
use crate::toolbox::{done, BusTools, BAD};
use crate::tools::{Call, Outcome};
use std::time::{SystemTime, UNIX_EPOCH};

/// The tools of this file.
pub const OWN_TOOLS: [&str; 7] = [
    "remember",
    "recall",
    "forget",
    "task_add",
    "tasks",
    "task_done",
    "task_delete",
];
/// Those of them that keep words. Words that were read from somewhere (a document, the
/// screen, a notification) are never kept: see [`crate::session`].
pub const KEEPING: [&str; 2] = ["remember", "task_add"];

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

fn told(result: Result<String, &'static str>) -> Outcome {
    match result {
        Ok(text) => done(true, &text),
        Err(why) => done(false, why),
    }
}

const AWAY: &str = "nothing is kept or read now: incognito is on, or this device keeps nothing";
const NO_ENTRY: &str = "there is no entry with this number";

impl BusTools<'_> {
    /// Why a tool of this file cannot work now (`None`: it can, or it is not one of
    /// them). Asked before the person confirms a removal: nobody confirms what cannot
    /// happen.
    pub(crate) fn memory_refuses(&self, tool: &str, call: &Call) -> Option<&'static str> {
        if !OWN_TOOLS.contains(&tool) {
            return None;
        }
        let Some(book) = &self.memory else {
            return Some(AWAY);
        };
        if !matches!(tool, "forget" | "task_delete") {
            return None;
        }
        match Which::read(call.arg("id")) {
            None => Some(BAD),
            Some(which) if !book.there(tool == "task_delete", which) => Some(NO_ENTRY),
            Some(_) => None,
        }
    }

    /// The tools of this file by name.
    pub(crate) fn run_memory(&self, tool: &str, call: &Call) -> Option<Outcome> {
        if !OWN_TOOLS.contains(&tool) {
            return None;
        }
        let Some(book) = &self.memory else {
            return Some(done(false, AWAY));
        };
        let which = || Which::read(call.arg("id")).ok_or(BAD);
        let id = || id_of(call.arg("id")).ok_or(BAD);
        Some(match tool {
            "remember" => told(book.remember(call.arg("text"), now())),
            "recall" => done(true, &book.recall(call.arg("about"), now())),
            "forget" => told(which().and_then(|w| book.forget(w))),
            "task_add" => {
                let now = now();
                let due = due_in(call.arg("due"), now);
                told(due.and_then(|due| book.task_add_due(call.arg("text"), now, due)))
            }
            "tasks" => done(true, &book.tasks_told()),
            "task_done" => told(id().and_then(|n| book.task_done(n))),
            _ => told(which().and_then(|w| book.task_delete(w))),
        })
    }
}
