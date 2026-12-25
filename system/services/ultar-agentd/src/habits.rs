//! What the person often asks the helper for, and at what time (OFFEN-PLAN 5.3b, "Vorschläge"):
//! counters in one small file of the person's own folder, from which one thing at a time is
//! proposed. Counted are only the tools of [`COUNTED`] – harmless, with one argument the person
//! chose: an app, a name they gave, on or off – never words, never what a paired device, a
//! routine or a document wanted; and only while the person lets the helper propose things
//! (`assistant.suggest`) and is not incognito. Switching it off deletes the file.
//!
//! Something is a habit when it was asked for on [`ENOUGH`] different days of the last two
//! weeks at about this time of the day. It is proposed at most once a day; "Not now" lets it
//! rest for a week, then for a month, then for good.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The tools whose use is counted.
pub const COUNTED: [&str; 4] = ["flow_run", "mute", "open_app", "start_usual"];
/// On how many days it was asked for, before it is proposed.
pub const ENOUGH: usize = 3;
/// Seconds of a day.
const DAY: u64 = 86_400;
/// How far back the days count.
const WINDOW: u64 = 14 * DAY;
/// "About this time": this many seconds before or after.
const NEAR: u64 = 3_600;
/// How long it rests after the first and the second "Not now".
const REST: [u64; 2] = [7 * DAY, 30 * DAY];
/// Most things counted, and most times of each.
const MAX_HABITS: usize = 40;
const MAX_TIMES: usize = 30;
/// Longest argument, in bytes.
const MAX_VALUE: usize = 80;
/// Largest file that is read.
const MAX_FILE: u64 = 64 * 1024;

/// One thing the person asked for, and when.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Habit {
    /// The tool.
    pub tool: String,
    /// Its one argument.
    pub value: String,
    /// When it was done (Unix seconds, oldest first).
    times: Vec<u64>,
    /// How often the person said "Not now".
    #[serde(default)]
    no: u8,
    /// It is not proposed before this time.
    #[serde(default)]
    rest_until: u64,
}

/// The time of the day, in seconds, `offset` seconds east of UTC.
fn of_day(at: u64, offset: i32) -> u64 {
    at.saturating_add_signed(offset.into()) % DAY
}

/// The day, counted from 1970, `offset` seconds east of UTC.
fn day(at: u64, offset: i32) -> u64 {
    at.saturating_add_signed(offset.into()) / DAY
}

impl Habit {
    /// `tool` used on `value`, never counted yet.
    pub fn of(tool: &str, value: &str) -> Self {
        Self {
            tool: tool.to_owned(),
            value: value.to_owned(),
            ..Self::default()
        }
    }

    /// On how many days before today it was asked for at about the time of `now`.
    fn days(&self, now: u64, offset: i32) -> usize {
        let clock = of_day(now, offset);
        let near = |at: &&u64| {
            let apart = of_day(**at, offset).abs_diff(clock);
            apart.min(DAY - apart) <= NEAR && **at + WINDOW > now && **at <= now
        };
        let days: BTreeSet<u64> = self
            .times
            .iter()
            .filter(near)
            .map(|at| day(*at, offset))
            .collect();
        days.iter().filter(|d| **d != day(now, offset)).count()
    }

    /// Whether it was done or proposed today.
    fn over_today(&self, now: u64, offset: i32) -> bool {
        let last = self.times.last().copied().unwrap_or(0);
        day(last, offset) == day(now, offset)
    }
}

/// The counters of one person.
#[derive(Clone, Debug)]
pub struct Habits {
    file: PathBuf,
}

impl Habits {
    /// The counters kept in `dir`.
    pub fn open(dir: &Path) -> Self {
        Self {
            file: dir.join("habits.json"),
        }
    }

    fn all(&self) -> Vec<Habit> {
        let small = std::fs::metadata(&self.file).is_ok_and(|m| m.len() <= MAX_FILE);
        let text = small.then(|| std::fs::read_to_string(&self.file).ok());
        let kept = text.flatten().and_then(|t| serde_json::from_str(&t).ok());
        let mut kept: Vec<Habit> = kept.unwrap_or_default();
        kept.retain(|h| COUNTED.contains(&h.tool.as_str()) && h.value.len() <= MAX_VALUE);
        kept
    }

