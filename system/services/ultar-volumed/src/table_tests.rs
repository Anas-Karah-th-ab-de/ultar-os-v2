//! Tests of the partition table (included as `table::tests`); where the machine has `sgdisk`, it is
//! the judge of what was written.

use super::*;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;

const MIB: u64 = 2048;

fn image(name: &str, size: u64) -> (PathBuf, File) {
    let path = std::env::temp_dir().join(format!("volumed-table-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    File::create(&path).unwrap().set_len(size).unwrap();
    let file = File::options().read(true).write(true).open(&path);
    let file = file.unwrap();
    (path, file)
}

fn sgdisk(args: &[&str], image: &Path) -> Option<String> {
    let out = Command::new("sgdisk").args(args).arg(image).output();
    let Ok(out) = out else {
        eprintln!("note: sgdisk not on this machine – that check is skipped");
        return None;
    };
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "sgdisk {args:?}: {said}");
    Some(said)
}

fn verified(image: &Path) {
    if let Some(said) = sgdisk(&["-v"], image) {
        assert!(said.contains("No problems found"), "{said}");
    }
}

/// Makes a partition; its own GUID follows from its place.
fn make(t: &mut Gpt, place: (u64, u64), name: &str) {
    let unique = [t.parts().len() as u8 + 1; 16];
    t.create(place, LINUX_FILES, unique, name).unwrap();
}

fn gpt(file: &File, sector: u64) -> Gpt {
    let sectors = file.metadata().unwrap().len() / sector;
    match read(file, sector, sectors, None) {
        Table::Gpt(gpt) => gpt,
        other => panic!("{other:?}"),
    }
}

fn names(gpt: &Gpt) -> Vec<(u64, u64, String)> {
    let all = gpt.parts().into_iter();
    all.map(|p| (p.first, p.sectors, p.name)).collect()
}

#[test]
fn guids_are_written_as_the_standard_says() {
    let efi = [
        0x28, 0x73, 0x2A, 0xC1, 0x1F, 0xF8, 0xD2, 0x11, 0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9,
        0x3B,
    ];
    assert_eq!(EFI, efi);
    assert_eq!(EFI, ultar_slots::install::TYPE_ESP);
    assert_eq!(LINUX_FILES, ultar_slots::install::TYPE_LINUX);
}

#[test]
fn partitions_are_made_named_grown_and_deleted() {
    let (path, mut file) = image("leben", 256 << 20);
    let mut t = Gpt::new(512, 256 * MIB, [7; 16]);
    assert_eq!(t.free(), [(MIB, 254 * MIB)]);
    apply(&mut file, &t.steps(true)).unwrap();
    verified(&path);
    make(&mut t, (MIB, 64 * MIB), "Fotos");
    make(&mut t, (100 * MIB, 64 * MIB), "صور الرحلة");
    apply(&mut file, &t.steps(false)).unwrap();
    verified(&path);
    let mut t = gpt(&file, 512);
    let two = [
        (MIB, 64 * MIB, "Fotos".into()),
        (100 * MIB, 64 * MIB, "صور الرحلة".into()),
    ];
    assert_eq!(names(&t), two);
    assert_eq!(t.free(), [(65 * MIB, 35 * MIB), (164 * MIB, 91 * MIB)]);
    // enlarged into the room behind it, and no further
    assert_eq!(t.grows_to(MIB), Some(99 * MIB));
    assert_eq!(t.grow(MIB, 100 * MIB), Err(TableError::Place));
    assert_eq!(
        t.grow(MIB, 64 * MIB),
        Err(TableError::Place),
        "not smaller, not the same"
    );
    t.grow(MIB, 99 * MIB).unwrap();
    assert_eq!(t.grows_to(MIB), None, "full");
    t.rename(100 * MIB, "Reise").unwrap();
    t.delete(MIB).unwrap();
    apply(&mut file, &t.steps(false)).unwrap();
    verified(&path);
    let t = gpt(&file, 512);
    assert_eq!(names(&t), [(100 * MIB, 64 * MIB, "Reise".into())]);
    if let Some(said) = sgdisk(&["-i", "2"], &path) {
        assert!(said.contains("Partition name: 'Reise'"), "{said}");
        assert!(said.to_uppercase().contains("02020202-0202-0202"), "{said}");
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn what_does_not_fit_is_refused_and_changes_nothing() {
    let mut t = Gpt::new(512, 256 * MIB, [7; 16]);
    make(&mut t, (10 * MIB, 20 * MIB), "a");
    let before = t.clone();
    let mut try_to = |place, name: &str| t.create(place, LINUX_FILES, [2; 16], name);
    for place in [
        (0, 5 * MIB),
        (MIB + 1, MIB),
        (MIB, MIB + 8),
        (MIB, 0),
        (5 * MIB, 10 * MIB),
        (12 * MIB, MIB),
        (250 * MIB, 10 * MIB),
        (u64::MAX / MIB * MIB, MIB),
    ] {
        assert_eq!(try_to(place, "b"), Err(TableError::Place), "{place:?}");
    }
    assert_eq!(try_to((MIB, MIB), &"x".repeat(37)), Err(TableError::Entry));
    assert_eq!(try_to((MIB, MIB), "a\u{7}b"), Err(TableError::Entry));
    assert_eq!(t.delete(MIB), Err(TableError::Unknown));
    assert_eq!(t.rename(11 * MIB, "b"), Err(TableError::Unknown));
    assert_eq!(t.grow(11 * MIB, 30 * MIB), Err(TableError::Unknown));
    assert_eq!(t, before);
}

#[test]
fn what_another_tool_wrote_keeps_every_byte_that_is_not_changed() {
    let (path, mut file) = image("fremd", 256 << 20);
    let made = [
        "-n",
        "1:2048:+100M",
        "-t",
        "1:EF00",
        "-c",
        "1:EFI System Partition",
        "-A",
        "1:set:2",
        "-n",
        "2:0:+16M",
        "-t",
        "2:0C01",
        "-n",
        "3:0:+50M",
        "-t",
        "3:0700",
        "-c",
        "3:Basic data partition",
        "-n",
        "5:0:+20M",
        "-t",
        "5:2700",
    ];
    if sgdisk(&made, &path).is_none() {
        return;
    }
    let mut t = gpt(&file, 512);
    let roles: Vec<_> = t.parts().iter().map(|p| p.role).collect();
    let windows = PartRole::Windows;
    assert_eq!(roles, [PartRole::Boot, windows, PartRole::Files, windows]);
    let third = t.parts()[2].first;
    t.rename(third, "Daten").unwrap();
    apply(&mut file, &t.steps(false)).unwrap();
    verified(&path);
    let said = sgdisk(&["-i", "1"], &path).unwrap();
    assert!(said.contains("EFI System Partition"), "{said}");
    assert!(said.contains("Attribute flags: 0000000000000004"), "{said}");
    assert!(sgdisk(&["-i", "3"], &path).unwrap().contains("'Daten'"));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn one_whole_copy_is_enough_and_none_is_damaged() {
    let (path, mut file) = image("kopie", 64 << 20);
    let sectors = 64 * MIB;
    let mut t = Gpt::new(512, sectors, [7; 16]);
    make(&mut t, (MIB, 20 * MIB), "a");
    apply(&mut file, &t.steps(true)).unwrap();
    // the primary entries are torn: the backup names the same
    Disk::write(&mut file, 2 * 512, &[0xFF; 512]).unwrap();
    let healed = gpt(&file, 512);
    assert_eq!(names(&healed), names(&t));
    apply(&mut file, &healed.steps(false)).unwrap();
    verified(&path);
    // both torn
    Disk::write(&mut file, 2 * 512, &[0xFF; 512]).unwrap();
    Disk::write(&mut file, (sectors - 1) * 512, &[0; 512]).unwrap();
    let table = read(&file, 512, sectors, None);
    assert!(matches!(table, Table::Damaged), "{table:?}");
    // the system's own disk shows only its first sectors: there the primary copy counts alone
    apply(&mut file, &t.steps(true)).unwrap();
    let shown = read(&file, 512, sectors, Some(64));
    assert_eq!(shown.parts(), t.parts());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_table_from_a_smaller_disk_moves_its_backup_to_the_end() {
    let (path, mut file) = image("groesser", 64 << 20);
    let mut t = Gpt::new(512, 64 * MIB, [7; 16]);
    make(&mut t, (MIB, 62 * MIB), "a");
    apply(&mut file, &t.steps(true)).unwrap();
    file.set_len(256 << 20).unwrap();
    let mut t = gpt(&file, 512);
    assert_eq!(t.grows_to(MIB), Some(254 * MIB));
    t.grow(MIB, 254 * MIB).unwrap();
    apply(&mut file, &t.steps(false)).unwrap();
    verified(&path);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn disks_with_sectors_of_4096_bytes() {
    let (path, mut file) = image("4kn", 256 << 20);
    let sectors = (256 << 20) / 4096;
    let mut t = Gpt::new(4096, sectors, [7; 16]);
    assert_eq!(t.free(), [(256, 254 * 256)]);
    make(&mut t, (256, 100 * 256), "a");
    apply(&mut file, &t.steps(true)).unwrap();
    let t = gpt(&file, 4096);
    assert_eq!(names(&t), [(256, 100 * 256, "a".into())]);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn an_mbr_and_a_bare_file_system_are_told_apart() {
    let (path, mut file) = image("mbr", 64 << 20);
    let sectors = 64 * MIB;
    assert!(matches!(read(&file, 512, sectors, None), Table::None));
    let mut head = [0u8; 512];
    head[510..].copy_from_slice(&[0x55, 0xAA]);
    let mut entry = |i: usize, kind: u8, first: u32, n: u32| {
        let e = &mut head[446 + i * 16..462 + i * 16];
        e[4] = kind;
        e[8..12].copy_from_slice(&first.to_le_bytes());
        e[12..16].copy_from_slice(&n.to_le_bytes());
    };
    entry(0, 0x0C, 20480, 40960);
    entry(1, 0xEF, 2048, 4096);
    entry(2, 0x05, 70000, 100);
    Disk::write(&mut file, 0, &head).unwrap();
    let Table::Mbr(parts) = read(&file, 512, sectors, None) else {
        panic!("an MBR table");
    };
    let seen: Vec<_> = parts.iter().map(|p| (p.first, p.role)).collect();
    assert_eq!(seen, [(2048, PartRole::Boot), (20480, PartRole::Files)]);
    // the boot sector of a FAT without partitions ends with the same signature
    let mut fat = [0x90u8; 512];
    fat[510..].copy_from_slice(&[0x55, 0xAA]);
    Disk::write(&mut file, 0, &fat).unwrap();
    assert!(matches!(read(&file, 512, sectors, None), Table::None));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn the_parts_of_an_ultar_stick_are_nobodys_files() {
    let part = |name: &str, medium| role(&LINUX_FILES, name, medium);
    for name in [
        "ULTAR-INSTALL",
        "ULTAR-EFI",
        "ultar-kernel",
        "ultar-compat",
        "ULTAR-BOOTCTL",
    ] {
        assert_eq!(part(name, false), PartRole::Ultar, "{name}");
    }
    assert_eq!(part("ultar-system-a", false), PartRole::Ultar);
    // the data of an installation medium is a part of it, that of another installation is
    // somebody's
    assert_eq!(part("ultar-data", true), PartRole::Ultar);
    assert_eq!(part("ultar-data", false), PartRole::Files);
    assert_eq!(part("ULTAR-PRUEF", true), PartRole::Files);
    assert_eq!(role(&EFI, "EFI System Partition", false), PartRole::Boot);
}
