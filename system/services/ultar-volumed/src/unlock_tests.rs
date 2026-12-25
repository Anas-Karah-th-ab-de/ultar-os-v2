//! Unit tests of the encrypted drives of the service (included as `unlock::tests`).

use super::*;
use ultar_bus::messages::volumes::{DriveKind, Format, FormatOutcome, MountOutcome};

/// A kernel tree whose list of encrypted partitions is `list`.
fn service(tag: &str, list: &str) -> (std::path::PathBuf, VolumeService) {
    let root = std::env::temp_dir().join(format!("volumed-crypt-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sys/kernel/ultar")).unwrap();
    std::fs::create_dir_all(root.join("proc")).unwrap();
    std::fs::write(root.join("proc/mounts"), "").unwrap();
    let mut s = VolumeService::new(root.clone(), "/run/ultar/media".into());
    s.user = Some("amal".into());
    lists(&root, list);
    s.see_encrypted();
    (root, s)
}

fn lists(root: &std::path::Path, list: &str) {
    std::fs::write(root.join("sys/kernel/ultar/laufwerke"), list).unwrap();
}

/// What the service sees of the drives in one look, without a bus.
fn look(s: &mut VolumeService) -> Option<String> {
    s.see_encrypted();
    let ids: Vec<String> = s.encrypted_names().map(kern_id).collect();
    s.memory.present.look(ids.into_iter());
    s.just_put_in()
}

const STICK: &str = "usb0-2048 1048576 luks2 zu rw\n";
const DISK: &str = "nvme0n1-4096 2097152 luks1 zu ro\n";

#[test]
fn the_state_names_every_encrypted_drive_of_the_person_in_front() {
    let list = format!("{STICK}{DISK}sd0-8192 4096 luks2 offen rw\n");
    let (root, mut s) = service("state", &list);
    let state = s.state();
    let seen: Vec<_> = (state.encrypted.iter())
        .map(|e| (e.id.as_str(), e.internal, e.kind, e.size_bytes, e.open))
        .collect();
    assert_eq!(
        seen,
        [
            ("kern:usb0-2048", false, DriveKind::Usb, 1 << 20, false),
            ("kern:nvme0n1-4096", true, DriveKind::Disk, 2 << 20, false),
            ("kern:sd0-8192", false, DriveKind::Card, 4096, true),
        ]
    );
    // nobody in front: nothing is listed, nothing is formatted
    s.user = None;
    assert!(s.state().encrypted.is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_drive_put_in_is_asked_for_once_and_a_built_in_one_never() {
    let (root, mut s) = service("offer", STICK);
    // there at the start: it is not asked for by itself
    assert_eq!(look(&mut s), None);
    lists(&root, "");
    assert_eq!(look(&mut s), None);
    // put in while running, together with a partition of another system, and one that was made
    // here on a built-in disk (both can be written or not, neither was put in)
    let made = "nvme0n1-8192 4096 luks2 zu rw\n";
    lists(&root, &format!("{DISK}{made}"));
    assert_eq!(look(&mut s), None);
    lists(&root, &format!("{DISK}{STICK}"));
    assert_eq!(look(&mut s).as_deref(), Some("usb0-2048"));
    // while another password is being asked, or nobody is in front, or drives are not mounted
    // by themselves, it waits
    s.ejected.crypt.asking = Some("kern:usb1-0".into());
    assert_eq!(look(&mut s), None);
    s.ejected.crypt.asking = None;
    s.user = None;
    assert_eq!(look(&mut s), None);
    s.user = Some("amal".into());
    s.settings.automount = false;
    assert_eq!(look(&mut s), None);
    s.settings.automount = true;
    assert_eq!(look(&mut s).as_deref(), Some("usb0-2048"));
    // asked: not a second time, until it was pulled out and put in again
    s.ejected.crypt.offered.insert("usb0-2048".into());
    assert_eq!(look(&mut s), None);
    lists(&root, DISK);
    assert_eq!(look(&mut s), None);
    lists(&root, &format!("{DISK}{STICK}"));
    assert_eq!(look(&mut s).as_deref(), Some("usb0-2048"));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_closed_encrypted_stick_may_be_formatted_a_built_in_one_not() {
    let (root, mut s) = service("format", &format!("{STICK}{DISK}"));
    std::fs::create_dir_all(root.join("dev/ultar/wechsel")).unwrap();
    std::fs::write(root.join("dev/ultar/wechsel/usb0-2048"), "").unwrap();
    std::fs::write(root.join("dev/ultar/wechsel/nvme0n1-4096"), "").unwrap();
    let ready = |s: &mut VolumeService, name: &str| {
        let request = Format {
            id: kern_id(name),
            label: String::new(),
            ..Format::default()
        };
        s.ready_kernel(&request, name)
    };
    // nothing is mounted: nothing to unmount; without a new name it has none (never the kernel's)
    let node = root.join("dev/ultar/wechsel/usb0-2048");
    let taken = ready(&mut s, "usb0-2048");
    assert_eq!(taken, Ok((node, String::new())));
    let fixed = ready(&mut s, "nvme0n1-4096");
    assert_eq!(fixed, Err(FormatOutcome::Fixed));
    // not while the person is typing its password
    s.ejected.crypt.asking = Some("kern:usb0-2048".into());
    assert_eq!(ready(&mut s, "usb0-2048"), Err(FormatOutcome::Busy));
    // no such drive: mounting it again asks for nothing
    assert_eq!(s.mount_kernel("kern:usb7-0"), Some(MountOutcome::Unknown));
    std::fs::remove_dir_all(&root).unwrap();
}
