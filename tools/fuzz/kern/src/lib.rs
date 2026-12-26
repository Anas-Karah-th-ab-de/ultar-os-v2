//! The kernel's ext4 code on the host, for the fuzzer (`tools/fuzz`, target `ext4`).
//!
//! `kernel/ultar-kern/src/ext4.rs` (with `ext4/spool.rs`) is compiled here unchanged: it reads and
//! writes the partitions of other systems (`ultar-compat`, a stick), so every byte it reads is
//! hostile. What it takes from the rest of the kernel is stood in for below, as small as the
//! kernel's own: the block devices ([`driver`], disks in memory), refusable memory ([`mem`]), the
//! little-endian readers (the kernel's own `le.rs`), messages, the undo scope of the heap, time
//! and random numbers. If ext4.rs starts to use more of the kernel, this crate stops building –
//! and the CI job `fuzz` with it.

extern crate alloc;

/// The kernel's sources: `ext4` resolves to `ext4.rs`, its `spool` to `ext4/spool.rs` (rustfmt
/// leaves them alone: the kernel keeps its own line lengths).
#[path = "../../../../kernel/ultar-kern/src"]
#[allow(dead_code, unused_imports)]
#[rustfmt::skip]
mod kern {
    pub mod ext4;
}

/// The kernel's device numbers and `/proc` owners (`devnum.rs`, pure), unchanged – with its tests.
#[path = "../../../../kernel/ultar-kern/src/devnum.rs"]
#[rustfmt::skip]
pub mod devnum;

/// How the kernel reads the first line of a script (`script.rs`, pure), unchanged – with its tests.
#[path = "../../../../kernel/ultar-kern/src/script.rs"]
#[rustfmt::skip]
pub mod script;

/// How the kernel reads the loader a program names (`proc/loader.rs`, pure), unchanged – with its tests.
#[path = "../../../../kernel/ultar-kern/src/proc"]
#[rustfmt::skip]
pub mod start {
    pub mod loader;
}

/// What a futex call does to a second word (`syscall/futexop.rs`, pure), unchanged – with its tests.
#[path = "../../../../kernel/ultar-kern/src/syscall/futexop.rs"]
#[rustfmt::skip]
pub mod futexop;

/// The kernel's little-endian readers, unchanged.
#[path = "../../../../kernel/ultar-kern/src/le.rs"]
#[allow(dead_code)]
#[rustfmt::skip]
mod le;

pub use kern::ext4::{Ext4, Inode, Ns, Spool, Times, SECOND};

/// The writer on volumes of `mke2fs`, checked by `e2fsck` (needs e2fsprogs).
#[cfg(test)]
mod writer_tests;
/// One name in a folder, without a list of all of them.
#[cfg(test)]
mod find_tests;
#[cfg(test)]
#[path = "../../../../kernel/ultar-kern/src/ext4/asked.rs"]
#[rustfmt::skip]
mod asked;
/// Names in folders, kept over changes.
#[cfg(test)]
mod names_tests;
/// What paths name, kept until the file system changes.
#[cfg(test)]
mod paths_tests;
/// Its journal: every state a power cut can leave (7.35 a).
#[cfg(test)]
mod hold_tests;
/// Files with holes written in place (3.9).
#[cfg(test)]
mod sparse_tests;
/// ext2, ext3 and what an ext4 has from there (3.9).
#[cfg(test)]
mod old_tests;
/// A disk that was used before: what nobody wrote since is not read.
#[cfg(test)]
mod used_disk_tests;
/// A full disk: what is deleted is room at once (N-170).
#[cfg(test)]
mod full_disk_tests;
/// Content in the inode, and features the writer does not know (3.9).
#[cfg(test)]
mod inline_tests;
#[cfg(test)]
mod journal_tests;
/// Links on the data disk: the path walk follows them, never the file system (N-56).
#[cfg(test)]
mod plain_tests;
/// The times of files and folders: given, noted, and as Linux' tools read them.
#[cfg(test)]
mod times_tests;

