//! The planner of one request (OFFEN-PLAN 5.15): it keeps the model at the task instead of letting
//! it give up. A program, not a model: what it says is fixed and what it decides is counted.
//!
//! - **Plan.** A model may answer with `{"plan":["…","…"]}`; the steps are kept and shown to it
//!   again after every result, so a small model does not lose the thread.
//! - **Another way.** When a tool fails, the model is told which other tools reach the same thing
//!   here ([`others`]); an invented tool name gets the nearest real ones ([`nearest`]).
//! - **More steps for progress.** A request starts with [`START_STEPS`]; each new thing that
//!   worked adds one, up to [`MOST_STEPS`]. [`STUCK`] failures in a row end the search.
//! - **An answer at the end.** When the steps are used up the model is asked once to say what was
//!   found, what was done and what is left. So it is when it goes round in circles after a
//!   failure ([`Planner::astray`]), and when the person agreed twice in vain
//!   ([`tools::ASKED_ENOUGH`]): nobody is asked a third time.
//! - **No empty no.** A first answer that only declines, before any tool was used, is sent back
//!   once ([`gives_up`]). The second answer stands, whatever it is: a model that has a reason to
//!   say no keeps it.
//! - **No asking twice.** An answer that only asks in words whether it should do what the person
//!   asked for is sent back once ([`crate::leave`]): a yes, where one is needed, is for the system
//!   to ask for.
//! - **No false yes.** An answer after a change that failed is sent back once with what failed; so
//!   is one that comes when fewer steps worked than the plan has.
//!
//! **What it never does:** look for a way around the person. A step the person did not confirm, or
//! an area they closed ([`Limits::closes`]), is not a failure: no other tool is named for it, and
//! the model is told to leave it. Rights, confirmation and the audit log are checked for every
//! step in [`crate::session::run`] and the toolbox, outside of the model and of this planner.

use crate::leave;
use crate::toolbox_store::STORE_SEARCH;
use crate::tools::{self, Call, Limits, Outcome, Risk, TOOLS};
use ultar_bus::messages::agent::StepOutcome;

/// Steps a request starts with.
pub const START_STEPS: usize = 6;
/// Most steps of a request that keeps getting somewhere.
pub const MOST_STEPS: usize = 20;
/// Failures in a row after which the search for another way ends.
pub const STUCK: usize = 4;
/// Longest plan, and longest line of it in characters.
const PLAN_STEPS: usize = 8;
const PLAN_LINE: usize = 160;
/// Longest answer that can be nothing but a no, in characters.
const SHORT_NO: usize = 280;

/// Sent back once when the model gives up before it tried anything.
pub const TRY: &str = "That does not help the person yet. If it is a question, answer it from \
what you know, completely, and say what you are not sure of. If it is a task, use a tool; when no \
tool does all of it, do the part that can be done, name exactly what stands in the way and the \
next step the person can take. Stay with a no only when doing it would harm someone, and then \
say why and what you can do instead.";

/// Sent after a plan. Asked to compare its plan with the request first, the real model planned
/// again and again until the steps were used up (23.12.2026): a plan is followed by a step, always.
pub const GO: &str = "The plan stands. Do not plan again: answer now with the tool of its first \
step that is not done, {\"tool\":\"name\",\"args\":{}}. What the person asks for beside the plan \
is done too.";

/// Said beside what the Store found: the real model offered to install the app itself, which it
/// cannot (Gerätelauf 24.12.2026; the helper installs nothing, OFFEN-PLAN 5.5a).
pub const STORE: &str = "You cannot install an app. Do not offer it: offer to open the app's \
     page in the Store (store_show with its id), where the person installs it.\n";

/// Said beside a request a note has a word of: a small model did not think of the notes, whatever
/// their tool says about itself (test VM, 25.12.2026).
pub const KEPT: &str = "(You keep a note that may answer this: look first with recall, about one \
word of it.)";

