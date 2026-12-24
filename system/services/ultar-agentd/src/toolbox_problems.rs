//! `problems` (OFFEN-PLAN 5.15): which parts of the system reported warnings and failures lately.
//! The log service counts them for the helper (`log.troubles`); the helper cannot read a record,
//! so no line of the log, no file name and no word of an app reaches the model.

use crate::toolbox::{done, BusTools, CALL_TIME};
use crate::tools::Outcome;
use ultar_bus::messages::log::{Troubles, TroublesReply};

/// How far back is looked when nothing is said: a day.
const DAY_HOURS: u32 = 24;
/// Most told in one answer.
const SHOWN: usize = 12;

fn ago(now_ms: u64, then_ms: u64) -> String {
    let minutes = now_ms.saturating_sub(then_ms) / 60_000;
    match minutes {
        0..=119 => format!("{minutes} minutes ago"),
        _ => format!("{} hours ago", minutes / 60),
    }
}

/// The answer for the model.
fn words(r: &TroublesReply) -> String {
    let since = ago(r.now_ms, r.from_ms);
    if r.troubles.is_empty() {
        return format!("no part of the system reported a warning or a failure since {since}");
    }
    let mut text = format!("reported since {since} (the names say what, no more is known here):\n");
    for t in r.troubles.iter().take(SHOWN) {
        let kind = if t.level >= 4 { "failure" } else { "warning" };
        let name = t.service.strip_prefix("system.").unwrap_or(&t.service);
        text.push_str(&format!(
            "{name}: {kind} {}, {} times, last {}\n",
            t.key,
            t.count,
            ago(r.now_ms, t.last_ms)
        ));
    }
    let left = r.troubles.len().saturating_sub(SHOWN) + r.more as usize;
    if left > 0 {
        text.push_str(&format!("and {left} more\n"));
    }
    text.trim_end().to_owned()
}

impl BusTools<'_> {
    /// `problems`: the last `hours` (a day when nothing is said).
    pub(crate) fn problems(&self, hours: &str) -> Outcome {
        let hours = match hours.trim() {
            "" => DAY_HOURS,
            said => match said.parse::<u32>() {
                Ok(h) if (1..=720).contains(&h) => h,
                _ => return done(false, "hours is a number from 1 to 720"),
            },
        };
        let ask = Troubles {
            minutes: hours * 60,
        };
        match self.client.call(&ask, CALL_TIME) {
            Ok(reply) => done(true, &words(&reply)),
            Err(_) => done(false, "the log service did not answer"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::log::Trouble;

    #[test]
    fn the_parts_with_problems_are_named_worst_first_and_few() {
        let now = 1_800_000_000_000;
        let one = |service: &str, key: &str, level, count, minutes: u64| Trouble {
            service: service.into(),
            key: key.into(),
            level,
            count,
            last_ms: now - minutes * 60_000,
        };
        let mut r = TroublesReply {
            now_ms: now,
            from_ms: now - 24 * 3_600_000,
            ..TroublesReply::default()
        };
        assert!(words(&r).starts_with("no part of the system"));
        r.troubles = vec![
            one("system.audiod", "audio.device.failed", 4, 5, 3),
            one("kernel", "kernel.line", 3, 1, 200),
        ];
        let text = words(&r);
        assert!(text.contains("audiod: failure audio.device.failed, 5 times, last 3 minutes ago"));
        assert!(text.contains("kernel: warning kernel.line, 1 times, last 3 hours ago"));
        r.troubles = (0..20).map(|_| one("system.x", "k", 3, 1, 1)).collect();
        r.more = 2;
        assert!(words(&r).ends_with("and 10 more"));
    }
}