/// The kernel's netlink: route sockets (`rtnl.rs`) and Generic Netlink with nl80211 (`genl.rs`),
/// unchanged – every byte a process writes to such a socket is hostile.
#[path = "../../../../kernel/ultar-kern/src/rtnl.rs"]
#[allow(dead_code)]
#[rustfmt::skip]
pub mod rtnl;
#[path = "../../../../kernel/ultar-kern/src/genl.rs"]
#[allow(dead_code)]
#[rustfmt::skip]
pub mod genl;

/// What rtnl.rs and genl.rs take from the rest of the kernel.
pub mod netlink;
pub use netlink::{dhcp, drivers, ip6, isolation, net, pipe, proc, route};
/// nl80211: saving power, the rules of the country, where a network may begin (4.3e).
#[cfg(test)]
mod wlan_tests;

/// The kernel's HID report reader of pointing devices (`drivers/gen_xhci/hid.rs`), unchanged: its
/// bytes come from a USB device.
#[path = "../../../../kernel/ultar-kern/src/drivers/gen_xhci/hid.rs"]
#[rustfmt::skip]
pub mod hid;
#[cfg(test)]
mod hid_tests;

/// Device modules of the kernel with tests of their own.
#[cfg(test)]
mod devices;
#[cfg(test)]
pub use devices::{iommu, pci};

/// Most bytes one refusable allocation may take (the kernel refuses what it cannot hold).
pub const MEMORY_LIMIT: usize = 64 << 20;

/// `kprintln!` of the kernel: the fuzzer has no console.
#[macro_export]
macro_rules! kprintln {
    ($($a:tt)*) => {{
        let _ = format_args!($($a)*);
    }};
}

/// Block devices: disks in memory, read and written in 512-byte sectors.
pub mod driver {
    use alloc::collections::BTreeSet;
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

    /// A block device's error, as in the kernel.
    pub type Result<T> = core::result::Result<T, String>;

    /// A network card as `rtnl.rs` and `genl.rs` see it (`driver.rs` `NetDev`, the part they use).
    pub trait NetDev: Send {
        fn name(&self) -> String;
        fn mac(&self) -> [u8; 6];
        fn link(&self) -> Option<bool>;
        fn detached(&self) -> bool {
            false
        }
    }

    /// A driver of the kernel (`driver.rs` `Driver`, the part the modules in devices.rs use).
    #[cfg(test)]
    pub trait Driver: Sync {
        fn name(&self) -> &'static str;
        fn origin(&self) -> &'static str;
        fn matches(&self, d: &crate::pci::PciDev) -> bool;
        fn probe(&self, d: &crate::pci::PciDev) -> Result<()>;
    }

    /// The network cards (index + 2 = interface index).
    pub static NET: spin::Mutex<Vec<alloc::boxed::Box<dyn NetDev>>> = spin::Mutex::new(Vec::new());

    /// The disks (index = device number).
    pub static BLOCK: spin::Mutex<Vec<Vec<u8>>> = spin::Mutex::new(Vec::new());

    /// What a disk with a volatile write cache was told, in order.
    pub enum Told {
        /// Sectors from this one on were written.
        Write(u64, Vec<u8>),
        /// The same with [`write_new`].
        New(u64, Vec<u8>),
        /// Everything before is on the medium.
        Flush,
        /// The test's own mark.
        Mark(usize),
    }

    /// The record of what disk 0 was told, while a test wants one.
    pub static TOLD: spin::Mutex<Option<Vec<Told>>> = spin::Mutex::new(None);

    /// Puts a mark in the record.
    pub fn mark(n: usize) {
        if let Some(t) = TOLD.lock().as_mut() {
            t.push(Told::Mark(n));
        }
    }

    /// Empties the write cache.
    pub fn flush_dev(_bl: &mut [Vec<u8>], _disk: usize) -> Result<()> {
        if let Some(t) = TOLD.lock().as_mut() {
            t.push(Told::Flush);
        }
        Ok(())
    }