/// Said beside the second section of the handbook in one request: asked when a code changes, which
/// the person had told the helper, a small model looked into the handbook six times (test device,
/// 25.12.2026).
pub const HANDBOOK: &str = "The handbook is only about this system. What the person told you to \
keep is in recall, what stands in their papers in find_documents. Use one of these now, or \
answer.\n";

/// Sent once when the model asks for the same list of tools again instead of using one.
pub const HAVE_IT: &str = "You already have this list. Do now what the person asked for, with one \
of its tools and the right arguments, or tell the person with {\"say\":\"text\"}.";

/// Said beside a change that is done: a small model wrote the same cell again under other names,
/// asked the person a second time and said in the end that it had not worked (test VM,
/// 25.12.2026).
pub const DONE: &str = "This is done and need not be done again. If the person asked for nothing \
else, tell them now that it is done.\n";

/// Sent instead of asking the person again for what they agreed to and what is done; once.
pub const DONE_ALREADY: &str = "This is already done in this request: the person agreed to it and \
it worked. Do what is still missing, or tell the person now with {\"say\":\"text\"} that it is \
done.";

/// Sent when no steps are left.
pub const CLOSE: &str = "No more tools for this request. Tell the person now with \
{\"say\":\"text\"}: what you found, what was done, what is not done and why, and the next step.";

/// What the planner knows about one request.
#[derive(Default)]
pub struct Planner {
    plan: Vec<String>,
    tried: Vec<(Call, StepOutcome)>,
    /// Failures since the last thing that worked.
    in_a_row: usize,
    sent_back: bool,
    asked_leave: bool,
    checked: bool,
    counted: bool,
    pushed: bool,
    reminded: bool,
}

