//! Where the kernel puts the few machine files a service manager needs.
//! (Kept in the HAL: crates above it name no kernel paths.)

use std::time::Duration;

/// The system console.
pub const CONSOLE: &str = "/dev/console";
/// Root of the memory group tree (`cgroup2` on Linux, the group tree of
/// the Ultar kernel).
pub const GROUP_ROOT: &str = "/sys/fs/cgroup";
/// Time since boot, first number in seconds.
const UPTIME: &str = "/proc/uptime";
/// The kernel's command line.
const CMDLINE: &str = "/proc/cmdline";
/// What the disks did since the kernel started, a line per disk.
const DISKS: &str = "/proc/diskstats";
/// What the kernel says about memory.
const MEMORY: &str = "/proc/meminfo";

/// The words of the kernel's command line (empty if it is not reported).
pub fn kernel_arguments() -> Vec<String> {
    std::fs::read_to_string(CMDLINE)
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Time since the kernel started, if the kernel reports it.
pub fn uptime() -> Option<Duration> {
    let text = std::fs::read_to_string(UPTIME).ok()?;
    let seconds: f64 = text.split_whitespace().next()?.parse().ok()?;
    (seconds.is_finite() && seconds >= 0.0).then(|| Duration::from_secs_f64(seconds))
}

/// Flushes of all disks together since the kernel started (0: it does not report them).
pub fn disk_flushes() -> u64 {
    flushes_in(&std::fs::read_to_string(DISKS).unwrap_or_default())
}

/// The nineteenth word of each line counts the flushes a disk finished.
fn flushes_in(text: &str) -> u64 {
    let of = |line: &str| line.split_whitespace().nth(18)?.parse::<u64>().ok();
    text.lines().filter_map(of).sum()
}

/// The memory there is in bytes, if the kernel reports it: the machine's, and in a cell of the
/// Ultar kernel what the app in it may take.
pub fn memory() -> Option<u64> {
    total(&std::fs::read_to_string(MEMORY).ok()?)
}

fn total(report: &str) -> Option<u64> {
    let line = report.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kib.checked_mul(1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flushes_of_all_disks_are_counted() {
        let text = " 259 0 nvme0n1 9 0 72 1 5 0 40 2 0 3 3 0 0 0 0 41 7\n\
                    \x20  8 0 sda 1 0 8 0 0 0 0 0 0 0 0 0 0 0 0 1 0\n\
                    \x20  7 0 loop0 1 0 8 0 0 0 0 0 0 0 0\n";
        assert_eq!(super::flushes_in(text), 42);
        assert_eq!(super::flushes_in(""), 0);
    }

    #[test]
    fn uptime_is_reported_on_linux() {
        assert!(uptime().is_some_and(|up| up.as_secs_f64() > 0.0));
    }

    #[test]
    fn the_memory_there_is_comes_from_the_kernels_report() {
        let report = "MemTotal:         393216 kB\nMemFree:          300000 kB\n";
        assert_eq!(total(report), Some(384 << 20));
        for other in ["", "MemFree: 1 kB\n", "MemTotal: x kB\n", "MemTotal: 7\n"] {
            assert_eq!(total(other), None, "{other}");
        }
        assert!(memory().is_some_and(|bytes| bytes > 1 << 20));
    }
}
