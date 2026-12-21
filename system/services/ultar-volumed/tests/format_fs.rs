//! exFAT and ext4 as the new file system of a formatted drive (board DisksFormat, OFFEN-PLAN
//! 9.13), checked from the outside: the system's own recogniser (`identify`, as the scan reads
//! a drive), the read-only exFAT driver of the Ultar kernel, and – where the machine has them –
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
    erase_and_format(&mut drive, size as u64, label, false, fs, &mut |p| seen.push(p)).unwrap();
    assert_eq!(seen.last(), Some(&100), "{fs:?}: the window sees the end");
    drive.into_inner()
}

struct Mem<'a>(&'a [u8]);

impl ultar_exfat::Disk for Mem<'_> {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool {
        let at = offset as usize;
        match self.0.get(at..at + buf.len()) {
            Some(src) => {
                buf.copy_from_slice(src);
                true
            }
            None => false,
        }
    }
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
fn exfat_is_read_by_the_ultar_kernel_driver_and_by_linux() {
    for size in [64usize << 20, 300 << 20] {
        let bytes = make(size, FileSystem::ExFat, "صور الرحلة");
        let (kind, label) = identify(&bytes[..4096]).expect("recognised");
        assert_eq!(kind, FsKind::Exfat);
        let _ = label;
        let mut disk = Mem(&bytes);
        let fs = ultar_exfat::ExFat::open(&mut disk).expect("the kernel driver opens it");
        let (entries, label) = fs.list(&mut disk, &fs.root()).unwrap();
        assert!(entries.is_empty(), "an empty root folder");
        assert_eq!(label.as_deref(), Some("صور الرحلة"));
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
        mounts(&img, "ext4");
        let _ = std::fs::remove_file(&img);
    }
}

#[test]
fn the_names_are_cut_where_the_file_system_ends_them() {
    assert_eq!(kept_label(FileSystem::Fat32, "Reise 2026!"), "REISE 2026");
    assert_eq!(
        kept_label(FileSystem::ExFat, "صور الرحلة إلى حلب").chars().count(),
        11
    );
    // ext4 keeps 16 bytes of whole characters: 8 Arabic letters
    assert_eq!(kept_label(FileSystem::Ext4, "صورالرحلةإلىحلب"), "صورالرحل");
    let small = (1usize << 20) * 4;
    let mut d = Cursor::new(vec![0u8; small]);
    assert!(erase_and_format(&mut d, small as u64, "", false, FileSystem::Ext4, &mut |_| {}).is_err());
}
