//! Device numbers (`st_dev`) and the owner of `/proc/<pid>`: the pure part, built on the host as
//! well (`tools/fuzz/kern`, tests below).
//!
//! `stat` named device 1 for every entry (OFFEN-PLAN 3.27, device report HW-5f70e717 ZB3/ZB5): `df`
//! found every path on the first line of `/proc/mounts`, `mountpoint` and `find -xdev` saw no mount,
//! and the launcher's walks over an app's data (`size.rs`, `datadir.rs`, `free.rs`), which stay on
//! the device of their start, could not tell a mount below them. Now every place an entry can live on
//! has its own number: the RAM layer keeps 1, the kernel's trees and every private tmpfs get their
//! own, and a disk mounted at a place gets one derived from that place – the same number as long as
//! the place is mounted, whatever else is mounted or taken away meanwhile.

/// Where an entry lives, as far as its device number goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place<'a> {
    /// The kernel's RAM layer (`/tmp`, `/run`, what the RAM covers).
    Ram,
    /// `/proc`.
    Proc,
    /// `/sys`.
    Sys,
    /// `/dev`.
    Dev,
    /// The private tmpfs with this id (a cell's view, `isolation/tmpfs.rs`).
    Tmpfs(u64),
    /// The disk mounted at this place (`/`, `/data`, a stick).
    Mount(&'a str),
}

/// Device number of the RAM layer: what every entry had before.
pub const RAM: u64 = 1;
/// Device numbers of the kernel's trees (anonymous devices, major 0, as Linux gives `proc`,
/// `sysfs`, `devtmpfs`).
pub const PROC: u64 = 2;
/// See [`PROC`].
pub const SYS: u64 = 3;
/// See [`PROC`].
pub const DEV: u64 = 4;
/// Marks a private tmpfs: its id below this bit.
const TMPFS: u64 = 1 << 32;
/// Marks a disk mount: a hash of its place below this bit.
const MOUNT: u64 = 1 << 33;

/// Whether `path` is `dir` or lies below it (whole components: `/procx` is not below `/proc`).
pub fn below(path: &str, dir: &str) -> bool {
    if dir == "/" {
        return path.starts_with('/');
    }
    path == dir || path.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))
}

/// The kernel tree `path` lies in (`/proc`, `/sys`, `/dev`), if any.
pub fn tree(path: &str) -> Option<Place<'static>> {
    if below(path, "/proc") {
        Some(Place::Proc)
    } else if below(path, "/sys") {
        Some(Place::Sys)
    } else if below(path, "/dev") {
        Some(Place::Dev)
    } else {
        None
    }
}

/// The mount place among `places` that holds `path`: the longest one `path` lies below.
pub fn mount_of<'a>(path: &str, places: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    places.into_iter().filter(|p| below(path, p)).max_by_key(|p| p.len())
}

/// FNV-1a over `bytes` (32 bits): a number for a mount place that does not change with the order
/// of the mounts.
fn fnv32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811C_9DC5u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// The device number of `place`.
pub fn number(place: Place) -> u64 {
    match place {
        Place::Ram => RAM,
        Place::Proc => PROC,
        Place::Sys => SYS,
        Place::Dev => DEV,
        Place::Tmpfs(id) => TMPFS | (id & (TMPFS - 1)),
        Place::Mount(at) => MOUNT | u64::from(fnv32(at.as_bytes())),
    }
}

/// The process a path below `/proc` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcPid {
    /// `/proc/self`: the reader's own process.
    Own,
    /// `/proc/<n>`: the process with this number in the reader's pid namespace.
    Num(u64),
}

/// The process `/proc/<pid>` or anything below it names; `None` for every other path (also
/// `/proc` itself and its files that belong to no process).
pub fn proc_pid(path: &str) -> Option<ProcPid> {
    let rest = path.strip_prefix("/proc/")?;
    let first = rest.split('/').next()?;
    if first == "self" {
        return Some(ProcPid::Own);
    }
    // digits only: `parse` takes a leading `+`
    if first.is_empty() || !first.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    first.parse().ok().map(ProcPid::Num)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_has_its_own_number_and_ram_keeps_one() {
        let all = [
            number(Place::Ram),
            number(Place::Proc),
            number(Place::Sys),
            number(Place::Dev),
            number(Place::Tmpfs(1)),
            number(Place::Tmpfs(2)),
            number(Place::Mount("/")),
            number(Place::Mount("/data")),
            number(Place::Mount("/media/stick")),
        ];
        assert_eq!(all[0], 1, "the RAM layer keeps the number all entries had");
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        // the same place, the same number (whatever is mounted meanwhile)
        assert_eq!(number(Place::Mount("/data")), number(Place::Mount("/data")));
    }

    #[test]
    fn a_path_lies_on_the_longest_mount_above_it() {
        let places = ["/", "/data", "/data/media"];
        assert_eq!(mount_of("/usr/bin/sh", places), Some("/"));
        assert_eq!(mount_of("/data", places), Some("/data"));
        assert_eq!(mount_of("/data/apps/x", places), Some("/data"));
        assert_eq!(mount_of("/data/media/a.jpg", places), Some("/data/media"));
        // whole components only
        assert_eq!(mount_of("/database", places), Some("/"));
        assert_eq!(mount_of("/data2/x", ["/data"]), None);
    }

    #[test]
    fn the_kernel_trees_by_whole_components() {
        assert_eq!(tree("/proc"), Some(Place::Proc));
        assert_eq!(tree("/proc/12/status"), Some(Place::Proc));
        assert_eq!(tree("/sys/fs/cgroup"), Some(Place::Sys));
        assert_eq!(tree("/dev/null"), Some(Place::Dev));
        assert_eq!(tree("/devices"), None);
        assert_eq!(tree("/process"), None);
        assert_eq!(tree("/tmp/x"), None);
    }

    #[test]
    fn the_process_a_proc_path_names() {
        assert_eq!(proc_pid("/proc/42"), Some(ProcPid::Num(42)));
        assert_eq!(proc_pid("/proc/42/status"), Some(ProcPid::Num(42)));
        assert_eq!(proc_pid("/proc/self"), Some(ProcPid::Own));
        assert_eq!(proc_pid("/proc/self/fd/3"), Some(ProcPid::Own));
        assert_eq!(proc_pid("/proc"), None);
        assert_eq!(proc_pid("/proc/"), None);
        assert_eq!(proc_pid("/proc/meminfo"), None);
        assert_eq!(proc_pid("/proc/+42"), None);
        assert_eq!(proc_pid("/proc/ultar/rechte"), None);
        assert_eq!(proc_pid("/procs/42"), None);
    }
}
