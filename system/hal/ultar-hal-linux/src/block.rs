//! Drives: which partitions of removable disks – and of the fixed disks of other systems in
//! this computer – exist, their file system and
//! label (read from the superblock), and mounting them without set-id programs,
//! device files or execution (`nosuid,nodev,noexec`).

use crate::sysfs::{entries, number};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use ultar_hal::{HalError, HalResult};

/// File systems a removable drive is mounted with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsKind {
    /// FAT12/16/32.
    Vfat,
    /// exFAT.
    Exfat,
    /// ext2/3/4.
    Ext4,
    /// NTFS (a Windows disk). Mounted only where the kernel can read it (Linux: `ntfs3`).
    Ntfs,
}

impl FsKind {
    /// Name for `mount(2)`.
    pub fn name(self) -> &'static str {
        match self {
            FsKind::Vfat => "vfat",
            FsKind::Exfat => "exfat",
            FsKind::Ext4 => "ext4",
            FsKind::Ntfs => "ntfs3",
        }
    }
}

/// One partition of a removable disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// Kernel name (`sdb1`).
    pub device: String,
    /// File system.
    pub fs: FsKind,
    /// Label (data; empty when none).
    pub label: String,
    /// On a disk built into the computer (another system's partition): mounted read-only.
    pub fixed: bool,
}

/// Reads what the first 2 KiB of a partition say: file system and label.
pub fn identify(head: &[u8]) -> Option<(FsKind, String)> {
    let text = |range: std::ops::Range<usize>| -> String {
        head.get(range)
            .map(|b| {
                String::from_utf8_lossy(b)
                    .trim_end_matches([' ', '\0'])
                    .to_owned()
            })
            .unwrap_or_default()
    };
    if head.get(3..11) == Some(b"EXFAT   ") {
        return Some((FsKind::Exfat, String::new()));
    }
    if head.get(3..11) == Some(b"NTFS    ") {
        return Some((FsKind::Ntfs, String::new()));
    }
    if head.get(1080..1082) == Some(&[0x53, 0xEF]) {
        return Some((FsKind::Ext4, text(1144..1160)));
    }
    if head.get(510..512) == Some(&[0x55, 0xAA]) {
        if head.get(82..87) == Some(b"FAT32") {
            return Some((FsKind::Vfat, text(71..82)));
        }
        if matches!(head.get(54..59), Some(b"FAT12") | Some(b"FAT16")) {
            return Some((FsKind::Vfat, text(43..54)));
        }
    }
    None
}

/// The removable drives below a root directory.
#[derive(Clone, Debug)]
pub struct Drives {
    root: PathBuf,
}

/// Longest label shown.
const MAX_LABEL: usize = 64;