impl Planner {
    /// Keeps the plan the model made (cut to what is useful); a new one replaces it.
    pub fn keep(&mut self, plan: Vec<String>) {
        let line = |s: String| s.split_whitespace().collect::<Vec<_>>().join(" ");
        self.plan = plan
            .into_iter()
            .map(line)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(PLAN_LINE).collect())
            .take(PLAN_STEPS)
            .collect();
    }

    /// Notes how a step went; whether it earns the request one more step.
    pub fn note(&mut self, call: &Call, (outcome, told): &Outcome) -> bool {
        let new = !self.tried.iter().any(|(c, _)| c.same_as(call));
        self.tried.push((call.clone(), *outcome));
        if *outcome == StepOutcome::Done {
            self.in_a_row = 0;
        } else {
            self.in_a_row += 1;
        }
        if told == tools::ASKED_ENOUGH {
            self.end();
        }
        new && *outcome == StepOutcome::Done
    }

    /// Too many failures in a row: no further tool is tried.
    pub fn stuck(&self) -> bool {
        self.in_a_row >= STUCK
    }

    /// No further tool is tried, whatever worked: the model tells the person how far it came.
    pub fn end(&mut self) {
        self.in_a_row = STUCK;
    }

    /// The sentence for the person when the model has no last words of its own.
    pub fn ended(&self) -> &'static str {
        if self.stuck() {
            "agent.tried"
        } else {
            "agent.too_many_steps"
        }
    }

    /// Whether something failed and nothing that does the same worked after it: what was looked
    /// at then is not what the person asked for. ("Read the file on the USB drive": two reads
    /// failed, then the storage was looked at, and its free space was the answer – Gerätelauf
    /// 24.12.2026. "Write 42 in D5": that failed, and the list of the office tools was the
    /// answer – test device, 25.12.2026.)
    pub fn astray(&self) -> bool {
        let open = Limits::default();
        let after = |i: usize, tool: &str| {
            let same = others(tool, &open, false);
            self.tried[i + 1..].iter().any(|(call, outcome)| {
                let does = call.tool == tool || same.contains(&call.tool.as_str());
                // (finding a file is not reading it, and looking is not doing)
                let looks = call.tool == "find_files" || changes(tool) && !changes(&call.tool);
                *outcome == StepOutcome::Done && does && !looks
            })
        };
        let failed = |i: usize| self.tried[i].1 == StepOutcome::Failed;
        (0..self.tried.len()).any(|i| failed(i) && !after(i, &self.tried[i].0.tool))
    }

    /// Whether the person already agreed to this very step in this request, it is done, and
    /// doing it again would change nothing they asked for.
    pub fn done_before(&self, call: &Call) -> bool {
        let dangerous = tools::find(&call.tool).is_some_and(|t| t.risk == Risk::Dangerous);
        let asked = dangerous && !adds_up(call);
        let mut done = self.tried.iter().filter(|(_, o)| *o == StepOutcome::Done);
        asked && done.any(|(before, _)| before.means(call))
    }

    /// What the model is told when it asks for such a step again; once.
    pub fn remind(&mut self) -> Option<&'static str> {
        (!std::mem::replace(&mut self.reminded, true)).then_some(DONE_ALREADY)
    }

    /// What the model is told when it asks for the same list of tools again; once.
    pub fn push(&mut self, tool: &str) -> Option<&'static str> {
        let first = guides(tool) && !std::mem::replace(&mut self.pushed, true);
        first.then_some(HAVE_IT)
    }

    /// What the model is told after a step, beside its result.
    pub fn advice(
        &self,
        call: &Call,
        (outcome, told): &Outcome,
        limits: &Limits,
        workshop: bool,
    ) -> String {
        let mut text = match (outcome, tools::find(&call.tool)) {
            (StepOutcome::Done, _) if call.tool == STORE_SEARCH => STORE.to_owned(),
            (StepOutcome::Done, _) if call.tool == "help" && self.uses("help") > 1 => {
                HANDBOOK.to_owned()
            }
            (StepOutcome::Done, _) if !workshop && changes(&call.tool) => DONE.to_owned(),
            (StepOutcome::Done, _) => String::new(),
            (StepOutcome::NotConfirmed, _) => "The person did not agree to this step. Leave it: \
                do not ask for it again and do not reach the same by another tool.\n"
                .to_owned(),
            (_, None) => named(
                "There is no tool of that name. The nearest are",
                &nearest(&call.tool, limits, workshop),
            ),
            (StepOutcome::NotAllowed, _) => "This is closed by the person's own settings or by \
                the state of the device. Do not look for a way around it: tell the person what is \
                closed, and go on with what is open.\n"
                .to_owned(),
            (StepOutcome::Failed, _) if told == tools::ASKED_ENOUGH => String::new(),
            (StepOutcome::Failed, Some(tool)) => format!(
                "{}Read why it failed; correct the arguments or try another way before you tell \
                 the person it cannot be done.\n",
                named(
                    "Other tools for the same",
                    &others(tool.name, limits, workshop)
                )
            ),
        };
        if !self.plan.is_empty() {
            text.push_str(&self.plan_words());
            text.push_str("- go on with the first step that is not done.\n");
        }
        text
    }

    /// What is wrong with `text` as the last word on `request`; asked at most once for each
    /// reason, so the model's second answer always stands.
    pub fn object(&mut self, request: &str, text: &str) -> Option<String> {
        if self.tried.is_empty() && !self.sent_back && gives_up(text) {
            self.sent_back = true;
            return Some(TRY.to_owned());
        }
        // (once a change was tried, a question is about something more, or about its failure)
        let only_looked = !self.tried.iter().any(|(call, _)| changes(&call.tool));
        if only_looked && !self.asked_leave && leave::asked_for(request, text) {
            self.asked_leave = true;
            return Some(leave::DO_IT.to_owned());
        }
        let open = self.not_done().join(", ");
        if !open.is_empty() && !self.checked {
            self.checked = true;
            return Some(format!(
                "Before you tell the person: these steps did not work: {open}. Try another way, \
                 or say plainly in your answer that they are not done."
            ));
        }
        let worked = self.worked();
        if worked < self.plan.len() && !self.counted {
            self.counted = true;
            return Some(format!(
                "Your plan has {} steps, {worked} tools worked so far. {}Do now what is still \
                 missing. If nothing is, give your answer again and name every part of the \
                 request that is not done.",
                self.plan.len(),
                self.plan_words()
            ));
        }
        None
    }

    /// How often `tool` was used.
    fn uses(&self, tool: &str) -> usize {
        self.tried.iter().filter(|(c, _)| c.tool == tool).count()
    }

    /// Different calls that worked.
    fn worked(&self) -> usize {
        let done = |i: usize| self.tried[i].1 == StepOutcome::Done;
        let first = |i: usize| {
            !self.tried[..i]
                .iter()
                .any(|(c, _)| c.same_as(&self.tried[i].0))
        };
        (0..self.tried.len())
            .filter(|&i| done(i) && first(i))
            .count()
    }

    fn plan_words(&self) -> String {
        let mut text = String::from("Your plan: ");
        for (i, step) in self.plan.iter().enumerate() {
            text.push_str(&format!("({}) {step} ", i + 1));
        }
        text
    }

    /// Changes that failed and did not work later either (the same tool). What the person
    /// refused or closed is not listed: they know.
    fn not_done(&self) -> Vec<&str> {
        let mut open: Vec<&str> = Vec::new();
        for (i, (call, outcome)) in self.tried.iter().enumerate() {
            let later = self.tried[i + 1..]
                .iter()
                .any(|(c, o)| c.tool == call.tool && *o == StepOutcome::Done);
            let failed = *outcome == StepOutcome::Failed && changes(&call.tool);
            if failed && !later && !open.contains(&&*call.tool) {
                open.push(&call.tool);
            }
        }
        open
    }
}

