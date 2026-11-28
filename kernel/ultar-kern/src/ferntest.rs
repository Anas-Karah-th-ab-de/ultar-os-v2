//! Remote hardware test (`ultar/ferntest` on a start partition): a test computer started straight
//! into Ultar comes back by itself and leaves its record behind.
//!
//! When the file is on a FAT start partition (any of them: beside Windows the disk has two), the kernel
//! * arms the restart deadline ([`crate::apic::arm_deadline`]): after the seconds in the file
//!   (60…3600, default 300) the timer interrupt restarts the machine – the firmware then starts its
//!   first boot entry again (on server3: Ubuntu), even when nothing in Ultar answers; [`tick`] does
//!   the same from the kernel's loops in case the timer interrupt does not;
//! * writes its log into `ultar/kernlog.txt` on that partition every 10 seconds ([`tick`], kernel
//!   only: no file system of the system or data partition is needed). The operator creates that file
//!   beforehand with the room it may fill (FAT files are only overwritten in place);
//! * starts a small shell loop (when the system has one) that copies devices, network and services
//!   to `/data/ultar/ferntest/`.
//!
//! Without the file nothing of this happens. It is written by the operator from the other system on
//! the same disk; it never comes with an image.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

/// Where the operator asks for the test (relative to a FAT start partition).
const FLAG: &str = "ultar/ferntest";
/// The log file on that partition (created by the operator with its size).
const LOG: &str = "ultar/kernlog.txt";
/// Shell of the image (busybox `sh`).
const SHELL: &str = "/bin/sh";
/// The copy loop: records into the data partition, written whole and then renamed.
const LOOP: &str = "d=/data/ultar/ferntest; mkdir -p $d; i=0; \
while true; do i=$((i+1)); \
for f in protokoll geraet anzeige firewall boot_slot sicherheit; do cat /proc/ultar/$f > $d/$f.tmp 2>&1; mv $d/$f.tmp $d/$f.txt; done; \
echo \"$i $(cat /proc/uptime)\" > $d/lauf.txt; sync; sleep 10; done";

/// Uptime (ms) at which the test restarts the machine; 0 = no test.
static DEADLINE: AtomicU64 = AtomicU64::new(0);
/// Uptime (ms) of the last log copy.
static LAST: AtomicU64 = AtomicU64::new(0);

/// Seconds until the restart, from the flag file's first number.
fn seconds(text: &[u8]) -> u64 {
    core::str::from_utf8(text)
        .ok()
        .and_then(|s| s.split_whitespace().next())
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(300)
        .clamp(60, 3600)
}

/// Called once at start, after the file systems are mounted.
pub fn starten() {
    let Some(text) = crate::fs::fat_read_any(FLAG) else { return };
    let secs = seconds(&text);
    crate::apic::arm_deadline(secs * 1000);
    DEADLINE.store(crate::arch::uptime_ms() + secs * 1000, Ordering::Relaxed);
    crate::kprintln!("[ferntest] restart in {secs} s, log in {LOG}");
    log_now();
    if crate::fs::stat(SHELL).is_none() {
        return;
    }
    let envp: Vec<String> = ["PATH=/usr/bin:/bin:/usr/sbin:/sbin", "HOME=/root", "LANG=C.UTF-8", "ULTAR_KERN=1"]
        .iter()
        .map(|s| String::from(*s))
        .collect();
    let argv = alloc::vec![String::from("sh"), String::from("-c"), String::from(LOOP)];
    if let Err(e) = crate::proc::spawn_hintergrund(SHELL, argv, envp) {
        crate::kprintln!("[ferntest] no record loop: {e}");
    }
}

/// The kernel log into the prepared file on the start partition.
fn log_now() {
    let now = crate::arch::uptime_ms();
    LAST.store(now, Ordering::Relaxed);
    let mut v = alloc::format!("uptime_ms {now}\n").into_bytes();
    crate::klog::dump(|b| v.extend_from_slice(b));
    let _ = crate::fs::fat_overwrite(LOG, &v);
}

/// From the kernel's loops (process loop, start page, console): the log every 10 s and the restart
/// when the time is over. Cheap when no test runs.
pub fn tick() {
    let deadline = DEADLINE.load(Ordering::Relaxed);
    if deadline == 0 {
        return;
    }
    let now = crate::arch::uptime_ms();
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) >= 10_000 {
        log_now();
    }
    if now > deadline {
        log_now();
        crate::power::neustart();
    }
}
