//! Unit tests of the kernel's places (included as `places::tests`): the testing device G1 as it
//! was on 24.12.2026 – Ubuntu on the built-in disk, the system on a stick with seven partitions.

use super::*;
use crate::table::{apply, Gpt, BASIC_DATA, LINUX_FILES};
use std::path::{Path, PathBuf};
use ultar_bus::messages::volumes::{EjectOutcome, FileSystem, Format, FormatOutcome};
use ultar_slots::install::TYPE_ESP;

const MIB: u64 = 2048;

/// An empty disk image with a GPT of these partitions: first and size in MiB, type, name.
fn disk(at: &Path, mib: u64, parts: &[(u64, u64, [u8; 16], &str)]) {
    let file = File::create_new(at).unwrap();
    file.set_len(mib << 20).unwrap();
    let mut table = Gpt::new(512, mib * MIB, [9; 16]);
    for (i, (first, size, kind, name)) in parts.iter().enumerate() {
        let place = (first * MIB, size * MIB);
        let made = table.create(place, *kind, [i as u8 + 1; 16], name);
        made.unwrap();
    }
    let mut file = File::options().read(true).write(true).open(at).unwrap();
    apply(&mut file, &table.steps(true)).unwrap();
}

/// The first bytes of a FAT32 or ext4 file system with a label.
fn files(at: &Path, ext4: bool, label: &str) {
    let mut b = vec![0u8; 4096];
    if ext4 {
        b[1080..1082].copy_from_slice(&[0x53, 0xEF]);
        b[1144..1144 + label.len()].copy_from_slice(label.as_bytes());
    } else {
        b[510..512].copy_from_slice(&[0x55, 0xAA]);
        b[82..87].copy_from_slice(b"FAT32");
        let padded = format!("{label:<11}");
        b[71..82].copy_from_slice(padded.as_bytes());
    }
    std::fs::write(at, b).unwrap();
}

/// Place, whether it is mounted writable, disk.
const PLACES: [(&str, bool, &str); 8] = [
    ("nvme0n1-2048", false, "nvme0n1"),
    ("nvme0n1-411648", false, "nvme0n1"),
    ("ubuntu-vg-ubuntu-lv", false, "nvme0n1"),
    ("usb0-2048", true, "usb0"),
    ("usb0-204800", true, "usb0"),
    ("usb0-409600", true, "usb0"),
    ("usb1-2048", true, "usb1"),
    ("sd0-8192", false, "sd0"),
];

