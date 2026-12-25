//! `/proc/ultar/laufwerke`: the names the drives below `/media` carry – one line per place, the place's name, a tab,
//! the label of its file system. The drive service shows a stick by it: the name the person chose when it was
//! formatted (OFFEN-PLAN 9.9d). A label is read from the drive once after it was mounted, when somebody asks.

use super::{fs_exfat, fs_late, fs_ntfs, rd, MOUNTS};
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

/// Longest label shown (characters).
const LONGEST: usize = 64;

/// The place and its label, as far as they were read.
static READ: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Nothing is mounted at `at` any more: what stands there next has a label of its own.
pub fn forget(at: &str) {
    READ.lock().retain(|(place, _)| place != at);
}

/// The lines; a drive without a label has an empty one.
pub fn text() -> String {
    let media: Vec<String> = MOUNTS.lock().iter().filter(|(at, _)| at.starts_with("/media/")).map(|(at, _)| at.clone()).collect();
    let mut out = String::new();
    for at in media {
        let known = READ.lock().iter().find(|(place, _)| *place == at).map(|(_, label)| label.clone());
        let name = at.strip_prefix("/media/").unwrap_or("");
        let label = known.unwrap_or_else(|| {
            // (read without the lock: a drive behind a driver process is asked through that process)
            let label = fs_late::place(name).map(|(disk, first, sectors)| label(disk, first, sectors)).unwrap_or_default();
            crate::heap::kernel(|| {
                let mut read = READ.lock();
                read.retain(|(place, _)| *place != at);
                read.push((at.clone(), label.clone()));
            });
            label
        });
        out = out + name + "\t" + &label + "\n";
    }
    out
}

/// The label of the file system at sector `first` of `disk`: FAT from its boot sector, ext4 from the superblock.
fn label(disk: usize, first: u64, sectors: u64) -> String {
    let Some(head) = rd(disk, first, 4) else { return String::new() };
    let at = |from: usize, len: usize| String::from_utf8_lossy(&head[from..from + len]).into_owned();
    let has = |from: usize, what: &[u8]| head[from..].starts_with(what);
    let raw = if has(3, b"EXFAT   ") {
        fs_exfat::Exfat::probe(disk, first).map(|x| x.label).unwrap_or_default()
    } else if has(3, b"NTFS    ") {
        fs_ntfs::Ntfs::probe(disk, first, sectors).map(|x| x.label).unwrap_or_default()
    } else if has(1080, &[0x53, 0xef]) {
        at(1144, 16)
    } else if has(82, b"FAT32") {
        at(71, 11)
    } else if has(54, b"FAT") {
        at(43, 11)
    } else {
        String::new()
    };
    shown(&raw)
}

/// As it may stand in a line: up to the first zero, without control characters and the blanks around it. FAT
/// writes "NO NAME" where there is none.
fn shown(raw: &str) -> String {
    let name = raw.split('\0').next().unwrap_or("").trim();
    if name == "NO NAME" {
        return String::new();
    }
    name.chars().filter(|c| !c.is_control()).take(LONGEST).collect()
}