    fn range(dev: &[u8], lba: u64, len: usize) -> Result<core::ops::Range<usize>> {
        let start = lba.checked_mul(512).and_then(|s| usize::try_from(s).ok());
        let end = start.and_then(|s| s.checked_add(len));
        match (start, end) {
            (Some(s), Some(e)) if e <= dev.len() && len.is_multiple_of(512) => Ok(s..e),
            _ => Err(String::from("beyond the device")),
        }
    }

    /// The sectors that were being written with [`write_new`] when the power went, on a partition with checksums:
    /// none matches there until they are written again.
    pub static TORN: spin::Mutex<BTreeSet<u64>> = spin::Mutex::new(BTreeSet::new());

    /// Whether one of the sectors of `len` bytes from `lba` on is torn.
    fn torn(lba: u64, len: usize) -> bool {
        let sectors = lba..lba + len as u64 / 512;
        TORN.lock().range(sectors).next().is_some()
    }

    /// Sectors read since the start: what a change costs the disk (`find_tests.rs`).
    pub static READ: AtomicU64 = AtomicU64::new(0);

    /// Reads whole sectors from `lba` on.
    pub fn read_dev(bl: &mut [Vec<u8>], disk: usize, lba: u64, buf: &mut [u8]) -> Result<()> {
        match read_torn(bl, disk, lba, buf)? {
            true => Ok(()),
            false => Err(String::from("integrity: block changed")),
        }
    }

    /// The same where a torn sector is no damage: `Ok(false)`.
    pub fn read_torn(bl: &mut [Vec<u8>], disk: usize, lba: u64, buf: &mut [u8]) -> Result<bool> {
        let dev = bl.get(disk).ok_or_else(|| String::from("no such device"))?;
        let r = range(dev, lba, buf.len())?;
        READ.fetch_add(buf.len() as u64 / 512, Relaxed);
        buf.copy_from_slice(&dev[r]);
        Ok(!torn(lba, buf.len()))
    }

    /// Writes whole sectors from `lba` on; drops the cached ext4 blocks they touch, as the kernel.
    pub fn write_dev(bl: &mut [Vec<u8>], disk: usize, lba: u64, data: &[u8]) -> Result<()> {
        write_as(bl, disk, lba, data, Told::Write)
    }

    /// The same for sectors nothing names before the next flush: a cut until then may leave them unreadable.
    pub fn write_new(bl: &mut [Vec<u8>], disk: usize, lba: u64, data: &[u8]) -> Result<()> {
        write_as(bl, disk, lba, data, Told::New)
    }

    /// [`write_dev`] or [`write_new`].
    pub type Way = fn(&mut [Vec<u8>], usize, u64, &[u8]) -> Result<()>;

    fn write_as(
        bl: &mut [Vec<u8>],
        disk: usize,
        lba: u64,
        data: &[u8],
        how: fn(u64, Vec<u8>) -> Told,
    ) -> Result<()> {
        let dev = bl
            .get_mut(disk)
            .ok_or_else(|| String::from("no such device"))?;
        let r = range(dev, lba, data.len())?;
        crate::kern::ext4::disk_written(disk, lba, data.len(), 512);
        dev[r].copy_from_slice(data);
        let sectors = lba..lba + data.len() as u64 / 512;
        let mut torn = TORN.lock();
        sectors.for_each(|s| {
            torn.remove(&s);
        });
        drop(torn);
        if let Some(t) = TOLD.lock().as_mut() {
            t.push(how(lba, data.to_vec()));
        }
        Ok(())
    }
}

