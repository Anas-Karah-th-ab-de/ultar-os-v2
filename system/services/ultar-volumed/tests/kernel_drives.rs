//! The real `ultar-volumed` under the Ultar kernel (befund N1 of the device test): the kernel
//! mounts every file system it finds below `/media/<disk>-<start>` and has no
//! `sys/block/*/removable`. The partitions of the built-in NVMe disks must come out as
//! built-in disks, a USB stick as a USB drive; one that was there at the start is not
//! "plugged", one that appears while running is.

use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::volumes::{DriveKind, VolumesState};
use ultar_bus::TypedSubscription;
use ultar_svckit::testkit::{Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.volumed"
register = ["volumes"]
publish = ["volumes.state"]
subscribe = ["session.state", "account.users", "settings.changed", "notify.invoked"]
call = ["settings.get", "notify.post", "notify.dismiss", "notify.take_invoked"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]

[[rule]]
identity = "system.shell"
subscribe = ["volumes.state"]
"#;

/// The kernel's mount table as the testing device had it, plus a stick (`usb0-0`).
const AT_START: &str = "ultar / ext4 ro 0 0\n\
ultar /data ext4 ro 0 0\n\
ultar /media/nvme0n1-2048 vfat ro 0 0\n\
ultar /media/nvme0n1-220364800 ntfs (nur lesen) ro 0 0\n\
ultar /media/nvme1n1-2048 vfat ro 0 0\n\
ultar /media/nvme1n1-233676800 ext4 (nur lesen) ro 0 0\n\
ultar /media/usb0-0 vfat ro 0 0\n\
proc /proc proc rw 0 0\n";

/// (id, kind, plugged) of every drive, in order.
fn seen(state: &VolumesState) -> Vec<(String, DriveKind, bool)> {
    state
        .mounted
        .iter()
        .map(|m| (m.id.clone(), m.kind, m.plugged))
        .collect()
}

/// The first state that `ok` accepts.
fn until(
    sub: &TypedSubscription<VolumesState>,
    ok: impl Fn(&VolumesState) -> bool,
) -> VolumesState {
    let end = std::time::Instant::now() + WAIT;
    while std::time::Instant::now() < end {
        if let Ok(state) = sub.recv_timeout(Duration::from_millis(500)) {
            if ok(&state) {
                return state;
            }
        }
    }
    panic!("no such volumes.state");
}

fn write_table(root: &Path, table: &str) {
    std::fs::write(root.join("proc/mounts"), table).unwrap();
}

/// The service on a kernel tree with [`AT_START`]: its root folder and the process.
fn start(world: &World) -> (std::path::PathBuf, Daemon) {
    let (root, media) = (world.subdir("root"), world.subdir("media"));
    std::fs::create_dir_all(root.join("proc")).unwrap();
    std::fs::create_dir_all(root.join("media/usb0-0")).unwrap();
    write_table(&root, AT_START);
    let daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-volumed"),
        "system.volumed",
        &[
            "--root",
            root.to_str().unwrap(),
            "--media",
            media.to_str().unwrap(),
        ],
    );
    (root, daemon)
}

#[test]
fn built_in_disks_are_disks_and_only_a_stick_put_in_later_is_plugged() {
    let world = World::new(
        "volkern",
        POLICY,
        &["system.volumed", "system.sessiond", "system.shell"],
    );
    let (root, mut daemon) = start(&world);
    let shell = world.client("system.shell");
    let sub = shell.subscribe::<VolumesState>().unwrap();
    world
        .client("system.sessiond")
        .publish(&SessionState {
            user: Some("amal".into()),
            signed_in: vec!["amal".into()],
        })
        .unwrap();

    // after the start: four built-in partitions and the stick that was already in
    let state = until(&sub, |s| s.mounted.len() == 5);
    let kern = |name: &str, kind, plugged| (format!("kern:{name}"), kind, plugged);
    assert_eq!(
        seen(&state),
        [
            kern("nvme0n1-2048", DriveKind::Disk, false),
            kern("nvme0n1-220364800", DriveKind::Disk, false),
            kern("nvme1n1-2048", DriveKind::Disk, false),
            kern("nvme1n1-233676800", DriveKind::Disk, false),
            kern("usb0-0", DriveKind::Usb, false),
        ]
    );
    let stick = &state.mounted[4];
    assert!(stick.label.is_empty(), "the kernel names no label");
    assert!(stick.size_bytes > 0, "the stick's size is measured");
    assert_eq!(stick.uri, "file:///media/usb0-0");

    // a stick put in while running: plugged; the others stay as they were
    write_table(
        &root,
        &format!("{AT_START}ultar /media/usb1-2048 vfat ro 0 0\n"),
    );
    let state = until(&sub, |s| s.mounted.len() == 6);
    let removable: Vec<_> = seen(&state)
        .into_iter()
        .filter(|(_, kind, _)| kind.removable())
        .collect();
    assert_eq!(
        removable,
        [
            kern("usb0-0", DriveKind::Usb, false),
            kern("usb1-2048", DriveKind::Usb, true),
        ]
    );
    assert_eq!(daemon.terminate(), Some(0));
}
