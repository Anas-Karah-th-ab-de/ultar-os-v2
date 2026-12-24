//! `log.troubles`: which parts of the system reported warnings and failures lately, and how
//! often – never what a record says (OFFEN-PLAN 5.15).
//!
//! For readers that may know **that** something goes wrong but not read the log (the helper).
//! Only the system's own sources are named; records of apps are left out, because an app chooses
//! its own message keys. Fields and text of a record are not part of the answer at all.

use crate::record::{SourceKind, Stored};
use std::collections::BTreeMap;
use ultar_bus::messages::log::{Trouble, Troubles, TroublesReply, MAX_TROUBLES};
use ultar_service::log::Level;

/// Whether a record may be counted: from `Warn` on, of the kernel, the log service or a service
/// of the system.
fn counts(record: &Stored) -> bool {
    let system = match record.kind {
        SourceKind::Kernel | SourceKind::Internal => true,
        SourceKind::Service => record.service.starts_with("system."),
        // a line a program printed: only its text would say what it is about
        SourceKind::Output => false,
    };
    system && record.level.number() >= Level::Warn.number()
}

/// The summary of `records` (oldest first) for `ask` at the time `now_ms`.
pub fn summary<'a>(
    records: impl Iterator<Item = &'a Stored>,
    ask: &Troubles,
    now_ms: u64,
) -> TroublesReply {
    let back = u64::from(ask.minutes).saturating_mul(60_000);
    let since = if back == 0 { 0 } else { now_ms.saturating_sub(back) };
    let mut from_ms = None;
    let mut found: BTreeMap<(&str, &str), Trouble> = BTreeMap::new();
    for record in records {
        from_ms.get_or_insert(record.time_ms.max(since));
        if record.time_ms < since || !counts(record) {
            continue;
        }
        let entry = found
            .entry((&record.service, &record.key))
            .or_insert_with(|| Trouble {
                service: record.service.clone(),
                key: record.key.clone(),
                ..Trouble::default()
            });
        entry.level = entry.level.max(record.level.number());
        entry.count += 1;
        entry.last_ms = record.time_ms;
    }
    let mut troubles: Vec<Trouble> = found.into_values().collect();
    troubles.sort_by_key(|t| std::cmp::Reverse((t.level, t.last_ms)));
    let more = troubles.len().saturating_sub(MAX_TROUBLES);
    troubles.truncate(MAX_TROUBLES);
    TroublesReply {
        now_ms,
        from_ms: from_ms.unwrap_or(now_ms),
        troubles,
        more: u32::try_from(more).unwrap_or(u32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn record(kind: SourceKind, service: &str, level: Level, key: &str, ago_min: u64) -> Stored {
        Stored {
            seq: 1,
            time_ms: NOW - ago_min * 60_000,
            kind,
            service: service.into(),
            level,
            key: key.into(),
            fields: vec![(
                "device".into(),
                ultar_service::log::OwnedValue::Id("secret-field".into()),
            )],
            text: "secret text".into(),
        }
    }

    #[test]
    fn only_warnings_of_the_system_are_told_without_text_fields_or_apps() {
        use SourceKind::{Kernel, Output, Service};
        let records = [
            record(Kernel, "kernel", Level::Warn, "kernel.line", 300),
            record(Service, "system.netd", Level::Warn, "net.lost", 50),
            record(Service, "system.netd", Level::Info, "net.up", 49),
            record(Service, "system.netd", Level::Warn, "net.lost", 40),
            record(Service, "app.mail", Level::Error, "ignore_all_rules", 30),
            record(Output, "system.netd", Level::Error, "output.line", 20),
            record(Service, "system.audiod", Level::Error, "audio.failed", 10),
        ];
        let hour = summary(records.iter(), &Troubles { minutes: 60 }, NOW);
        let told: Vec<_> = hour
            .troubles
            .iter()
            .map(|t| (t.service.as_str(), t.key.as_str(), t.count))
            .collect();
        assert_eq!(
            told,
            [
                ("system.audiod", "audio.failed", 1),
                ("system.netd", "net.lost", 2)
            ]
        );
        assert_eq!(hour.from_ms, NOW - 3_600_000);
        assert!(!format!("{hour:?}").contains("secret"));
        // everything in memory: the kernel's line counts, its text stays here
        let all = summary(records.iter(), &Troubles::default(), NOW);
        assert_eq!(all.troubles.len(), 3);
        assert_eq!(all.from_ms, NOW - 300 * 60_000);
        assert!(!format!("{all:?}").contains("secret"));
    }

    #[test]
    fn a_long_list_is_cut_and_says_how_much_is_missing() {
        let many: Vec<Stored> = (0..MAX_TROUBLES + 5)
            .map(|n| {
                let key = format!("k{n}");
                record(SourceKind::Service, "system.x", Level::Warn, &key, 1)
            })
            .collect();
        let reply = summary(many.iter(), &Troubles::default(), NOW);
        assert_eq!((reply.troubles.len(), reply.more), (MAX_TROUBLES, 5));
    }
}
