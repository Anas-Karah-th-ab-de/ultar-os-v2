//! What is read from and written to the disks: per disk (`/proc/diskstats`), per process (`/proc/<pid>/io`,
//! `getrusage`) and per resource group (`io.stat`) – OFFEN-PLAN 11.22.
//!
//! Counted is what the disk itself does: every request of a file system, a partition node or an
//! encrypted or checked partition goes through [`read`], [`write`] or [`write_many`] (checksums are read
//! and written too, so the disk moves more than the program did). A request that failed counts its time
//! only.
//!
//! The thread that makes a request is the one the core runs: the core keeps the bytes and gives them to
//! the thread's process and group when it books the processor time (`acct::book`, at the latest with the
//! next timer tick), so nothing is locked on the way. What the kernel stores later on behalf of a
//! program (a journal that is written back) counts for whoever runs then, as on Linux.

use crate::driver::{BlockDev, Result};
use alloc::string::String;
use core::fmt::Write;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// Disks that are counted: by their place in the kernel's list (`driver::BLOCK`).
const DISKS: usize = 32;
/// `/proc/diskstats` counts in sectors of 512 bytes, whatever the disk's own are.
const SECTOR: u64 = 512;
/// The major number Linux gives disks without one of their own (`blkext`).
const MAJOR: u32 = 259;

/// Which way the bytes go.
#[derive(Clone, Copy)]
enum Way {
    Read = 0,
    Write = 1,
}

struct Disk {
    /// Its name; empty until the first request.
    name: Mutex<String>,
    /// Requests done, bytes moved and time stamp ticks they took, reading and writing.
    done: [AtomicU64; 2],
    bytes: [AtomicU64; 2],
    ticks: [AtomicU64; 2],
}

static COUNTED: [Disk; DISKS] = [const {
    Disk {
        name: Mutex::new(String::new()),
        done: [const { AtomicU64::new(0) }; 2],
        bytes: [const { AtomicU64::new(0) }; 2],
        ticks: [const { AtomicU64::new(0) }; 2],
    }
}; DISKS];

/// Runs the request `io` of `bytes` bytes to disk `disk` and counts it.
fn counted(dev: &mut dyn BlockDev, disk: usize, way: Way, bytes: usize, io: impl FnOnce(&mut dyn BlockDev) -> Result<()>) -> Result<()> {
    let from = crate::arch::rdtsc();
    let r = io(dev);
    let took = crate::arch::rdtsc().wrapping_sub(from);
    let i = way as usize;
    if r.is_ok() {
        crate::acct::disk(i, bytes as u64);
    }
    let Some(d) = COUNTED.get(disk) else { return r };
    if d.done[0].load(Ordering::Relaxed) == 0 && d.done[1].load(Ordering::Relaxed) == 0 {
        // the first one: the list of the disks is locked here, whoever reads the counts needs no lock of it
        crate::heap::kernel(|| *d.name.lock() = dev.name());
    }
    d.ticks[i].fetch_add(took, Ordering::Relaxed);
    if r.is_ok() {
        d.done[i].fetch_add(1, Ordering::Relaxed);
        d.bytes[i].fetch_add(bytes as u64, Ordering::Relaxed);
    }
    r
}

/// Reads sectors of `dev`, the device itself at place `disk` of the list.
pub fn read(dev: &mut dyn BlockDev, disk: usize, lba: u64, buf: &mut [u8]) -> Result<()> {
    counted(dev, disk, Way::Read, buf.len(), |dev| dev.read(lba, buf))
}

/// Writes sectors of `dev`, the device itself at place `disk` of the list.
pub fn write(dev: &mut dyn BlockDev, disk: usize, lba: u64, data: &[u8]) -> Result<()> {
    counted(dev, disk, Way::Write, data.len(), |dev| dev.write(lba, data))
}

/// [`BlockDev::write_many`] of the device itself at place `disk` of the list: one request.
pub fn write_many(dev: &mut dyn BlockDev, disk: usize, base: u64, parts: &[(u64, &[u8])]) -> Result<()> {
    let bytes = parts.iter().map(|(_, data)| data.len()).sum();
    counted(dev, disk, Way::Write, bytes, |dev| dev.write_many(base, parts))
}

/// `/proc/diskstats` in the Linux layout: number and name, then requests, merged ones (none), sectors and
/// milliseconds for reading and for writing, requests under way (one at a time, over when this is read),
/// milliseconds the disk was busy, and the same weighted.
pub fn text() -> Option<String> {
    let mut s = crate::trybuf::Text::new();
    for (i, d) in COUNTED.iter().enumerate() {
        let name = d.name.lock();
        if name.is_empty() {
            continue;
        }
        let of = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let ms = |ticks: u64| crate::acct::ns(ticks) / 1_000_000;
        let (reading, writing) = (ms(of(&d.ticks[0])), ms(of(&d.ticks[1])));
        let busy = reading + writing;
        let _ = write!(s, "{MAJOR:>4} {i:>7} {name}");
        let _ = write!(s, " {} 0 {} {reading}", of(&d.done[0]), of(&d.bytes[0]) / SECTOR);
        let _ = write!(s, " {} 0 {} {writing}", of(&d.done[1]), of(&d.bytes[1]) / SECTOR);
        let _ = writeln!(s, " 0 {busy} {busy}");
    }
    s.done()
}
