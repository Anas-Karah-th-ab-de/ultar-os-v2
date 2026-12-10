//! What the person can take back (SECURITY-AUDIT S-13, plan 5.5; contract `agent.undo`).
//!
//! For every change of the kind "changes" ([`Risk::Changes`]) that was done, the helper keeps one
//! line per request: the way back when it knows one ([`Back`]), or that there is none. Only in
//! memory, for [`KEEP_FOR`], for the newest [`MAX_REQUESTS`] requests – a restart forgets it.
//!
//! The way back is a call of the helper's own tools, made like any other step
//! ([`crate::tools::use_tool`]: written to the audit log first, confirmed where the tool asks):
//!
//! | change | way back | checked first |
//! |---|---|---|
//! | `setting_set` | the old value | the setting still has the new one |
//! | `wifi`, `bluetooth`, `airplane`, `mute` | the switch as it was | it is still as the step left it |
//! | `set_volume` | the old volume | the volume is still the new one |
//! | `open_app` | `close_app` (the person confirms it: unsaved work) | – |
//! | `media` `play_pause` | `play_pause` again | – |
//!
//! Everything else of the kind "changes" (a screenshot, a note, a task, a flow, a message or
//! a file to another device, an unmounted drive, a dismissed notification, the screen lock) has
//! no way back: it is named irreversible. When a checked state changed again since, the way back
//! is not used – the helper never overwrites what someone did after it.

use crate::tools::{find, Call, Risk};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{UndoOutcome, UndoStep};

/// How long a way back is kept.
pub const KEEP_FOR: Duration = Duration::from_secs(30 * 60);
/// How many requests are kept.
pub const MAX_REQUESTS: usize = 8;
/// How many changes of one request are kept (a flow has at most 20 steps).
pub const MAX_CHANGES: usize = 24;

/// The way back of one change.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Back {
    /// The call that takes the change back.
    pub call: Call,
    /// The state the change left, as [`crate::toolbox_undo`] reads it (`None`: not checked):
    /// the way back is used only while the state is still this.
    pub left: Option<String>,
}

/// One change of a request.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    /// The tool of the change.
    pub tool: &'static str,
    /// Its way back (`None`: irreversible).
    pub back: Option<Back>,
}

/// The way back of `call` (a change that was done): `before` is the state before it, `left` the
/// state it left (both as read by [`crate::toolbox_undo`]; `None` where nothing is read).
pub fn back_of(call: &Call, before: Option<String>, left: Option<String>) -> Option<Back> {
    let back = |tool: &str, args: &[(&str, &str)], left: Option<String>| {
        Some(Back {
            call: Call::new(tool, args),
            left,
        })
    };
    match call.tool.as_str() {
        "wifi" | "bluetooth" | "airplane" | "mute" => {
            let (before, left) = (before?, left?);
            (before != left).then_some(())?;
            back(&call.tool, &[("on", &before)], Some(left))
        }
        "set_volume" => {
            let (before, left) = (before?, left?);
            (before != left).then_some(())?;
            back("set_volume", &[("percent", &before)], Some(left))
        }
        "setting_set" => {
            let (before, left) = (before?, left?);
            (before != left).then_some(())?;
            back(
                "setting_set",
                &[("key", call.arg("key")), ("value", &before)],
                Some(left),
            )
        }
        "open_app" => back("close_app", &[("app", call.arg("app"))], None),
        "media" if call.arg("button") == "play_pause" => {
            back("media", &[("button", "play_pause")], None)
        }
        _ => None,
    }
}

struct Kept {
    request: u64,
    at: Instant,
    changes: Vec<Change>,
}

/// The ways back of the latest requests. Cloning is cheap (one list).
#[derive(Clone, Default)]
pub struct Journal(Arc<Mutex<VecDeque<Kept>>>);

impl std::fmt::Debug for Journal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Journal").finish_non_exhaustive()
    }
}

impl Journal {
    fn kept(&self) -> std::sync::MutexGuard<'_, VecDeque<Kept>> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|k| k.at.elapsed() < KEEP_FOR);
        kept
    }

    /// Notes that request `request` did `change` (a change of the kind "changes").
    pub fn note(&self, request: u64, change: Change) {
        if find(change.tool).is_none_or(|t| t.risk != Risk::Changes) {
            return;
        }
        let mut kept = self.kept();
        if !kept.iter().any(|k| k.request == request) {
            if kept.len() >= MAX_REQUESTS {
                kept.pop_front();
            }
            kept.push_back(Kept {
                request,
                at: Instant::now(),
                changes: Vec::new(),
            });
        }
        let mine = kept.iter_mut().rev().find(|k| k.request == request);
        if let Some(mine) = mine.filter(|k| k.changes.len() < MAX_CHANGES) {
            mine.changes.push(change);
        }
    }

    /// Where the request `request` stands (0: the newest with a way back).
    fn place(kept: &VecDeque<Kept>, request: u64) -> Option<usize> {
        kept.iter().rposition(|k| match request {
            0 => k.changes.iter().any(|c| c.back.is_some()),
            n => k.request == n,
        })
    }

    /// The request `request` stands for (0: the newest with a way back) and its changes,
    /// newest first; it stays kept.
    pub fn look(&self, request: u64) -> Option<(u64, Vec<Change>)> {
        let kept = self.kept();
        let found = &kept[Self::place(&kept, request)?];
        Some((found.request, found.changes.iter().rev().cloned().collect()))
    }

    /// As [`Journal::look`], and forgets it in the same step: a way back is used once, also
    /// when two surfaces ask at once.
    pub fn take(&self, request: u64) -> Option<(u64, Vec<Change>)> {
        let mut kept = self.kept();
        let place = Self::place(&kept, request)?;
        let found = kept.remove(place)?;
        Some((found.request, found.changes.into_iter().rev().collect()))
    }
}