impl Drives {
    /// Drives below `root` (`/` on a device).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn head(&self, device: &str) -> Option<Vec<u8>> {
        let file = std::fs::File::open(self.root.join("dev").join(device)).ok()?;
        let mut head = Vec::new();
        file.take(2048).read_to_end(&mut head).ok()?;
        Some(head)
    }

    /// Partitions (or whole disks without partition table) of removable disks with a
    /// known file system.
    pub fn volumes(&self) -> Vec<Volume> {
        self.list(false)
    }

    /// Partitions of the disks built into the computer that carry a known file system and
    /// are not in use by this system (not a source in `/proc/mounts`): the disks of another
    /// Linux or of Windows beside it. They are mounted read-only.
    pub fn fixed_volumes(&self) -> Vec<Volume> {
        self.fixed_volumes_beside(None)
    }

    /// Like [`Drives::fixed_volumes`], but a partition mounted below `own` (the folder where
    /// the volume service mounts drives itself) still counts as present: without that, the
    /// service's own read-only mount made the next scan take the partition for pulled out,
    /// unmount it and mount it again (OFFEN-PLAN 11.6).
    pub fn fixed_volumes_beside(&self, own: Option<&Path>) -> Vec<Volume> {
        let mounts = std::fs::read_to_string(self.root.join("proc/mounts")).unwrap_or_default();
        let ours = |target: &str| {
            own.is_some_and(|own| {
                let own = own.to_string_lossy();
                let own = own.trim_end_matches('/');
                !own.is_empty()
                    && target
                        .strip_prefix(own)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
        };
        let used: Vec<&str> = mounts
            .lines()
            .filter_map(|l| {
                let mut fields = l.split(' ');
                let source = fields.next()?.strip_prefix("/dev/")?;
                let target = fields.next().unwrap_or("");
                (!ours(target)).then_some(source)
            })
            .collect();
        let mut out = self.list(true);
        out.retain(|v| !used.contains(&v.device.as_str()));
        out
    }

    /// The drives the Ultar kernel mounted itself below `/media` (FAT, ext4, exFAT, NTFS of
    /// sticks and of other systems' disks): the names of their folders, from the kernel's
    /// mount table (`ultar /media/<name> <type> …`). Empty on another kernel.
    pub fn kernel_mounts(&self) -> Vec<String> {
        let mounts = std::fs::read_to_string(self.root.join("proc/mounts")).unwrap_or_default();
        let mut names: Vec<String> = mounts
            .lines()
            .filter_map(|l| l.strip_prefix("ultar /media/"))
            .filter_map(|rest| rest.split(' ').next())
            .filter(|n| !n.is_empty() && !n.contains('/') && *n != "." && *n != "..")
            .take(64)
            .map(str::to_owned)
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// The kernel's own drives that were unmounted and are still put in, by the names of
    /// [`Drives::kernel_mounts`]; `None`: a kernel that does not say so.
    pub fn kernel_ejected(&self) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(self.root.join("proc/ultar/ausgeworfen")).ok()?;
        Some(text.lines().map(str::to_owned).collect())
    }

    /// The labels of the drives the Ultar kernel mounted itself, by the names of
    /// [`Drives::kernel_mounts`]; a drive without one is left out.
    pub fn kernel_labels(&self) -> BTreeMap<String, String> {
        let text = std::fs::read_to_string(self.root.join("proc/ultar/laufwerke"));
        let text = text.unwrap_or_default();
        let lines = text.lines().filter_map(|l| l.split_once('\t'));
        let kept = lines.filter(|(_, label)| !label.is_empty()).take(64);
        kept.map(|(name, label)| (name.to_owned(), label.chars().take(MAX_LABEL).collect()))
            .collect()
    }

    /// [`Block::kernel_mounts`] with whether the kernel mounted each writable (`rw` in its
    /// mount table: a removable drive under the Ultar kernel, OFFEN-PLAN 9.9d).
    pub fn kernel_mount_modes(&self) -> Vec<(String, bool)> {
        let mounts = std::fs::read_to_string(self.root.join("proc/mounts")).unwrap_or_default();
        let names = self.kernel_mounts();
        names
            .into_iter()
            .map(|name| {
                let at = format!("ultar /media/{name} ");
                let rw = mounts
                    .lines()
                    .filter(|l| l.starts_with(&at))
                    .any(|l| l.split_whitespace().skip(3).any(|t| t == "rw"));
                (name, rw)
            })
            .collect()
    }

    fn list(&self, fixed: bool) -> Vec<Volume> {
        let mut out = Vec::new();
        for disk in entries(&self.root.join("sys/block"), 64) {
            let Some(name) = disk.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
                continue;
            };
            // a disk says whether it can be pulled; memory and loop devices are no disks
            let wanted = match number(&disk.join("removable")) {
                Some(1) => !fixed,
                Some(0) => fixed && !["loop", "ram", "zram"].iter().any(|p| name.starts_with(p)),
                _ => false,
            };
            if !wanted {
                continue;
            }
            let mut parts: Vec<String> = entries(&disk, 256)
                .iter()
                .filter(|p| p.join("partition").exists())
                .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
                .collect();
            if parts.is_empty() {
                parts.push(name);
            }
            for device in parts {
                if let Some((fs, mut label)) = self.head(&device).and_then(|h| identify(&h)) {
                    label.truncate(MAX_LABEL);
                    out.push(Volume {
                        device,
                        fs,
                        label,
                        fixed,
                    });
                }
            }
        }
        out
    }

    /// Mounts `volume` at `target` for the person `uid` (FAT, exFAT and NTFS files belong to
    /// them; ext4 keeps its owners). A fixed disk's partition is mounted read-only.
    pub fn mount(&self, volume: &Volume, target: &Path, uid: u32) -> HalResult<()> {
        use rustix::mount::{mount, MountFlags};
        let mut flags = MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC;
        if volume.fixed {
            flags |= MountFlags::RDONLY;
        }
        let data = match volume.fs {
            FsKind::Vfat | FsKind::Exfat | FsKind::Ntfs => {
                format!("uid={uid},gid={uid},fmask=0077,dmask=0077")
            }
            FsKind::Ext4 => String::new(),
        };
        let data = std::ffi::CString::new(data).map_err(|_| HalError::InvalidArgument)?;
        mount(
            self.root.join("dev").join(&volume.device),
            target,
            volume.fs.name(),
            flags,
            data.as_c_str(),
        )
        .map_err(|e| match e {
            rustix::io::Errno::PERM | rustix::io::Errno::ACCESS => HalError::PermissionDenied,
            rustix::io::Errno::NODEV | rustix::io::Errno::NOSYS => HalError::NotSupported,
            rustix::io::Errno::BUSY => HalError::Busy,
            other => HalError::Io(other.raw_os_error()),
        })
    }

    /// Asks the Ultar kernel to mount its own drive `/media/<name>` again after it was unmounted
    /// (`mount none /media/<name>`: place, type and options are the kernel's). `NotSupported`: no
    /// such drive is put in.
    pub fn mount_by_kernel(&self, name: &str) -> HalResult<()> {
        use rustix::mount::{mount, MountFlags};
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            return Err(HalError::InvalidArgument);
        }
        let target = self.root.join("media").join(name);
        mount(c"none", &target, c"none", MountFlags::empty(), c"").map_err(|e| match e {
            rustix::io::Errno::NODEV | rustix::io::Errno::NOENT => HalError::NotSupported,
            rustix::io::Errno::PERM => HalError::PermissionDenied,
            rustix::io::Errno::BUSY => HalError::Busy,
            other => HalError::Io(other.raw_os_error()),
        })
    }

    /// Unmounts `target` (fails with `Busy` while files are open on it).
    pub fn unmount(&self, target: &Path) -> HalResult<()> {
        rustix::mount::unmount(target, rustix::mount::UnmountFlags::empty()).map_err(|e| match e {
            rustix::io::Errno::BUSY => HalError::Busy,
            rustix::io::Errno::PERM => HalError::PermissionDenied,
            other => HalError::Io(other.raw_os_error()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fat32(label: &[u8; 11]) -> Vec<u8> {
        let mut h = vec![0u8; 2048];
        h[71..82].copy_from_slice(label);
        h[82..87].copy_from_slice(b"FAT32");
        h[510] = 0x55;
        h[511] = 0xAA;
        h
    }

    #[test]
    fn file_systems_and_labels() {
        assert_eq!(
            identify(&fat32(b"STICK      ")),
            Some((FsKind::Vfat, "STICK".into()))
        );
        let mut ext = vec![0u8; 2048];
        ext[1080] = 0x53;
        ext[1081] = 0xEF;
        ext[1144..1149].copy_from_slice(b"Daten");
        assert_eq!(identify(&ext), Some((FsKind::Ext4, "Daten".into())));
        let mut ex = vec![0u8; 512];
        ex[3..11].copy_from_slice(b"EXFAT   ");
        assert_eq!(identify(&ex).map(|v| v.0), Some(FsKind::Exfat));
        assert_eq!(identify(&[0u8; 2048]), None);
        assert_eq!(identify(&[]), None);
        assert_eq!(FsKind::Exfat.name(), "exfat");
    }

    #[test]
    fn removable_partitions_are_found() {
        let root = std::env::temp_dir().join(format!("hal-block-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let put = |p: &str, v: &[u8]| {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v).unwrap();
        };
        put("sys/block/sda/removable", b"0\n");
        put("sys/block/sda/sda1/partition", b"1\n");
        put("dev/sda1", &fat32(b"SYSTEM     "));
        put("sys/block/sdb/removable", b"1\n");
        put("sys/block/sdb/sdb1/partition", b"1\n");
        put("sys/block/sdb/sdb2/partition", b"2\n");
        put("dev/sdb1", &fat32(b"STICK      "));
        put("dev/sdb2", &[0u8; 100]);
        put("sys/block/sdc/removable", b"1\n");
        put("dev/sdc", &fat32(b"CARD       "));
        let v = Drives::new(&root).volumes();
        let names: Vec<_> = v
            .iter()
            .map(|v| (v.device.as_str(), v.label.as_str()))
            .collect();
        assert_eq!(names, [("sdb1", "STICK"), ("sdc", "CARD")]);
        assert!(v.iter().all(|v| !v.fixed));
        // built-in disks: this system's own partitions are in use, the others are not
        let mut ntfs = vec![0u8; 2048];
        ntfs[3..11].copy_from_slice(b"NTFS    ");
        assert_eq!(identify(&ntfs), Some((FsKind::Ntfs, String::new())));
        let mut ext = vec![0u8; 2048];
        ext[1080..1082].copy_from_slice(&[0x53, 0xEF]);
        ext[1144..1148].copy_from_slice(b"home");
        put("sys/block/sda/sda2/partition", b"2\n");
        put("sys/block/sda/sda3/partition", b"3\n");
        put("dev/sda2", &ntfs);
        put("dev/sda3", &ext);
        put("sys/block/loop0/removable", b"0\n");
        put("dev/loop0", &ext);
        put(
            "proc/mounts",
            b"/dev/sda1 /boot/efi vfat rw 0 0\ntmpfs /run tmpfs rw 0 0\n",
        );
        put(
            "proc/mounts",
            b"/dev/sda1 /boot/efi vfat rw 0 0\ntmpfs /run tmpfs rw 0 0\n",
        );
        let fixed = Drives::new(&root).fixed_volumes();
        let names: Vec<_> = fixed
            .iter()
            .map(|v| (v.device.as_str(), v.fs, v.label.as_str(), v.fixed))
            .collect();
        assert_eq!(
            names,
            [
                ("sda2", FsKind::Ntfs, "", true),
                ("sda3", FsKind::Ext4, "home", true)
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A built-in partition the volume service mounted itself (below its own folder) stays
    /// present; one mounted elsewhere by the system is in use and left out (counter-check).
    #[test]
    fn a_partition_the_service_mounted_itself_stays_present() {
        let root = std::env::temp_dir().join(format!("hal-fixed-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let put = |rel: &str, data: &[u8]| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, data).unwrap();
        };
        let mut ntfs = vec![0u8; 2048];
        ntfs[3..11].copy_from_slice(b"NTFS    ");
        put("sys/block/sda/removable", b"0\n");
        put("sys/block/sda/sda2/partition", b"2\n");
        put("sys/block/sda/sda3/partition", b"3\n");
        put("dev/sda2", &ntfs);
        put("dev/sda3", &ntfs);
        put(
            "proc/mounts",
            b"/dev/sda2 /run/ultar/media/amal/sda2 ntfs ro 0 0\n/dev/sda3 /home ntfs rw 0 0\n",
        );
        let drives = Drives::new(&root);
        let own = std::path::Path::new("/run/ultar/media/");
        let names = |v: Vec<Volume>| v.into_iter().map(|v| v.device).collect::<Vec<_>>();
        assert_eq!(names(drives.fixed_volumes_beside(Some(own))), ["sda2"]);
        // the old reading: the service's own mount hid the partition
        assert!(names(drives.fixed_volumes()).is_empty());
        // a folder that only begins like the service's is not its folder
        put(
            "proc/mounts",
            b"/dev/sda2 /run/ultar/media2/x ntfs ro 0 0\n",
        );
        assert!(names(drives.fixed_volumes_beside(Some(own))).contains(&"sda3".to_owned()));
        assert!(!names(drives.fixed_volumes_beside(Some(own))).contains(&"sda2".to_owned()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_kernels_own_mounts_are_read_from_its_table() {
        let root = std::env::temp_dir().join(format!("hal-kmounts-{}", std::process::id()));
        std::fs::create_dir_all(root.join("proc")).unwrap();
        let table = "ultar / ext4 ro 0 0\nultar /media/nvme0-2048 ntfs (nur lesen) ro 0 0\n\
ultar /media/usb0-0 vfat ro 0 0\nultar /media/../etc x ro 0 0\n/dev/sda1 /boot/efi vfat rw 0 0\n";
        std::fs::write(root.join("proc/mounts"), table).unwrap();
        assert_eq!(Drives::new(&root).kernel_mounts(), ["nvme0-2048", "usb0-0"]);
        assert!(Drives::new(root.join("none")).kernel_mounts().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fuzzed_superblocks_never_panic() {
        let mut seed = 0x51_7cc1_b727_220a_u64;
        for _ in 0..3000 {
            let len = (seed % 2100) as usize;
            let mut h = vec![0u8; len];
            for b in h.iter_mut() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                *b = seed as u8;
            }
            if len > 512 {
                h[510] = 0x55;
                h[511] = 0xAA;
            }
            let _ = identify(&h);
        }
    }
}
