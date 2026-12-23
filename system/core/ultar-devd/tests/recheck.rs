//! The recurring health check of active drivers (OFFEN-PLAN 4.17).

mod common;
mod rig;

use common::{boot, index_of, key, manifest, nic, NIC};
use rig::kernel_fmt::beelink;
use rig::Rig;
use ultar_bus::messages::device_service::DevicePhase;
use ultar_devd::recheck::{HEALTH_INTERVAL, HEALTH_RETRY};
use ultar_devd::{HealthFailure, HealthVerdict, Phase, StoredState};
use ultar_driverpkg::DriverIndex;

fn two_drivers() -> DriverIndex {
    let rule = "pci = [\"8086:0d4c\"]";
    let broad = "pci_class = [\"020000\"]";
    index_of(&[
        manifest("exact", "1.0.0", rule),
        manifest("broad", "1.0.0", broad),
    ])
}

#[test]
fn healthy_drivers_stay_and_nothing_is_reported() {
    let mut rig = boot(&two_drivers(), StoredState::default());
    rig.add(nic());
    rig.take_log();
    let result = rig.manager.recheck().unwrap();
    assert!(result.suspect.is_empty() && result.changed.is_empty());
    assert_eq!(result.next(), HEALTH_INTERVAL);
    assert_eq!(rig.log(), [format!("check exact {NIC}")]);
    assert_eq!(rig.events(), ["+exact"]);
}

#[test]
fn one_bad_answer_is_only_a_suspicion_and_a_good_one_clears_it() {
    let mut rig = boot(&two_drivers(), StoredState::default());
    rig.add(nic());
    for _ in 0..3 {
        rig.verdict("exact", HealthVerdict::Unhealthy(HealthFailure::Timeout));
        let result = rig.manager.recheck().unwrap();
        assert_eq!(result.suspect, [NIC]);
        assert_eq!(result.next(), HEALTH_RETRY);
        rig.heal("exact");
        assert_eq!(rig.manager.recheck().unwrap().next(), HEALTH_INTERVAL);
    }
    assert_eq!(rig.manager.phase(NIC), Some(Phase::Active));
    assert_eq!(rig.events(), ["+exact"]);
    assert!(rig.manager.quarantine().is_empty());
}

#[test]
fn a_driver_that_stopped_working_is_replaced_by_the_next() {
    let mut rig = boot(&two_drivers(), StoredState::default());
    rig.add(nic());
    rig.verdict("exact", HealthVerdict::Unhealthy(HealthFailure::NoResponse));
    rig.manager.recheck().unwrap();
    let result = rig.manager.recheck().unwrap();
    assert_eq!(result.changed.len(), 1);
    assert_eq!(result.changed[0].active, Some(key("broad")));
    assert_eq!(rig.events(), ["+exact", "-exact", "+broad"]);
    assert_eq!(rig.manager.quarantine().len(), 1);
    assert_eq!(rig.manager.phase(NIC), Some(Phase::Active));
}

#[test]
fn without_another_driver_the_device_counts_as_failed_until_it_is_searched_again() {
    let rule = "pci = [\"8086:0d4c\"]";
    let index = index_of(&[manifest("exact", "1.0.0", rule)]);
    let mut rig = boot(&index, StoredState::default());
    rig.add(nic());
    rig.verdict("exact", HealthVerdict::Unhealthy(HealthFailure::NoResponse));
    rig.manager.recheck().unwrap();
    rig.manager.recheck().unwrap();
    assert_eq!(rig.manager.phase(NIC), Some(Phase::Failed));
    assert_eq!(rig.events(), ["+exact", "-exact"]);
    // a device without a driver is not asked
    rig.take_log();
    assert_eq!(rig.manager.recheck().unwrap().next(), HEALTH_INTERVAL);
    assert!(rig.log().is_empty());
    // it works again: the next search takes it back
    rig.heal("exact");
    assert_eq!(rig.manager.rescan(NIC).unwrap().active, Some(key("exact")));
}

#[test]
fn a_device_that_went_is_forgotten() {
    let mut rig = boot(&two_drivers(), StoredState::default());
    rig.add(nic());
    rig.verdict("exact", HealthVerdict::DeviceGone);
    let result = rig.manager.recheck().unwrap();
    assert_eq!(result.changed.len(), 1);
    assert_eq!(rig.manager.phase(NIC), None);
    assert!(rig.manager.quarantine().is_empty());
}

/// The whole daemon over the kernel's files: a disk whose medium can no longer be read.
#[test]
fn the_daemon_sees_a_disk_that_no_longer_reads() {
    const NVME: &str = "0000:01:00.0";
    let rig = Rig::new("recheck");
    beelink().write_ultar_root(&rig.root);
    rig.standard_depot();
    let (mut daemon, _bus) = rig.start();
    let phase = |daemon: &ultar_devd::daemon::Daemon| {
        rig::row(&daemon.list(), "pci:01:00.0").phase.clone()
    };
    assert_eq!(phase(&daemon), DevicePhase::Active);
    assert_eq!(daemon.recheck(), HEALTH_INTERVAL);
    let health = rig
        .root
        .join("sys/bus/pci/devices")
        .join(NVME)
        .join("ultar_health");
    std::fs::write(&health, "probe=ok\nmedia=failed\nbus_master=on\n").unwrap();
    assert_eq!(daemon.recheck(), HEALTH_RETRY);
    assert_eq!(phase(&daemon), DevicePhase::Active);
    assert_eq!(daemon.recheck(), HEALTH_INTERVAL);
    assert_ne!(phase(&daemon), DevicePhase::Active);
}
