//! The real `ultar-volumed` with a real drive: an ext4 file system on a loop device stands in
//! for a USB stick (`sdz1`). It is mounted for the person in front, ejected, listed as ejected
//! (and not mounted again by the next scan), mounted again at the same place with its files,
//! and forgotten once it is pulled out. Needs root (mount, loop devices): `#[ignore]`, run with
//! `cargo test --locked -p ultar-volumed --test remount -- --ignored` as root.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use ultar_bus::messages::account_local::{LocalUser, LocalUsers, PictureInfo, UserKind};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::volumes::{
    DriveKind, Eject, EjectOutcome, Ejected, Mount, MountOutcome, VolumesState,
};
use ultar_bus::{Client, TypedSubscription};
use ultar_svckit::testkit::{is_root, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.volumed"
register = ["volumes"]
publish = ["volumes.state"]
subscribe = ["session.state", "account.users", "settings.changed", "notify.invoked"]
call = ["settings.get", "notify.post", "notify.dismiss", "notify.take_invoked"]

[[rule]]
identity = "system.stand_in"
publish = ["session.state", "account.users"]

[[rule]]
identity = "app.disks"
call = ["volumes.eject", "volumes.mount"]
subscribe = ["volumes.state"]
"#;

/// A loop device with a fresh ext4 file system labelled `STICK`; detached (after unmounting
/// whatever is still mounted from it) when dropped, also after a failed assertion.
struct Stick {
    loop_dev: String,
    media: PathBuf,
}

impl Stick {
    fn new(dir: &Path, media: &Path) -> Option<Stick> {
        let image = dir.join("stick.img");
        std::fs::File::create(&image).ok()?.set_len(8 << 20).ok()?;
        let made = Command::new("mkfs.ext4")
            .args(["-q", "-L", "STICK"])
            .arg(&image)
            .status()
            .ok()?;
        if !made.success() {
            return None;
        }
        let out = Command::new("losetup")
            .args(["--find", "--show"])
            .arg(&image)
            .output()
            .ok()?;
        let loop_dev = String::from_utf8(out.stdout).ok()?.trim().to_owned();
        (out.status.success() && !loop_dev.is_empty()).then(|| Stick {
            loop_dev,
            media: media.to_owned(),
        })
    }
}

impl Drop for Stick {
    fn drop(&mut self) {
        let target = self.media.join("amal/STICK");
        let _ = Command::new("umount")
            .arg("-l")
            .arg(&target)
            .stderr(std::process::Stdio::null())
            .status();
        let _ = Command::new("losetup")
            .args(["-d", &self.loop_dev])
            .status();
    }
}

/// The kernel tree: a removable disk `sdz` with the partition `sdz1`, which is the loop device.
fn put_in(root: &Path, stick: &Stick) {
    std::fs::create_dir_all(root.join("sys/block/sdz/sdz1")).unwrap();
    std::fs::write(root.join("sys/block/sdz/removable"), "1").unwrap();
    std::fs::write(root.join("sys/block/sdz/sdz1/partition"), "1").unwrap();
    std::fs::create_dir_all(root.join("dev")).unwrap();
    std::os::unix::fs::symlink(&stick.loop_dev, root.join("dev/sdz1")).unwrap();
}

/// The person in front: `amal`, with root's kernel id (the test runs as root).
fn sign_in(stand_in: &Client) {
    stand_in
        .publish(&SessionState {
            user: Some("amal".into()),
            signed_in: vec!["amal".into()],
        })
        .unwrap();
    stand_in
        .publish(&LocalUsers {
            users: vec![LocalUser {
                name: "amal".into(),
                uid: 0,
                display_name: "Amal".into(),
                kind: UserKind::Standard,
                picture: PictureInfo::Initials,
                auto_login: false,
                current: true,
                can_sign_in: true,
            }],
            credentials_available: true,
            auto_login_possible: false,
        })
        .unwrap();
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

fn mounted(path: &Path) -> bool {
    let table = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let path = path.to_string_lossy();
    table.lines().any(|l| l.split(' ').nth(1) == Some(&*path))
}

/// The stick as the service lists it once ejected.
fn stick_ejected() -> Ejected {
    Ejected {
        id: "sdz1".into(),
        name: "STICK".into(),
        kind: DriveKind::Usb,
        label: "STICK".into(),
        ..Ejected::default()
    }
}

/// Ejected: listed as ejected, the folder is gone, and the next scans leave it so.
fn eject(disks: &Client, sub: &TypedSubscription<VolumesState>, target: &Path) {
    let outcome = disks
        .call(&Eject { id: "sdz1".into() }, WAIT)
        .unwrap()
        .outcome;
    assert_eq!(outcome, EjectOutcome::Done);
    let state = until(sub, |s| s.mounted.is_empty());
    assert_eq!(state.ejected, [stick_ejected()]);
    std::thread::sleep(Duration::from_secs(5));
    assert!(!mounted(target) && !target.exists(), "a scan mounted it");
}

/// Mounted again: at the same place, with its files, and no longer in the ejected list; a
/// mounted drive is not mounted a second time.
fn mount_again(disks: &Client, sub: &TypedSubscription<VolumesState>, target: &Path) {
    let mount = Mount { id: "sdz1".into() };
    let outcome = disks.call(&mount, WAIT).unwrap().outcome;
    assert_eq!(outcome, MountOutcome::Done);
    let state = until(sub, |s| s.ejected.is_empty());
    assert_eq!(state.mounted.len(), 1);
    assert_eq!(state.mounted[0].uri, format!("file://{}", target.display()));
    assert!(mounted(target));
    assert_eq!(
        std::fs::read_to_string(target.join("note.txt")).unwrap(),
        "مرحبا"
    );
    let outcome = disks.call(&mount, WAIT).unwrap().outcome;
    assert_eq!(outcome, MountOutcome::Unknown);
}

#[test]
#[ignore = "needs root, mount and loop devices"]
fn an_ejected_drive_is_mounted_again_at_the_same_place_with_its_files() {
    if !is_root() {
        eprintln!("skipped: not root");
        return;
    }
    let world = World::new(
        "volremount",
        POLICY,
        &["system.volumed", "system.stand_in", "app.disks"],
    );
    let (root, media, work) = (
        world.subdir("root"),
        world.subdir("media"),
        world.subdir("work"),
    );
    let Some(stick) = Stick::new(&work, &media) else {
        eprintln!("skipped: no loop device or mkfs.ext4");
        return;
    };
    put_in(&root, &stick);
    let (root_arg, media_arg) = (root.to_str().unwrap(), media.to_str().unwrap());
    let mut daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-volumed"),
        "system.volumed",
        &["--root", root_arg, "--media", media_arg],
    );
    let disks = world.client("app.disks");
    let sub = disks.subscribe::<VolumesState>().unwrap();
    sign_in(&world.client("system.stand_in"));
    // put in: mounted for the person in front
    let state = until(&sub, |s| s.mounted.iter().any(|m| m.id == "sdz1"));
    let target = media.join("amal/STICK");
    assert_eq!(state.mounted[0].uri, format!("file://{}", target.display()));
    assert!(state.ejected.is_empty() && mounted(&target));
    std::fs::write(target.join("note.txt"), "مرحبا").unwrap();
    eject(&disks, &sub, &target);
    mount_again(&disks, &sub, &target);
    // ejected and pulled out: forgotten, nothing to mount
    eject(&disks, &sub, &target);
    std::fs::remove_dir_all(root.join("sys/block/sdz")).unwrap();
    until(&sub, |s| s.ejected.is_empty() && s.mounted.is_empty());
    let reply = disks.call(&Mount { id: "sdz1".into() }, WAIT).unwrap();
    assert_eq!(reply.outcome, MountOutcome::Unknown);
    assert_eq!(daemon.terminate(), Some(0));
    drop(stick);
}
