//! The updater rests between two runs, and a call, a drive that was put in and the clock wake it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{World, WAIT};
use ultar_bus::messages::update::{Phase, Progress, Status};
use ultar_bus::messages::volumes::{DriveKind, Mounted, VolumesState};
use ultar_svckit::testkit::wait_until;
use ultar_update::bootctl::Slot;
use ultar_update::filectl::FileBootControl;
use ultar_update::manifest::Role;

/// A device with slots in files and a factory system, and the updater's configuration for it.
fn device(world: &World) -> String {
    let roles = [Role::Kernel, Role::System];
    let boot = FileBootControl::create(&world.dir.join("boot"), &roles).unwrap();
    for role in roles {
        let path = boot.image_path(Slot::A, role);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"factory").unwrap();
    }
    std::fs::create_dir_all(world.dir.join("keys")).unwrap();
    let text = format!(
        "device=vm\narch=x86_64\nedition=desktop\nversion=0.7.0\nrollback_index=1\n\
         roles=kernel,system\nboot_dir={}\nstate_dir={}\nkeys_dir={}\n\
         server=http://127.0.0.1:9\nadmin=app.settings\nreserve_mib=1\nhealth_service=none\n",
        world.at("boot"),
        world.at("state/update"),
        world.at("keys"),
    );
    let config = world.at("update.conf");
    std::fs::write(&config, text).unwrap();
    config
}

fn start(world: &mut World) {
    let config = device(world);
    let (bus, run) = (world.socket("system.updated"), world.at("run"));
    world.start(
        "ultar-updated",
        &["--config", &config, "--socket", &bus, "--run-dir", &run],
    );
}

#[test]
fn a_call_and_a_drive_wake_the_updater() {
    let others = ["app.settings", "system.volumed"];
    let mut world = World::new("updated", "system.updated", &others);
    start(&mut world);
    world.memory(world.started(1));
    world.rests(1);
    // the page "Updates" opens
    let page = world.client("app.settings");
    let status = page.call(&Status {}, WAIT).unwrap();
    assert_eq!(status.slot, "a");
    world.started(2);
    world.woken_by("by=app.settings service=update");
    world.rests(2);
    // a stick is put in: is an update on it?
    let stick = Mounted {
        id: "kern:usb0-0".into(),
        name: "usb0-0".into(),
        uri: "file:///media/usb0-0".into(),
        internal: false,
        kind: DriveKind::Usb,
        label: String::new(),
        size_bytes: 1 << 30,
        plugged: true,
        read_only: false,
    };
    let state = VolumesState {
        mounted: vec![stick],
        ..VolumesState::default()
    };
    let drives = world.client("system.volumed");
    drives.publish(&state).unwrap();
    world.started(3);
    world.woken_by("by=system.volumed service=topic:volumes.state");
    world.rests(3);
    // what it said last is still there
    let said = page.subscribe::<Progress>().unwrap();
    assert_eq!(said.recv_timeout(WAIT).unwrap().phase, Phase::Idle);
}

#[test]
fn the_clock_wakes_the_updater() {
    let mut world = World::new("updated", "system.updated", &[]);
    world.clock = "10s";
    start(&mut world);
    let by_clock = || {
        let wakes = world.lines("wake");
        wakes
            .iter()
            .filter(|l| l.contains("by=timer every=10s"))
            .count()
    };
    assert!(
        wait_until(WAIT * 2, || by_clock() >= 2),
        "{:#?}",
        world.journal()
    );
    assert!(world.lines("start").len() >= 2, "{:#?}", world.journal());
    let ends = world.lines("exit");
    assert!(ends.iter().all(|l| l.ends_with(" at rest")), "{ends:#?}");
}
