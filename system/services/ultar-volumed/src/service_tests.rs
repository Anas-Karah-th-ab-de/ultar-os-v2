//! Unit tests of the drive service itself (included as `service::tests`).

use super::*;
use ultar_bus::messages::volumes::DriveKind;

#[test]
fn labels_become_safe_folder_names() {
    assert_eq!(folder("STICK", "sdb1"), "STICK");
    assert_eq!(folder("../../etc", "sdb1"), "etc");
    assert_eq!(folder("", "sdb1"), "sdb1");
    assert_eq!(folder("/ /", "sdc"), "sdc");
    assert_eq!(folder("صور", "sdb1"), "صور");
    assert!(plain("amal") && !plain("../x"));
}

#[test]
fn eject_of_an_unknown_drive() {
    let mut s = VolumeService::new("/nonexistent".into(), "/nonexistent".into());
    assert_eq!(s.eject("sdb1"), EjectOutcome::Unknown);
    assert_eq!(s.state(), VolumesState::default());
}

#[test]
fn usage_measures_the_own_storage_first() {
    let dir = std::env::temp_dir();
    let s = VolumeService::new(dir.clone(), "/nonexistent".into());
    let usage = s.usage();
    assert_eq!(usage.places.len(), 1, "no drives mounted");
    let own = &usage.places[0];
    assert_eq!((own.id.as_str(), own.name.as_str()), (INTERNAL, ""));
    assert!(own.total_bytes > 0 && own.free_bytes <= own.total_bytes);
    assert_eq!(
        space_of(&dir).map(|(total, _)| total),
        Some(own.total_bytes)
    );
    // A place that cannot be measured is left out.
    let gone = VolumeService::new("/nonexistent/ultar".into(), "/nonexistent".into());
    assert!(gone.usage().places.is_empty());
}

#[test]
fn a_built_in_disk_of_another_system_is_listed_as_internal() {
    use ultar_hal_linux::block::{FsKind, Volume};
    let mut s = VolumeService::new("/nonexistent".into(), "/run/ultar/media".into());
    s.user = Some("amal".into());
    for (device, label, fixed) in [("sda3", "home", true), ("sdb1", "STICK", false)] {
        let volume = Volume {
            device: device.into(),
            fs: FsKind::Ext4,
            label: label.into(),
            fixed,
        };
        let mount = Mount {
            target: s.media.join("amal").join(folder(label, device)),
            volume,
            owner: "amal".into(),
        };
        s.mounts.insert(device.into(), mount);
    }
    let state = s.state();
    let seen: Vec<_> = state
        .mounted
        .iter()
        .map(|m| (m.id.as_str(), m.uri.as_str(), m.internal, m.kind))
        .collect();
    assert_eq!(
        seen,
        [
            (
                "sda3",
                "file:///run/ultar/media/amal/home",
                true,
                DriveKind::Disk
            ),
            (
                "sdb1",
                "file:///run/ultar/media/amal/STICK",
                false,
                DriveKind::Usb
            )
        ]
    );
    // another person's drives are not theirs to see
    s.user = Some("omar".into());
    assert!(s.state().mounted.is_empty());
}

#[test]
fn the_kernels_own_mounts_are_listed_as_read_only_disks() {
    let root = std::env::temp_dir().join(format!("volumed-kern-{}", std::process::id()));
    std::fs::create_dir_all(root.join("proc")).unwrap();
    let table = "ultar / ext4 ro 0 0\nultar /media/nvme0-2048 ntfs (nur lesen) ro 0 0\n";
    std::fs::write(root.join("proc/mounts"), table).unwrap();
    let mut s = VolumeService::new(root.clone(), "/run/ultar/media".into());
    assert!(
        s.state().mounted.is_empty(),
        "nobody in front: nothing is shown"
    );
    s.user = Some("amal".into());
    let state = s.state();
    let seen: Vec<_> = state
        .mounted
        .iter()
        .map(|m| (m.id.as_str(), m.name.as_str(), m.uri.as_str(), m.internal))
        .collect();
    assert_eq!(
        seen,
        [(
            "kern:nvme0-2048",
            "nvme0-2048",
            "file:///media/nvme0-2048",
            true
        )]
    );
    // a built-in NVMe partition is a disk, not something to pull out; before the first
    // look nothing counts as put in while running
    let disk = &state.mounted[0];
    assert_eq!((disk.kind, disk.plugged), (DriveKind::Disk, false));
    assert!(disk.label.is_empty());
    // such a disk is neither ejected nor formatted by this service
    assert_eq!(s.eject("kern:nvme0-2048"), EjectOutcome::Unknown);
    std::fs::remove_dir_all(&root).unwrap();
}

/// OFFEN-PLAN 9.9d: a stick the Ultar kernel mounted writable is the person's drive (not
/// internal, a USB drive also behind a driver process); counter-check: a read-only disk of
/// another system stays internal.
#[test]
fn the_kernels_writable_sticks_are_removable_drives() {
    let root = std::env::temp_dir().join(format!("volumed-kern-rw-{}", std::process::id()));
    std::fs::create_dir_all(root.join("proc")).unwrap();
    let table = "ultar / ext4 ro 0 0\nultar /media/usb0-0 vfat rw 0 0\nultar /media/treiberprozess-3-0 exfat rw 0 0\nultar /media/nvme0-2048 ntfs ro 0 0\n";
    std::fs::write(root.join("proc/mounts"), table).unwrap();
    let mut s = VolumeService::new(root.clone(), "/run/ultar/media".into());
    s.user = Some("amal".into());
    let state = s.state();
    let seen: Vec<_> = state
        .mounted
        .iter()
        .map(|m| (m.id.as_str(), m.internal, m.kind))
        .collect();
    assert_eq!(
        seen,
        [
            ("kern:nvme0-2048", true, DriveKind::Disk),
            ("kern:treiberprozess-3-0", false, DriveKind::Usb),
            ("kern:usb0-0", false, DriveKind::Usb),
        ]
    );
    // the kernel tells their labels: the name a person gave a stick when it was formatted
    let named = |s: &VolumeService| -> Vec<(String, String)> {
        let state = s.state();
        let mounted = state.mounted.into_iter();
        mounted.map(|m| (m.name, m.label)).collect()
    };
    let bare = |name: &str| (name.to_owned(), String::new());
    let folders = ["nvme0-2048", "treiberprozess-3-0", "usb0-0"].map(bare);
    assert_eq!(named(&s), folders, "a kernel that does not say so");
    std::fs::create_dir_all(root.join("proc/ultar")).unwrap();
    let labels = "usb0-0\tصور الرحلة\ntreiberprozess-3-0\t\nnvme0-2048\tWindows\n";
    std::fs::write(root.join("proc/ultar/laufwerke"), labels).unwrap();
    let twice = |name: &str| (name.to_owned(), name.to_owned());
    let shown = [
        twice("Windows"),
        bare("treiberprozess-3-0"),
        twice("صور الرحلة"),
    ];
    assert_eq!(named(&s), shown);
    std::fs::remove_dir_all(&root).unwrap();
}