/// Whether what `tool` tells is for the model alone, names of tools and their arguments: it is
/// never the answer.
pub fn guides(tool: &str) -> bool {
    matches!(tool, "office_tools" | "app_templates")
}

/// Whether the same step again is meant: a package is built again after its code changed, a
/// second row is put in like the first. The person is asked each time.
fn adds_up(call: &Call) -> bool {
    const ONCE: [&str; 5] = [
        "_set_",
        "_clear_",
        "_replace_",
        "_insert_text",
        "_insert_paragraph",
    ];
    match call.tool.as_str() {
        "build_package" | "install_package" => true,
        "office_change" => !ONCE.iter().any(|does| call.arg("tool").contains(does)),
        _ => false,
    }
}

/// Whether `tool` does something, not only looks.
fn changes(tool: &str) -> bool {
    tools::find(tool).is_some_and(|t| t.risk != Risk::Reads)
}

fn named(lead: &str, tools: &[&str]) -> String {
    if tools.is_empty() {
        return String::new();
    }
    format!("{lead}: {}.\n", tools.join(", "))
}

/// A tool the model may be pointed to: listed now, not closed, able to work here.
fn open(name: &str, limits: &Limits, workshop: bool) -> bool {
    tools::find(name).is_some_and(|t| {
        tools::listed(t, workshop)
            && limits.closes(t).is_none()
            && !limits.missing.contains(&t.name)
    })
}

