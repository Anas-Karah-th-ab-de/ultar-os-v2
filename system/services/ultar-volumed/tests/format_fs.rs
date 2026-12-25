//! exFAT and ext4 as the new file system of a formatted drive (board DisksFormat, OFFEN-PLAN
//! 9.13), checked from the outside: the system's own recogniser (`identify`, as the scan reads
//! a drive), the boot region as the Ultar kernel's exFAT driver checks it
//! (drivers/kernel/exfat `ExFat::open`, its own workspace), and – where the machine has them –
//! `fsck.exfat` and `e2fsck` (no repair, every check) and a real mount by the Linux kernel.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Cursor;
use std::path::Path;
use std::process::Command;
use ultar_bus::messages::volumes::FileSystem;
use ultar_hal_linux::block::{identify, FsKind};
use ultar_volumed::format::{erase_and_format, kept_label};

fn make(size: usize, fs: FileSystem, label: &str) -> Vec<u8> {
    // old content everywhere
    let mut drive = Cursor::new((0..size).map(|i| (i % 251) as u8 | 1).collect::<Vec<u8>>());
    let mut seen = Vec::new();
    erase_and_format(&mut drive, size as u64, label, false, fs, &mut |p| {
        seen.push(p)
    })
    .unwrap();
    assert_eq!(seen.last(), Some(&100), "{fs:?}: the window sees the end");
    drive.into_inner()
}

fn le32(b: &[u8], at: usize) -> u64 {
    u64::from(u32::from_le_bytes(b[at..at + 4].try_into().unwrap()))
}

/// The checks of the Ultar kernel's exFAT driver (`ExFat::open`): signature, zeros, shifts,
/// every part inside the volume, the root folder a cluster of the heap.
fn kernel_driver_opens(b: &[u8]) {
    assert_eq!(&b[3..11], b"EXFAT   ");
    assert_eq!(&b[510..512], &[0x55, 0xAA]);
    assert!(b[11..64].iter().all(|x| *x == 0));
    let (ss, cs) = (u32::from(b[108]), u32::from(b[109]));
    assert!((9..=12).contains(&ss) && cs <= 25 - ss);
    let sector = 1u64 << ss;
    let volume = u64::from_le_bytes(b[72..80].try_into().unwrap()) * sector;
    let (fat_at, fat_bytes) = (le32(b, 80) * sector, le32(b, 84) * sector);
    let heap_at = le32(b, 88) * sector;
    let (clusters, root) = (le32(b, 92), le32(b, 96));
    assert!(fat_at >= sector && fat_at + fat_bytes <= heap_at);
    assert!(heap_at + clusters * (sector << cs) <= volume);
    assert!(fat_bytes / 4 >= clusters + 2 && (2..clusters + 2).contains(&root));
    assert_eq!(volume, b.len() as u64);
}

/// A tool of the machine, when it has it (`None`: the check is skipped and says so).
fn tool(name: &str) -> Option<String> {
    for dir in ["/usr/sbin", "/sbin", "/usr/bin", "/bin"] {
        let p = format!("{dir}/{name}");
        if Path::new(&p).exists() {
            return Some(p);
        }
    }
    eprintln!("note: {name} not on this machine – that check is skipped");
    None
}

fn image(bytes: &[u8], name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("ultar-volumed-{}-{name}", std::process::id()));
    std::fs::write(&p, bytes).unwrap();
    p
}

/// Mounts the image read-write through a loop device (root only), writes and reads a file.
fn mounts(img: &Path, kind: &str) {
    if !rustix::process::geteuid().is_root() || tool("mount").is_none() {
        eprintln!("note: not root – the mount check is skipped");
        return;
    }
    let dir = img.with_extension("mnt");
    std::fs::create_dir_all(&dir).unwrap();
    let ok = Command::new("mount")
        .args(["-t", kind, "-o", "loop"])
        .arg(img)
        .arg(&dir)
        .status()
        .unwrap();
    assert!(ok.success(), "{kind}: the Linux kernel mounts it");
    std::fs::write(dir.join("hallo.txt"), "مرحبا").unwrap();
    let back = std::fs::read_to_string(dir.join("hallo.txt")).unwrap();
    let _ = Command::new("umount").arg(&dir).status();
    let _ = std::fs::remove_dir(&dir);
    assert_eq!(back, "مرحبا");
}

#[test]
fn exfat_passes_the_kernel_checks_fsck_and_mounts() {
    for size in [64usize << 20, 300 << 20] {
        let bytes = make(size, FileSystem::ExFat, "صور الرحلة");
        let (kind, label) = identify(&bytes[..4096]).expect("recognised");
        assert_eq!(kind, FsKind::Exfat);
        let _ = label;
        kernel_driver_opens(&bytes);
        let img = image(&bytes, &format!("exfat-{size}"));
        if let Some(fsck) = tool("fsck.exfat") {
            let out = Command::new(fsck).arg("-n").arg(&img).output().unwrap();
            assert!(
                out.status.success(),
                "fsck.exfat: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        if let Some(read) = tool("exfatlabel") {
            // (another locale prints question marks)
            let mut read = Command::new(read);
            let out = read.env("LC_ALL", "C.UTF-8").arg(&img).output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(said.contains("صور الرحلة"), "exfatlabel: {said}");
        }
        mounts(&img, "exfat");
        let _ = std::fs::remove_file(&img);
    }
}

#[test]
fn ext4_passes_e2fsck_and_mounts() {
    for size in [64usize << 20, 200 << 20] {
        let bytes = make(size, FileSystem::Ext4, "Ultar-Daten");
        let (kind, label) = identify(&bytes[..4096]).expect("recognised");
        assert_eq!((kind, label.as_str()), (FsKind::Ext4, "Ultar-Daten"));
        let img = image(&bytes, &format!("ext4-{size}"));
        if let Some(fsck) = tool("e2fsck") {
            let out = Command::new(fsck).args(["-fn"]).arg(&img).output().unwrap();
            assert!(
                out.status.success(),
                "e2fsck: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        // who formats a drive may write on it: the group of the person's files, and what is
        // made there stays with that group
        if let Some(read) = tool("debugfs") {
            let mut read = Command::new(read);
            let out = read.args(["-R", "stat <2>"]).arg(&img).output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            let said: Vec<&str> = said.split_whitespace().collect();
            let said = said.join(" ");
            for want in ["Mode: 02775", "User: 1000 Group: 836"] {
                assert!(said.contains(want), "{want}: {said}");
            }
        }
        mounts(&img, "ext4");
        let _ = std::fs::remove_file(&img);
    }
}

#[test]
fn the_names_are_cut_where_the_file_system_ends_them() {
    assert_eq!(kept_label(FileSystem::Fat32, "Reise 2026!"), "REISE 2026");
    assert_eq!(
        kept_label(FileSystem::ExFat, "صور الرحلة إلى حلب")
            .chars()
            .count(),
        11
    );
    // ext4 keeps 16 bytes of whole characters: 8 Arabic letters
    assert_eq!(kept_label(FileSystem::Ext4, "صورالرحلةإلىحلب"), "صورالرحل");
    let small = (1usize << 20) * 4;
    let mut d = Cursor::new(vec![0u8; small]);
    assert!(erase_and_format(
        &mut d,
        small as u64,
        "",
        false,
        FileSystem::Ext4,
        &mut |_| {}
    )
    .is_err());
}