/// What the person would get back of `changes` (for `agent.undo` with `look`).
pub fn looked(changes: &[Change]) -> Vec<UndoStep> {
    let step = |c: &Change| UndoStep {
        tool: c.tool.to_owned(),
        outcome: match c.back {
            Some(_) => UndoOutcome::Undoable,
            None => UndoOutcome::Irreversible,
        },
    };
    changes.iter().map(step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::TOOLS;

    fn some(text: &str) -> Option<String> {
        Some(text.to_owned())
    }

    #[test]
    fn the_way_back_is_the_old_state_and_checks_the_new_one() {
        let wifi = Call::new("wifi", &[("on", "false")]);
        let back = back_of(&wifi, some("true"), some("false")).unwrap();
        assert_eq!(back.call, Call::new("wifi", &[("on", "true")]));
        assert_eq!(back.left.as_deref(), Some("false"));
        // nothing changed, or the state unknown: nothing to take back
        assert_eq!(back_of(&wifi, some("false"), some("false")), None);
        assert_eq!(back_of(&wifi, None, some("false")), None);
        let set = Call::new("setting_set", &[("key", "display.dark"), ("value", "on")]);
        let back = back_of(&set, some("false"), some("true")).unwrap();
        assert_eq!(back.call.arg("key"), "display.dark");
        assert_eq!(back.call.arg("value"), "false");
        let volume = back_of(&Call::new("set_volume", &[]), some("40"), some("70")).unwrap();
        assert_eq!(volume.call, Call::new("set_volume", &[("percent", "40")]));
        // an app it opened is closed again – a dangerous tool, so the person confirms it
        let open = Call::new("open_app", &[("app", "org.ultar.files")]);
        let close = back_of(&open, None, None).unwrap();
        assert_eq!(
            close.call,
            Call::new("close_app", &[("app", "org.ultar.files")])
        );
        assert_eq!(find("close_app").unwrap().risk, Risk::Dangerous);
        assert!(back_of(&Call::new("media", &[("button", "next")]), None, None).is_none());
    }

    /// Every change has a way back or is named irreversible; the ways back are tools the
    /// helper has, and none of them sends, keeps or deletes anything.
    #[test]
    fn every_change_is_reversible_or_named_irreversible() {
        let reversible = [
            "open_app",
            "setting_set",
            "wifi",
            "bluetooth",
            "airplane",
            "set_volume",
            "mute",
            "media",
        ];
        for tool in TOOLS.iter().filter(|t| t.risk == Risk::Changes) {
            let args: Vec<(&str, &str)> = tool.args.iter().map(|a| (*a, "play_pause")).collect();
            let call = Call::new(tool.name, &args);
            let back = back_of(&call, some("1"), some("2"));
            assert_eq!(
                back.is_some(),
                reversible.contains(&tool.name),
                "{}",
                tool.name
            );
            if let Some(back) = back {
                assert!(find(&back.call.tool).is_some(), "{}", tool.name);
                assert!(!back.call.tainted);
            }
        }
    }

    #[test]
    fn the_journal_keeps_the_newest_requests_and_each_way_back_once() {
        let journal = Journal::default();
        let change = |tool: &'static str, back: bool| Change {
            tool,
            back: back.then(|| Back {
                call: Call::new(tool, &[]),
                left: None,
            }),
        };
        journal.note(1, change("wifi", true));
        journal.note(1, change("screenshot", false));
        journal.note(2, change("screenshot", false));
        // looking and dangerous tools are not changes that are kept
        journal.note(3, change("battery", false));
        journal.note(3, change("power_off", false));
        // 0: the newest request with a way back, newest change first
        let (request, changes) = journal.look(0).unwrap();
        assert_eq!(request, 1);
        let shown = looked(&changes);
        let outcomes: Vec<_> = shown.iter().map(|s| (s.tool.as_str(), s.outcome)).collect();
        assert_eq!(
            outcomes,
            [
                ("screenshot", UndoOutcome::Irreversible),
                ("wifi", UndoOutcome::Undoable)
            ]
        );
        assert_eq!(journal.look(2).map(|(r, c)| (r, c.len())), Some((2, 1)));
        assert!(journal.look(3).is_none());
        // a way back is used once
        assert_eq!(journal.take(1).map(|(r, _)| r), Some(1));
        assert!(journal.take(1).is_none() && journal.look(0).is_none());
        // only the newest requests, and only so many changes each
        for n in 10..30 {
            for _ in 0..30 {
                journal.note(n, change("mute", true));
            }
        }
        let kept = journal.kept();
        assert_eq!(kept.len(), MAX_REQUESTS);
        assert_eq!(kept.front().map(|k| k.request), Some(22));
        assert!(kept.iter().all(|k| k.changes.len() == MAX_CHANGES));
    }
}