/// Other tools that reach what `tool` was used for, best first – only those open now.
pub fn others(tool: &str, limits: &Limits, workshop: bool) -> Vec<&'static str> {
    let all: &[&'static str] = match tool {
        "office_read" => &["find_files", "file_read", "file_search"],
        "file_read" => &["find_files", "office_read", "file_search"],
        "file_search" => &["find_files", "file_read", "office_read"],
        "file_open" => &["find_files", "file_read", "open_app"],
        "find_files" => &["find_documents"],
        "office_change" => &["office_tools", "sheet_write", "doc_replace", "doc_insert"],
        "sheet_write" | "sheet_add" | "doc_insert" | "doc_replace" => {
            &["file_read", "office_change"]
        }
        "open_app" | "close_app" => &["list_apps", "store_search", "store_show"],
        "store_show" => &["store_search", "open_app", "list_apps"],
        "store_search" => &["list_apps", "store_show"],
        "app_start" | "app_change" => &["app_templates", "app_show", "workshop"],
        "workshop" => &["app_templates", "app_start"],
        "check_project" | "build_package" | "install_package" => &["app_show", "check_project"],
        "code_write" | "code_edit" => &["code_read", "code_search", "code_files"],
        "code_test" | "code_build" => &["code_read", "code_edit", "code_search"],
        "code_read" | "code_search" => &["code_files"],
        "setting_set" | "setting_get" => &["settings_list", "settings_panels"],
        "settings_list" => &["settings_panels"],
        "wifi" | "bluetooth" | "airplane" => &["network_status", "services", "drivers"],
        "network_status" => &["services", "drivers", "help"],
        "set_volume" | "mute" | "media" => &["sound_status", "services", "drivers"],
        "eject" => &["storage"],
        "continue_on" | "send_file" | "ask_device" => &["devices"],
        "flow_run" | "flow_save" | "flow_delete" => &["flows"],
        "start_usual" => &["flows", "open_app"],
        "task_done" | "task_delete" => &["tasks"],
        "forget" => &["recall"],
        "dismiss_notification" => &["notifications"],
        "update_check" => &["updates"],
        "calculate" => &["help"],
        _ => &[],
    };
    all.iter()
        .copied()
        .filter(|n| *n != tool && open(n, limits, workshop))
        .collect()
}

/// The [`others`] that do the work of `tool` themselves and without Ultar Office: with one of
/// them a request goes on when the office suite is not there.
pub fn instead(tool: &str, limits: &Limits, workshop: bool) -> Vec<&'static str> {
    let mut others = others(tool, limits, workshop);
    others.retain(|other| *other != "find_files" && !other.starts_with("office_"));
    others
}

/// The open tools whose names are nearest to `name`: a word in common counts most, then the
/// spelling; at most three, none when nothing is near.
pub fn nearest(name: &str, limits: &Limits, workshop: bool) -> Vec<&'static str> {
    let wanted = name.to_ascii_lowercase();
    let words: Vec<&str> = wanted
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() > 2)
        .collect();
    let mut found: Vec<(usize, &'static str)> = TOOLS
        .iter()
        .filter(|t| open(t.name, limits, workshop))
        .filter_map(|t| {
            let shared = t
                .name
                .split('_')
                .filter(|w| {
                    words
                        .iter()
                        .any(|x| x.trim_end_matches('s') == w.trim_end_matches('s'))
                })
                .count();
            let far = distance(&wanted, t.name);
            let near = shared > 0 || far * 3 <= wanted.len();
            near.then_some((far + 10 * (3 - shared.min(3)), t.name))
        })
        .collect();
    found.sort();
    found.into_iter().take(3).map(|(_, n)| n).collect()
}

/// Edits (insert, remove, replace a letter) from `a` to `b`.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let here = (before + usize::from(ca != *cb))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            before = std::mem::replace(&mut row[j + 1], here);
        }
    }
    row[b.len()]
}

/// The words of a bare no in the three languages of the system (data to recognise, never shown).
const NO: &str = include_str!("planner_no.txt");

/// Whether an answer is nothing but a no: short, and it starts with (or its first sentence is)
/// one of the phrases of [`NO`]. A long answer that also names a limit is not one.
pub fn gives_up(text: &str) -> bool {
    if text.chars().count() > SHORT_NO {
        return false;
    }
    let text = text.to_lowercase().replace('’', "'");
    let first = text
        .split(['.', '!', '?', '؟', '\n'])
        .find(|s| !s.trim().is_empty())
        .unwrap_or("");
    NO.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .any(|no| first.contains(no))
}

#[cfg(test)]
#[path = "planner_tests.rs"]
mod tests;