/// The clock and the slot of the kernel: a system that is not on trial, time stands still – but for the time
/// stamp counter, which a test sets.
pub mod arch {
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static TSC: AtomicU64 = AtomicU64::new(1);
    /// Milliseconds since the start.
    pub fn uptime_ms() -> u64 {
        0
    }
    /// The time stamp counter runs at 1 GHz.
    pub fn tsc_khz() -> u64 {
        1_000_000
    }
    /// See [`set_rdtsc`].
    pub fn rdtsc() -> u64 {
        TSC.load(Relaxed)
    }
    /// The time stamp counter stands at `t` now.
    pub fn set_rdtsc(t: u64) {
        TSC.store(t, Relaxed);
    }

    /// Waits: nothing to wait for here.
    #[cfg(test)]
    pub fn sleep_us(_us: u64) {}
}
/// Bookkeeping of processor time (`acct.rs`).
pub mod acct {
    /// Time stamp ticks in nanoseconds.
    pub fn ns(ticks: u64) -> u64 {
        ticks
    }
}
/// See [`arch`].
pub mod bootslot {
    /// Whether this start is an attempt that was not confirmed yet.
    pub fn unconfirmed() -> bool {
        false
    }
}

/// Memory the kernel may refuse.
pub mod mem {
    /// Bytes of a page.
    #[cfg(test)]
    pub const PAGE: u64 = 4096;

    /// `n` zero bytes, or `None` above [`crate::MEMORY_LIMIT`].
    pub fn try_vec(n: usize) -> Option<alloc::vec::Vec<u8>> {
        (n <= crate::MEMORY_LIMIT).then(|| alloc::vec![0u8; n])
    }

    /// An empty vector with room for `n` elements, or `None` above [`crate::MEMORY_LIMIT`]
    /// bytes – a corrupt image asking for more counts as refused memory, as in the kernel.
    pub fn try_with_capacity<T>(n: usize) -> Option<alloc::vec::Vec<T>> {
        let bytes = n.checked_mul(core::mem::size_of::<T>())?;
        (bytes <= crate::MEMORY_LIMIT).then(|| alloc::vec::Vec::with_capacity(n))
    }
}

/// The undo scope of the kernel's heap (refusals inside are forced): nothing to do here.
pub mod heap {
    /// Runs `f`.
    pub fn undo<R>(f: impl FnOnce() -> R) -> R {
        f()
    }
    /// Runs `f` (the kernel charges these allocations to itself; no groups here).
    pub fn kernel<R>(f: impl FnOnce() -> R) -> R {
        f()
    }
}

/// Time and random numbers: fixed, so a run can be repeated – but for the clock, which a test sets.
pub mod syscall {
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static CLOCK: AtomicU64 = AtomicU64::new(1_765_000_000_123_456_789);
    /// Nanoseconds since 1970.
    pub fn wall_ns() -> u64 {
        CLOCK.load(Relaxed)
    }
    /// The clock stands at `ns` now.
    pub fn set_wall_ns(ns: u64) {
        CLOCK.store(ns, Relaxed);
    }
    /// Seconds since 1970.
    pub fn epoch_secs() -> u64 {
        wall_ns() / 1_000_000_000
    }
    /// A random number (fixed).
    pub fn random_u64() -> u64 {
        0x5EED_5EED_5EED_5EED
    }
    pub use crate::netlink::syscall_proc::{get, with};
}

/// The kernel's ext4 messages (text does not matter here).
pub mod msg {
    pub const EXT4_NO_SPACE: &str = "no space";
    pub const EXT4_NO_DIR: &str = "no directory";
    pub const EXT4_NOT_DIR: &str = "not a directory";
    pub const EXT4_NOT_FOUND: &str = "not found";
    pub const EXT4_EXISTS: &str = "exists";
    pub const EXT4_IS_DIR: &str = "is a directory";
    pub const EXT4_NOT_EMPTY: &str = "directory not empty";
    pub const EXT4_FRAGMENTED: &str = "fragmented";
    pub const EXT4_TOO_BIG: &str = "too big";
    pub const EXT4_BAD_NAME: &str = "bad name";
    pub const EXT4_SEALED: &str = "sealed";
    pub const EXT4_NOT_FILE: &str = "no file";
    pub const EXT4_CHANGED: &str = "changed";
    pub const EXT4_READ: &str = "read error";
    pub const EXT4_ENCRYPTED: &str = "encrypted directory";

