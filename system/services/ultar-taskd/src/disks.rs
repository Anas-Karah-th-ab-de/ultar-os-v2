//! What the disks move: `/proc/diskstats` and `/proc/<pid>/io` in the Linux layout.

use std::collections::BTreeMap;
use ultar_bus::messages::tasks::{short_name, Disk, MAX_DISKS};

/// `/proc/diskstats` counts in sectors of 512 bytes, whatever the disk's own are.
const SECTOR: u64 = 512;

/// Bytes read and written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moved {
    /// Read from the disks.
    pub read: u64,
    /// Written to them.
    pub written: u64,
}

impl Moved {
    /// Bytes per second since `before`, `ms` ago.
    pub fn per_second(&self, before: &Moved, ms: u64) -> Moved {
        let rate = |now: u64, was: u64| now.saturating_sub(was).saturating_mul(1000) / ms.max(1);
        Moved {
            read: rate(self.read, before.read),
            written: rate(self.written, before.written),
        }
    }
}

/// What one disk did since the start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counted {
    /// Bytes.
    pub moved: Moved,
    /// Milliseconds it worked.
    pub busy_ms: u64,
}

/// The disks of a `/proc/diskstats` (at most [`MAX_DISKS`]): not their partitions, which Linux
/// lists as well, and not what is only made of files or memory.
pub fn counted(diskstats: &str) -> BTreeMap<String, Counted> {
    let line = |l: &str| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let number = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok());
        let moved = Moved {
            read: number(5)?.saturating_mul(SECTOR),
            written: number(9)?.saturating_mul(SECTOR),
        };
        let busy_ms = number(12)?;
        Some(((*f.get(2)?).to_owned(), Counted { moved, busy_ms }))
    };
    let all: BTreeMap<String, Counted> = diskstats.lines().filter_map(line).collect();
    let kinds = ["loop", "ram", "zram", "dm-"];
    let virtual_disk = |name: &str| kinds.iter().any(|kind| name.starts_with(kind));
    // `sda1` is a part of `sda`, `nvme0n1p2` of `nvme0n1`
    let part = |name: &str| {
        all.keys()
            .any(|disk| name != disk && name.starts_with(disk.as_str()))
    };
    let whole = |(name, _): &(&String, &Counted)| !virtual_disk(name) && !part(name);
    let disks = all.iter().filter(whole).take(MAX_DISKS);
    disks.map(|(name, c)| (short_name(name), *c)).collect()
}

/// What the disks moved for one process, from its `io` (0 where a line is missing).
pub fn of_process(io: &str) -> Moved {
    let field = |key: &str| {
        let value = io.lines().find_map(|l| l.strip_prefix(key));
        value.and_then(|v| v.trim().parse().ok()).unwrap_or(0)
    };
    Moved {
        read: field("read_bytes:"),
        written: field("write_bytes:"),
    }
}

/// The disks of `now` with what they did per second since `before`, `ms` ago (`None`: the first
/// reading, nothing is known of the time between).
pub fn disks(
    now: &BTreeMap<String, Counted>,
    before: Option<&BTreeMap<String, Counted>>,
    ms: u64,
) -> Vec<Disk> {
    let one = |(name, c): (&String, &Counted)| {
        let was = before.and_then(|b| b.get(name)).copied().unwrap_or(*c);
        let rate = c.moved.per_second(&was.moved, ms);
        let busy = c.busy_ms.saturating_sub(was.busy_ms).saturating_mul(1000) / ms.max(1);
        Disk {
            name: name.clone(),
            read_per_s: rate.read,
            written_per_s: rate.written,
            read_total: c.moved.read,
            written_total: c.moved.written,
            busy_permille: u32::try_from(busy.min(1000)).unwrap_or(1000),
        }
    };
    now.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: &str = " 259 0 nvme0n1 10 0 80 5 20 0 160 9 0 12 14\n\
         259 1 nvme0n1p1 9 0 70 5 20 0 160 9 0 12 14\n   8 0 sda 1 0 8 1 0 0 0 0 0 1 1\n\
           7 0 loop0 1 0 8 1 0 0 0 0 0 1 1\n 253 0 dm-0 1 0 8 1 0 0 0 0 0 1 1\n broken\n";

    #[test]
    fn whole_disks_are_counted_in_bytes_and_time() {
        let disks = counted(LINUX);
        assert_eq!(disks.keys().collect::<Vec<_>>(), ["nvme0n1", "sda"]);
        let nvme = disks["nvme0n1"];
        assert_eq!((nvme.moved.read, nvme.moved.written), (80 * 512, 160 * 512));
        assert_eq!(nvme.busy_ms, 12);
        assert!(counted("").is_empty());
    }

    #[test]
    fn rates_are_measured_between_two_readings() {
        let before = counted("259 0 disk 0 0 0 0 0 0 0 0 0 0 0\n");
        let now = counted("259 0 disk 1 0 4000 0 1 0 2000 0 0 1500 0\n");
        let first = &disks(&now, None, 2000)[0];
        assert_eq!((first.read_per_s, first.busy_permille), (0, 0));
        assert_eq!(first.read_total, 4000 * 512);
        let next = &disks(&now, Some(&before), 2000)[0];
        assert_eq!((next.read_per_s, next.written_per_s), (1_024_000, 512_000));
        assert_eq!(next.busy_permille, 750);
        // counted anew (a stick put in again under the same name): never below zero
        let less = &disks(&before, Some(&now), 2000)[0];
        assert_eq!((less.read_per_s, less.busy_permille), (0, 0));
    }

    #[test]
    fn a_process_has_what_the_disks_moved_for_it() {
        let io = "rchar: 9\nwchar: 9\nread_bytes: 4096\nwrite_bytes: 8192\n\
                  cancelled_write_bytes: 1\n";
        let moved = of_process(io);
        assert_eq!((moved.read, moved.written), (4096, 8192));
        assert_eq!(of_process(""), Moved::default());
    }
}