    fn write(&self, kept: &[Habit]) -> bool {
        let Ok(text) = serde_json::to_string(kept) else {
            return false;
        };
        let part = self.file.with_extension("part");
        let mut file = std::fs::OpenOptions::new();
        let file = file.write(true).create(true).truncate(true).mode(0o600);
        let written = file
            .open(&part)
            .and_then(|mut f| f.write_all(text.as_bytes()));
        written.is_ok() && std::fs::rename(&part, &self.file).is_ok()
    }

    /// Deletes every counter.
    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.file);
    }

    /// `tool` was used on `value` at `now`, as the person asked.
    pub fn note(&self, tool: &str, value: &str, now: u64) {
        // an app of the system has two names (`files`, `org.ultar.files`): it is one habit
        let short = value.strip_prefix("org.ultar.");
        let value = short.filter(|_| tool == "open_app").unwrap_or(value);
        let fits = !value.is_empty() && value.len() <= MAX_VALUE;
        if !COUNTED.contains(&tool) || !fits || value.chars().any(char::is_control) {
            return;
        }
        let mut kept = self.all();
        let known = kept.iter().position(|h| h.tool == tool && h.value == value);
        let mut habit = known.map_or_else(|| Habit::of(tool, value), |i| kept.remove(i));
        habit.times.retain(|at| *at + WINDOW > now);
        habit.times.push(now);
        let old = habit.times.len().saturating_sub(MAX_TIMES);
        habit.times.drain(..old);
        // the newest stands last; what was not asked for the longest goes first
        kept.push(habit);
        let old = kept.len().saturating_sub(MAX_HABITS);
        kept.drain(..old);
        self.write(&kept);
    }

    /// What is proposed at `now` (`offset` seconds east of UTC): the habit of most days.
    pub fn due(&self, now: u64, offset: i32) -> Option<Habit> {
        let open = |h: &Habit| h.rest_until <= now && !h.over_today(now, offset);
        let kept = self.all().into_iter().filter(open);
        let counted = kept.map(|h| (h.days(now, offset), h));
        let best = counted.filter(|(days, _)| *days >= ENOUGH);
        best.max_by_key(|(days, _)| *days).map(|(_, habit)| habit)
    }

    fn change(&self, tool: &str, value: &str, change: impl FnOnce(&mut Habit)) {
        let mut kept = self.all();
        let habit = kept.iter_mut().find(|h| h.tool == tool && h.value == value);
        if let Some(habit) = habit {
            change(habit);
            self.write(&kept);
        }
    }

    /// It is proposed now: not again today, whatever becomes of it.
    pub fn proposed(&self, habit: &Habit, now: u64) {
        let until = now + DAY - NEAR;
        self.change(&habit.tool, &habit.value, |h| h.rest_until = until);
    }

    /// The person's answer.
    pub fn answered(&self, habit: &Habit, yes: bool, now: u64) {
        self.change(&habit.tool, &habit.value, |h| {
            if yes {
                h.no = 0;
            } else {
                let rest = REST
                    .get(usize::from(h.no))
                    .map_or(u64::MAX, |rest| now + rest);
                h.rest_until = rest;
                h.no = h.no.saturating_add(1);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 08:00 UTC of the day `n`.
    fn morning(n: u64) -> u64 {
        20_000 * DAY + n * DAY + 8 * 3_600
    }

    fn habits(tag: &str) -> Habits {
        let dir = std::env::temp_dir().join(format!("habits-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Habits::open(&dir)
    }

    fn due(h: &Habits, now: u64) -> Option<(String, String)> {
        h.due(now, 0).map(|h| (h.tool, h.value))
    }

    #[test]
    fn three_days_at_the_same_time_are_a_habit_and_the_time_of_day_counts() {
        let h = habits("days");
        for (n, minutes) in [(0, 0), (1, 40), (1, 50)] {
            h.note("start_usual", "Arbeit", morning(n) + minutes * 60);
        }
        assert_eq!(due(&h, morning(2)), None, "two days are none");
        h.note("start_usual", "Arbeit", morning(3) - 1_800);
        let work = Some(("start_usual".to_owned(), "Arbeit".to_owned()));
        assert_eq!(due(&h, morning(4)), work);
        assert_eq!(
            due(&h, morning(4) + 6 * 3_600),
            None,
            "not in the afternoon"
        );
        assert_eq!(due(&h, morning(20)), None, "two weeks later it is none");
        // around midnight: ten to twelve and ten past are the same time
        for n in 0..3 {
            h.note("mute", "true", morning(n) + 16 * 3_600 - 600 + n * 600);
        }
        let quiet = h.due(morning(3) + 16 * 3_600 + 60, 0).unwrap();
        assert_eq!(
            (quiet.tool.as_str(), quiet.value.as_str()),
            ("mute", "true")
        );
        // the day is the person's: 23:30 UTC is the next morning in Riyadh
        assert_eq!(
            day(morning(0) + 15 * 3_600 + 1_800, 3 * 3_600),
            day(morning(1), 0)
        );
    }

    #[test]
    fn it_is_proposed_once_a_day_and_not_now_lets_it_rest() {
        let h = habits("rest");
        let ask =
            |from: u64| (from..from + 3).for_each(|n| h.note("open_app", "files", morning(n)));
        ask(0);
        h.note("open_app", "files", morning(3));
        assert_eq!(due(&h, morning(3) + 600), None, "done today already");
        let habit = h.due(morning(4), 0).unwrap();
        h.proposed(&habit, morning(4));
        assert_eq!(due(&h, morning(4) + 1_200), None);
        assert!(
            due(&h, morning(5)).is_some(),
            "the next day it is proposed again"
        );
        h.answered(&habit, false, morning(5));
        ask(6);
        assert_eq!(due(&h, morning(10)), None);
        assert!(due(&h, morning(12) + 60).is_some(), "after a week");
        h.answered(&habit, false, morning(12));
        ask(38);
        assert_eq!(due(&h, morning(41)), None);
        ask(41);
        assert!(due(&h, morning(44)).is_some(), "after a month");
        // a yes in between forgives
        h.answered(&habit, true, morning(44));
        h.answered(&habit, false, morning(44));
        ask(50);
        assert!(due(&h, morning(53)).is_some());
        for _ in 0..2 {
            h.answered(&habit, false, morning(53));
        }
        ask(400);
        assert_eq!(due(&h, morning(403)), None, "the third time for good");
    }

    #[test]
    fn only_harmless_things_are_counted_and_a_spoiled_file_proposes_nothing() {
        let h = habits("counted");
        for tool in COUNTED {
            let tool = crate::tools::find(tool).unwrap();
            assert_eq!(tool.risk, crate::tools::Risk::Changes, "{}", tool.name);
            assert_eq!(tool.args.len(), 1, "{}", tool.name);
        }
        for n in 0..3 {
            h.note("send_text", "+49 151", morning(n));
            h.note("remember", "the door code is 4711", morning(n));
            h.note("open_app", "a\nb", morning(n));
            h.note("open_app", &"x".repeat(MAX_VALUE + 1), morning(n));
        }
        assert!(h.all().is_empty());
        h.note("open_app", "org.ultar.app0", morning(0));
        for n in 0..MAX_HABITS + 5 {
            h.note("open_app", &format!("app{n}"), morning(0) + n as u64);
        }
        let kept = h.all();
        assert_eq!((kept.len(), kept[0].value.as_str()), (MAX_HABITS, "app5"));
        let spoiled = r#"[{"tool":"power_off","value":"now","times":[1,2,3]}]"#;
        std::fs::write(&h.file, spoiled).unwrap();
        assert!(h.all().is_empty());
        h.clear();
        assert!(!h.file.exists());
    }
}