    /// A feature the writer does not know.
    pub fn ext4_feature_refused(disk: usize, what: &str) -> alloc::string::String {
        alloc::format!("disk {disk}: {what}")
    }
    /// The journal cannot be used.
    pub fn ext4_journal_refused(disk: usize, why: &str) -> alloc::string::String {
        alloc::format!("journal {disk}: {why}")
    }
    /// The journal was replayed.
    pub fn ext4_journal_replayed(disk: usize, blocks: u64) -> alloc::string::String {
        alloc::format!("journal {disk}: {blocks} blocks")
    }
    /// A block that a search for a free place cannot read.
    pub fn ext4_block_skipped(disk: usize, block: u64) -> alloc::string::String {
        alloc::format!("disk {disk}: block {block} skipped")
    }
    /// The journal could not be written.
    pub fn ext4_journal_broken(disk: usize) -> alloc::string::String {
        alloc::format!("journal {disk}: broken")
    }

    /// A refused write.
    pub fn ext4_device_write(
        disk: usize,
        lba: u64,
        len: usize,
        why: &str,
    ) -> alloc::string::String {
        alloc::format!("ext4 write {disk} {lba} {len}: {why}")
    }
}

/// Puts `image` in as the only disk and empties the kernel's ext4 metadata cache: every run starts
/// from the same state.
pub fn set_disk(image: Vec<u8>) {
    kern::ext4::cache_clear();
    driver::TORN.lock().clear();
    *driver::BLOCK.lock() = vec![image];
}

/// The disk as it is now (after writes).
pub fn disk() -> Vec<u8> {
    driver::BLOCK.lock().first().cloned().unwrap_or_default()
}

/// The rules of the per-process limits (`kernel/ultar-kern/src/rlimit/regel.rs`), unchanged: pure,
/// tested here on the host (`rlimit_tests.rs`), since the kernel itself has no host tests.
#[path = "../../../../kernel/ultar-kern/src/rlimit/regel.rs"]
#[rustfmt::skip]
pub mod rlimit_regel;

#[cfg(test)]
mod rlimit_tests;

/// Which `setsockopt` options the kernel takes without effect, unchanged (`sockopt_tests.rs`).
#[path = "../../../../kernel/ultar-kern/src/sockopt.rs"]
#[rustfmt::skip]
pub mod sockopt;

#[cfg(test)]
mod sockopt_tests;

/// The rules of record locks (`kernel/ultar-kern/src/reclock/table.rs`), unchanged (`reclock_tests.rs`).
#[path = "../../../../kernel/ultar-kern/src/reclock/table.rs"]
#[rustfmt::skip]
pub mod reclock_table;

#[cfg(test)]
mod reclock_tests;

/// What an `inotify` instance watches and tells (`kernel/ultar-kern/src/notify/watch.rs`), unchanged
/// (`notify_tests.rs`).
#[path = "../../../../kernel/ultar-kern/src/notify/watch.rs"]
#[rustfmt::skip]
pub mod notify_watch;

#[cfg(test)]
mod notify_tests;

/// The kernel's user namespace rules (`kernel/ultar-kern/src/isolation/userns.rs`), unchanged: the maps a
/// process writes are hostile input; tested here (`userns_tests.rs`).
#[path = "../../../../kernel/ultar-kern/src/isolation/userns.rs"]
#[rustfmt::skip]
pub mod userns;

#[cfg(test)]
mod userns_tests;

/// How processor time is divided among groups (`kernel/ultar-kern/src/groups/share.rs`), unchanged, with a small
/// tree around it; tested under a model of the scheduler (`share_tests.rs`).
#[cfg(test)]
mod groups;
#[cfg(test)]
mod share_tests;
