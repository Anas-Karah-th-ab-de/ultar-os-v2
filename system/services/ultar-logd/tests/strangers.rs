//! Files with a segment name that are no part of the chain (device report HW-5f70e717, G8): segments
//! from before the device key with numbers above the chain's own, and an empty file a power cut
//! left behind. The service continues its own chain past them, `verify` names them without taking
//! them for a break, and retention removes them before any segment that can be checked.

mod common;

use common::{numbered, small_config, Rig};
use ultar_logd::chain::Chain;
use ultar_logd::storage::MemStorage;
use ultar_logd::verify::{verify, Problem, Report};

const MAX: u64 = 1 << 20;

fn device_key() -> Chain {
    Chain::keyed(b"0123456789abcdef0123456789abcdef")
}

fn check(rig: &Rig) -> Report {
    verify(&rig.disk, &rig.chain, MAX)
}

fn count(report: &Report, key: &str) -> usize {
    report.problems.iter().filter(|p| p.key() == key).count()
}

/// Segment files of a log written without a key whose numbers lie above `above`.
fn old_segments(above: u64) -> Vec<(String, Vec<u8>)> {
    let mut old = Rig::new(small_config(), Chain::unkeyed());
    for n in 0..400 {
        old.core.ingest("app.old", numbered(n));
    }
    old.core.sync();
    let files: Vec<(String, Vec<u8>)> = old
        .segments()
        .into_iter()
        .filter(|name| ultar_logd::segment::parse_segment_name(name).is_some_and(|n| n > above))
        .map(|name| (name.clone(), old.disk.file(&name).unwrap()))
        .collect();
    assert!(files.len() >= 2, "several old segments are needed");
    files
}

/// A keyed log of 30 records with old, unkeyed segments of higher numbers beside it.
fn device_log() -> (Rig, Vec<String>) {
    let mut rig = Rig::new(small_config(), device_key());
    for n in 0..30 {
        rig.core.ingest("app.a", numbered(n));
    }
    rig.core.sync();
    let old = old_segments(200);
    for (name, data) in &old {
        rig.disk.put(name, data.clone());
    }
    (rig, old.into_iter().map(|(name, _)| name).collect())
}

#[test]
fn every_start_continues_the_own_chain_past_older_segments_of_higher_numbers() {
    let (mut rig, old) = device_log();
    let own_before = rig.segments().len() - old.len();
    for round in 0..4 {
        rig = rig.reopen();
        rig.core.ingest("app.a", numbered(round));
        rig.core.sync();
        let report = check(&rig);
        assert_eq!(count(&report, "broken_chain"), 0, "{:?}", report.problems);
        // the old files stay named, each exactly once, and nothing else is wrong
        assert_eq!(report.problems.len(), old.len(), "{:?}", report.problems);
        for name in &old {
            assert!(report
                .problems
                .contains(&Problem::Unkeyed { name: name.clone() }));
        }
    }
    // a start goes on in the newest own segment; it does not begin a new one
    assert_eq!(rig.segments().len() - old.len(), own_before);
    // and every own record is still read (the old files do not hide a part of a segment)
    let report = check(&rig);
    assert_eq!(report.first_seq, Some(1));
    assert_eq!(Some(report.records), report.last_seq);
}

#[test]
fn files_outside_the_chain_are_removed_before_any_segment_of_the_chain() {
    let (mut rig, old) = device_log();
    let first_own = rig.segments()[0].clone();
    rig = rig.reopen();
    // enough records to need the room the old files take, not more
    let mut n = 0;
    while old.iter().any(|name| rig.disk.file(name).is_some()) {
        rig.core.ingest("app.a", numbered(n));
        n += 1;
        assert!(n < 2000, "the old files are never removed");
        assert!(
            rig.disk.file(&first_own).is_some(),
            "an own segment went before the files that cannot be checked"
        );
    }
    rig.core.sync();
    assert!(rig.segment_bytes() <= rig.config.store.total_bytes);
    let report = check(&rig);
    assert!(report.is_intact(), "{:?}", report.problems);
    assert_eq!(report.first_seq, Some(1));
}

#[test]
fn an_empty_file_left_by_a_power_cut_at_rotation_is_cleared_away() {
    let mut rig = Rig::new(small_config(), device_key());
    for n in 0..30 {
        rig.core.ingest("app.a", numbered(n));
    }
    rig.core.sync();
    // the file of the next segment exists, its header never reached the disk
    let empty = ultar_logd::segment::segment_name(31);
    rig.disk.put(&empty, Vec::new());
    assert_eq!(count(&check(&rig), "segment_damaged"), 1);
    let mut rig = rig.reopen();
    assert!(rig.disk.file(&empty).is_none_or(|data| !data.is_empty()));
    rig.core.ingest("app.a", numbered(0));
    rig.core.sync();
    let report = check(&rig);
    assert!(report.is_intact(), "{:?}", report.problems);
}

#[test]
fn a_file_outside_the_chain_does_not_hide_a_removed_segment() {
    let mut rig = Rig::new(small_config(), device_key());
    for n in 0..300 {
        rig.core.ingest("app.a", numbered(n));
    }
    rig.core.sync();
    let own = rig.segments();
    assert!(own.len() >= 4);
    // an old file whose number lies between the second and the third own segment
    let between = ultar_logd::segment::parse_segment_name(&own[2]).unwrap() - 1;
    let (_, data) = old_segments(0).remove(0);
    let stranger = ultar_logd::segment::segment_name(between);
    assert!(!own.contains(&stranger));
    rig.disk.put(&stranger, data);
    let report = check(&rig);
    assert_eq!(count(&report, "broken_chain"), 0, "{:?}", report.problems);
    assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
    // the segment before it is taken away: the one after it no longer fits, and says so
    let disk = MemStorage::with_capacity(u64::MAX / 2);
    for name in rig.disk.names() {
        if name != own[1] {
            disk.put(&name, rig.disk.file(&name).unwrap());
        }
    }
    let report = verify(&disk, &rig.chain, MAX);
    assert!(
        report.problems.contains(&Problem::BrokenChain {
            name: own[2].clone()
        }),
        "{:?}",
        report.problems
    );
}
