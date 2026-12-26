//! Unit tests of the encrypted drives of the service (included as `unlock::tests`).

use super::*;
use crate::crypt::label_in;
use crate::format::{erase_and_format, kept_label};
use std::io::Cursor;
use std::os::unix::fs::FileExt;
use ultar_bus::messages::volumes::{DriveKind, FileSystem, Format, FormatOutcome, MountOutcome};
use ultar_luks::Sectors;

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

/// The label lies encrypted on the drive: it is read with the volume's key, wherever its data
/// begins and however large its encryption blocks are; another key reads nothing.
#[test]
fn the_label_is_read_with_the_key_of_the_drive() {
    let root = std::env::temp_dir().join(format!("volumed-crypt-label-{}", std::process::id()));
    let node = |bytes: &[u8], offset: u64| {
        let mut how = std::fs::File::options();
        how.read(true).write(true).create(true).truncate(true);
        let file = how.open(&root).unwrap();
        file.write_all_at(bytes, offset).unwrap();
        file
    };
    let key: Vec<u8> = (0..64).collect();
    let size = 16u64 << 20;
    for (fs, wanted) in [
        (FileSystem::Fat32, "Reise"),
        (FileSystem::ExFat, "صور الرحلة"),
        (FileSystem::Ext4, "Reise حلب"),
    ] {
        let mut plain = Cursor::new(vec![0; size as usize]);
        erase_and_format(&mut plain, size, wanted, false, fs, &mut |_| {}).unwrap();
        // (LUKS2 as this system and `cryptsetup` make it, LUKS1 with a short key)
        for (offset, block, key) in [
            (16 << 20, 512, &key[..]),
            (16 << 20, 4096, &key[..]),
            (2 << 20, 512, &key[..32]),
        ] {
            let mut bytes = plain.get_ref().clone();
            let sectors = Sectors::of(key).unwrap();
            sectors.encrypt_blocks(0, u64::from(block), &mut bytes);
            let node = node(&bytes, offset);
            let label = label_in(&node, (offset, block), key);
            assert_eq!(label, kept_label(fs, wanted), "{fs:?} {offset} {block}");
            assert_eq!(label_in(&node, (offset, block), &[7; 64]), "");
            // pulled out while it was read
            node.set_len(offset + 1024).unwrap();
            assert_eq!(label_in(&node, (offset, block), key), "");
        }
    }
    std::fs::remove_file(&root).unwrap();
}

#[test]
fn an_open_encrypted_drive_has_its_label_until_it_is_gone() {
    let open = "usb0-2048 1048576 luks2 offen rw\n";
    let (root, mut s) = service("offen", open);
    let mount = "ultar /media/usb0-2048 ext4 rw 0 0\n";
    std::fs::write(root.join("proc/mounts"), mount).unwrap();
    let label = |s: &VolumeService| s.state().mounted[0].label.clone();
    // the kernel shows nobody what is in it
    assert_eq!(label(&s), "");
    s.opened("usb0-2048".into(), "Reise".into());
    s.see_encrypted();
    assert_eq!(label(&s), "Reise");
    // another stick at the same place, before anyone typed its password or named it
    lists(&root, "");
    s.see_encrypted();
    lists(&root, open);
    s.see_encrypted();
    assert_eq!(label(&s), "");
    std::fs::remove_dir_all(&root).unwrap();
}