fn g1(tag: &str) -> (PathBuf, VolumeService) {
    let root = std::env::temp_dir().join(format!("volumed-g1-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in [
        "proc",
        "sys/kernel/ultar",
        "dev/ultar/platte",
        "dev/ultar/wechsel",
    ] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    let node = |disk: &str| root.join("dev/ultar/platte").join(disk);
    let built_in = [
        (1, 100, TYPE_ESP, "EFI System Partition"),
        (201, 200, LINUX_FILES, ""),
    ];
    disk(&node("nvme0n1"), 1024, &built_in);
    let stick = [
        (1, 60, TYPE_ESP, "ULTAR-EFI"),
        (100, 60, BASIC_DATA, "ULTAR-INSTALL"),
        (200, 300, LINUX_FILES, "ULTAR-PRUEF"),
    ];
    disk(&node("usb0"), 1024, &stick);
    let mut list = String::from(
        "platte nvme0n1 1073741824 512 fest frei\nplatte usb0 1073741824 512 wechsel system\n\
         platte usb1 31914983424 512 wechsel frei\nplatte sd0 31914983424 512 wechsel frei\n",
    );
    let mut mounts = String::from("ultar / ext4 ro 0 0\n");
    for (place, writable, disk) in PLACES {
        let mode = if writable { "rw" } else { "ro" };
        mounts += &format!("ultar /media/{place} vfat {mode} 0 0\n");
        list += &format!("ort {place} {disk}\n");
    }
    std::fs::write(root.join("proc/mounts"), mounts).unwrap();
    std::fs::write(root.join("sys/kernel/ultar/platten"), list).unwrap();
    let place = |name: &str| root.join("dev/ultar/wechsel").join(name);
    files(&place("usb0-409600"), true, "ULTAR-PRUEF");
    files(&place("usb1-2048"), false, "NO NAME");
    files(&place("sd0-8192"), false, "KAMERA");
    let mut s = VolumeService::new(root.clone(), "/run/ultar/media".into());
    s.user = Some("amal".into());
    let names = s.drives.kernel_mounts();
    s.memory.places.look(&s.drives, &names);
    (root, s)
}

/// Befunde 1 and 2: the start partition of the built-in disk was a "USB drive" with "Eject"; it and
/// the parts of an Ultar stick are nothing a person sees. Of the stick with one data partition
/// exactly one entry is left.
#[test]
fn the_kind_is_the_disks_and_start_partitions_are_nobodys_drive() {
    let (root, s) = g1("arten");
    let state = s.state();
    let shown = |list: &[Mounted]| -> Vec<(String, DriveKind, bool, bool, String)> {
        let each = list.iter().map(|m| {
            let label = m.label.clone();
            (m.name.clone(), m.kind, m.internal, m.read_only, label)
        });
        each.collect()
    };
    let (usb, card, built_in) = (DriveKind::Usb, DriveKind::Card, DriveKind::Disk);
    let is = |name: &str, kind, internal, read_only, label: &str| {
        (name.to_owned(), kind, internal, read_only, label.to_owned())
    };
    assert_eq!(
        shown(&state.mounted),
        [
            is("nvme0n1-411648", built_in, true, true, ""),
            is("sd0-8192", card, false, true, "KAMERA"),
            is("ubuntu-vg-ubuntu-lv", built_in, true, true, ""),
            // on the stick the system runs from: a USB drive that stays
            is("usb0-409600", usb, true, false, "ULTAR-PRUEF"),
            is("usb1-2048", usb, false, false, ""),
        ]
    );
    assert_eq!(
        shown(&state.boot),
        [
            is("nvme0n1-2048", built_in, true, true, ""),
            is("usb0-2048", usb, true, false, ""),
            is("usb0-204800", usb, true, false, ""),
        ]
    );
    std::fs::remove_dir_all(&root).unwrap();
}

/// Whoever asks: a start partition and the stick the system runs from are neither ejected nor
/// formatted – and the message names no reason to believe otherwise.
#[test]
fn what_stays_in_the_computer_is_neither_ejected_nor_formatted() {
    let (root, mut s) = g1("bleibt");
    for name in ["nvme0n1-2048", "usb0-2048", "usb0-409600", "nvme0n1-411648"] {
        let id = kern_id(name);
        assert_eq!(s.eject_kernel(&id), Some(EjectOutcome::Unknown), "{name}");
        let request = Format {
            id,
            fs: FileSystem::ExFat,
            ..Format::default()
        };
        let taken = s.ready_kernel(&request, name);
        let refused = matches!(taken, Err(FormatOutcome::Fixed | FormatOutcome::Unknown));
        assert!(refused, "{name}: {taken:?}");
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// Facts are read when a place appears and forgotten with it: another stick with the same name is
/// looked at anew.
#[test]
fn a_place_is_looked_at_when_it_appears() {
    let (root, mut s) = g1("neu");
    let label = |s: &VolumeService| {
        let state = s.state();
        let found = state.mounted.into_iter().find(|m| m.name == "usb1-2048");
        found.map(|m| m.label)
    };
    assert_eq!(label(&s).as_deref(), Some(""));
    let node = root.join("dev/ultar/wechsel/usb1-2048");
    files(&node, false, "URLAUB");
    let names = s.drives.kernel_mounts();
    s.memory.places.look(&s.drives, &names);
    assert_eq!(
        label(&s).as_deref(),
        Some(""),
        "the same one is not read again"
    );
    let mut without = names.clone();
    without.retain(|n| n != "usb1-2048");
    s.memory.places.look(&s.drives, &without);
    s.memory.places.look(&s.drives, &names);
    assert_eq!(label(&s).as_deref(), Some("URLAUB"));
    // formatted by this service, so quickly that nobody saw it gone: its new name
    files(&node, true, "neustick");
    s.learn_places_anew();
    s.memory.places.look(&s.drives, &names);
    assert_eq!(label(&s).as_deref(), Some("neustick"));
    std::fs::remove_dir_all(&root).unwrap();
}
