//! Bus contract of the update service (service name `update`, contract version 1).
//!
//! The types live in `ultar_bus::messages::update` since 21.12.2026 (OFFEN-PLAN 1.4), so that
//! the Settings app uses the same contract without a copy; this module re-exports them.

pub use ultar_bus::messages::update::*;

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::{Call, Topic};

    #[test]
    fn phase_keys_are_distinct_and_busy_is_marked() {
        let keys: std::collections::BTreeSet<_> = Phase::ALL.iter().map(|p| p.key()).collect();
        assert_eq!(keys.len(), Phase::ALL.len());
        assert!(Phase::Downloading.busy() && Phase::Applying.busy() && Phase::Checking.busy());
        assert!(!Phase::Staged.busy() && !Phase::RebootRequired.busy());
    }

    #[test]
    fn messages_round_trip_on_the_wire() {
        let progress = Progress {
            phase: Phase::Downloading,
            done: 5,
            total: 10,
            version: Some("0.7.1".into()),
            critical: true,
            notes_key: Some("update.notes.v0_7_1".into()),
            error_key: None,
        };
        let bytes = ultar_bus::encode(&progress).unwrap();
        assert_eq!(ultar_bus::decode::<Progress>(&bytes).unwrap(), progress);
        let policy = PolicyMessage {
            automatic: true,
            window: Some((60, 300)),
            zone: "Europe/Berlin".into(),
            channel: "stable".into(),
            allow_metered: false,
            rate_limit_kib: 256,
        };
        let bytes = ultar_bus::encode(&policy).unwrap();
        assert_eq!(ultar_bus::decode::<PolicyMessage>(&bytes).unwrap(), policy);
        assert_eq!(Progress::TOPIC, "update.progress");
        const { assert!(Progress::RETAINED) };
    }

    #[test]
    fn method_names_are_valid_and_unique() {
        let unique: std::collections::BTreeSet<_> = METHODS.iter().collect();
        assert_eq!(unique.len(), METHODS.len());
        assert_eq!(METHODS.len(), 11);
        for method in METHODS {
            assert!(ultar_bus::is_valid_segment_name(method), "{method}");
        }
        assert_eq!(<Apply as Call>::SERVICE, "update");
        assert_eq!(<PolicyMessage as Call>::METHOD, "set_policy");
    }
}
