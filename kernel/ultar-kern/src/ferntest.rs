//! Remote hardware test (`ultar/ferntest` on a start partition): a test computer started straight
//! into Ultar comes back by itself and leaves its record behind.
//!
//! When the file is on a FAT start partition (any of them: beside Windows the disk has two), the kernel
//! * arms the restart deadline ([`crate::apic::arm_deadline`]): after the seconds in the file
//!   (60 to [`LAENGSTE_S`], default 300) the machine switches itself off with the clock alarm set a minute ahead
//!   ([`ende`]; `kalt` in the file: cold restart instead) – the firmware then starts its first boot
//!   entry again (on server3: Ubuntu), even when nothing in Ultar answers; the timer interrupt does
//!   this, and [`tick`] does the same from the kernel's loops in case the timer interrupt does not;
//! * writes its log into `ultar/kernlog.txt` on that partition every 10 seconds ([`tick`], kernel
//!   only: no file system of the system or data partition is needed). The operator creates that file
//!   beforehand with the room it may fill (FAT files are only overwritten in place);
//! * starts a small shell loop (when the system has one) that copies devices, network and services
//!   to `/data/ultar/ferntest/`;
//! * runs the operator's check script `ultar/pruefung.sh` once, when a start partition has it
//!   ([`pruefung`]): as root with every right, its output in `/data/ultar/ferntest/pruefung.txt`. Since
//!   OFFEN-PLAN 5.1 the developer's SSH session (uid 851) has no rights and no system bus, so joining
//!   a WLAN, starting apps (`ulaunch`), the browser engine and `ultar-ctl` are checked this way – never
//!   by making the release image's session stronger.
//!
//! A test run never needs a hand at the machine (while the deadline is armed):
//! * Ctrl+Alt+Del three times within 5 s ([`taste`], [`usb_bericht`]) ends the run in order from [`tick`]: record,
//!   `ende.txt`, file systems settled, then [`ende`]. The keys are seen where the kernel receives them, before any
//!   program, so a locked screen or a compositor that hangs does not matter;
//! * switching off ([`statt_aus`]) and a kernel stop ([`nach_absturz`], [`vor_halt`]) end in [`ende`] too;
//! * [`uhr`], from every core's timer interrupt, ends the test when the kernel's loops have not come by for
//!   [`HERZ_MS`], when the ordered end hangs, or when the restart itself does.
//!
//! Only a laboratory kernel does this (cargo feature `ferntest`): this file is compiled only with the
//! feature. The shipped kernel gets `ferntest_off.rs` instead and never looks at the file. Without the file nothing of this happens. It is written by the operator from the other system on
//! the same disk; it never comes with an image.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Where the operator asks for the test (relative to a FAT start partition).
const FLAG: &str = "ultar/ferntest";
/// The mark of a laboratory kernel in the kernel file: `tools/release/check-kern-ferntest.sh` refuses a
/// kernel that carries it for the system tree and the release (OFFEN-PLAN 7.1b).
pub static KENNUNG: [u8; 25] = *b"ULTAR-KENNUNG:FERNTEST=AN";
/// The log file on that partition (created by the operator with its size).
const LOG: &str = "ultar/kernlog.txt";
/// Shell of the image (busybox `sh`).
const SHELL: &str = "/bin/sh";
/// The copy loop: records into the data partition, written whole and then renamed.
const LOOP: &str = "d=/data/ultar/ferntest; mkdir -p $d; i=0; \
while true; do i=$((i+1)); \
for f in protokoll geraet anzeige firewall boot_slot sicherheit; do cat /proc/ultar/$f > $d/$f.tmp 2>&1; mv $d/$f.tmp $d/$f.txt; done; \
echo \"$i $(cat /proc/uptime)\" > $d/lauf.txt; sync; sleep 10; done";

/// The operator's check script (relative to a FAT start partition), see [`pruefung`].
const SKRIPT: &str = "ultar/pruefung.sh";
/// Longest check script taken: it travels to the shell as one argument.
const SKRIPT_MAX: usize = 16 * 1024;
/// Runs the script (`$1`) and appends its output, with start, end and exit code, to a file the
/// developer session can read while it runs (directory 0755, file 0644).
const SKRIPT_LAUF: &str = "d=/data/ultar/ferntest; umask 022; mkdir -p $d; f=$d/pruefung.txt; \
echo \"start $(cat /proc/uptime)\" > $f; sh -c \"$1\" pruefung >> $f 2>&1; \
echo \"ende rc=$? $(cat /proc/uptime)\" >> $f; sync";

/// Uptime (ms) at which the test restarts the machine; 0 = no test.
static DEADLINE: AtomicU64 = AtomicU64::new(0);
/// Uptime (ms) of the last log copy.
static LAST: AtomicU64 = AtomicU64::new(0);
/// Uptime (ms) of the last copy into the firmware variables.
static LAST_EFI: AtomicU64 = AtomicU64::new(0);
/// Seconds from the flag file as the firmware read it at start (0 = none).
static EARLY_SECS: AtomicU64 = AtomicU64::new(0);
/// `noiommu` in the flag file: DMA protection stays off (to tell a VT-d fault from a driver fault).
static NO_IOMMU: AtomicBool = AtomicBool::new(false);
/// `kalt` in the flag file: the test ends with a cold restart instead of power-off with the clock alarm.
static KALT: AtomicBool = AtomicBool::new(false);
/// Longest deadline: 80 hours, room for the 72 h endurance run (OFFEN-PLAN 7.32) and its evaluation.
const LAENGSTE_S: u64 = 80 * 3600;
/// Seconds from power-off to the clock alarm that starts the machine again.
const WECKER_S: u32 = 60;
/// So long the kernel's loops may stay away from [`tick`] (shorter in emulator tests, `ULTAR_FERNTEST_HERZ_S`).
const HERZ_MS: u64 = 1000
    * match option_env!("ULTAR_FERNTEST_HERZ_S") {
        Some(s) => zahl(s.as_bytes()),
        None => 600,
    };
/// Presses of Ctrl+Alt+Del that end the test, all within [`FOLGE_MS`].
const FOLGE_MS: u64 = 5_000;
/// So long the ordered end after the keys may take before [`uhr`] restarts the machine.
const ORDNUNG_MS: u64 = 20_000;
/// Uptime (ms) of the last [`tick`].
static HERZ: AtomicU64 = AtomicU64::new(0);
/// Uptime (ms) of the third press; 0 = none.
static ABBRUCH: AtomicU64 = AtomicU64::new(0);
/// Uptime (ms) of the last press and of the one before.
static DRUCK: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Keys held: bits 0/1 Ctrl left/right, 2/3 Alt left/right, 4 Del.
static GEHALTEN: AtomicU64 = AtomicU64::new(0);
/// Uptime (ms) at which [`ende`] began; 0 = not yet.
static ENDE: AtomicU64 = AtomicU64::new(0);
/// The firmware path of the flag file (read before the kernel takes over the machine).
pub const EFI_PATH: &str = "\\ultar\\ferntest";
/// Vendor GUID of the record variables `UltarKernLog0..2`.
const LOG_GUID: crate::efi::Guid = crate::efi::Guid(0x6f2a_6c10, 0x8a1e, 0x4c3a, [0x9a, 0x51, 0x0b, 0x5e, 0x7a, 0x11, 0xc0, 0xde]);
/// Bytes per record variable (firmwares limit a variable's size).
const EFI_CHUNK: usize = 7000;

/// A decimal number at build time.
const fn zahl(s: &[u8]) -> u64 {
    let (mut i, mut v) = (0, 0);
    while i < s.len() {
        v = v * 10 + (s[i] - b'0') as u64;
        i += 1;
    }
    v
}

/// Seconds until the restart, from the flag file's first number.
fn seconds(text: &[u8]) -> u64 {
    core::str::from_utf8(text)
        .ok()
        .and_then(|s| s.split_whitespace().next())
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(300)
        .clamp(60, LAENGSTE_S)
}

/// The flag file as the firmware read it from the start partition (before the drivers): the test
/// then works even when no disk of Ultar can be read.
pub fn frueh(text: &[u8]) {
    EARLY_SECS.store(seconds(text), Ordering::Relaxed);
    let words = core::str::from_utf8(text).unwrap_or("");
    NO_IOMMU.store(words.split_whitespace().any(|w| w == "noiommu"), Ordering::Relaxed);
    KALT.store(words.split_whitespace().any(|w| w == "kalt"), Ordering::Relaxed);
}

/// The end of the test: power-off with the clock alarm (the firmware then sees every disk as after
/// switching on), or the cold restart (`kalt`).
pub fn ende() -> ! {
    // no printing here: the timer interrupt calls this, perhaps while the console lock is held
    if ENDE.swap(crate::arch::uptime_ms().max(1), Ordering::SeqCst) != 0 {
        // the end had begun and did not come to its restart (a fault on the way, another core): the chipset's reset
        crate::power::neustart()
    }
    if KALT.load(Ordering::Relaxed) {
        crate::power::neustart_kalt()
    }
    crate::power::aus_mit_wecker(WECKER_S)
}

/// Whether the machine has to come back by itself: a deadline runs, or the flag file asked for one.
fn scharf() -> bool {
    DEADLINE.load(Ordering::Relaxed) != 0 || EARLY_SECS.load(Ordering::Relaxed) != 0
}

/// Before every power-off (`power::aus`): a machine that is off stays off until someone presses its button, so
/// during a test the end of the test takes its place. Returns without a test.
pub fn statt_aus() {
    if scharf() {
        crate::kprintln!("[ferntest] Ausschalten waehrend der Frist: stattdessen das Ende des Tests");
        log_now();
        ende()
    }
}

/// Before the kernel halts for good (a refused start, a stop inside a stop): restart during a test.
pub fn vor_halt() {
    if scharf() {
        crate::power::neustart()
    }
}

/// A key at the i8042 or of a virtual keyboard (Linux key code), before any program gets it.
pub fn taste(code: u16, unten: bool) {
    let bit = match code {
        29 => 1,
        97 => 2,
        56 => 4,
        100 => 8,
        111 => 16,
        _ => return,
    };
    if !unten {
        GEHALTEN.fetch_and(!bit, Ordering::Relaxed);
        return;
    }
    // a held key repeats: only the first report of Del is a press
    let vorher = GEHALTEN.fetch_or(bit, Ordering::Relaxed);
    if bit == 16 && vorher & 16 == 0 && vorher & 3 != 0 && vorher & 12 != 0 {
        druck();
    }
}

/// A boot report of a USB keyboard (`alt`: the one before), before any program gets its keys.
pub fn usb_bericht(alt: &[u8; 8], neu: &[u8; 8]) {
    const ENTF: u8 = 0x4c;
    if neu[0] & 0x11 != 0 && neu[0] & 0x44 != 0 && neu[2..].contains(&ENTF) && !alt[2..].contains(&ENTF) {
        druck();
    }
}

/// Ctrl+Alt+Del was pressed: the third time within [`FOLGE_MS`] asks for the end of the test. Only
/// atomics: the timer interrupt comes here with the drivers' locks held.
fn druck() {
    if DEADLINE.load(Ordering::Relaxed) == 0 {
        return;
    }
    let jetzt = crate::arch::uptime_ms().max(1);
    let letzter = DRUCK[0].swap(jetzt, Ordering::Relaxed);
    let vorletzter = DRUCK[1].swap(letzter, Ordering::Relaxed);
    if vorletzter != 0 && jetzt.saturating_sub(vorletzter) <= FOLGE_MS {
        let _ = ABBRUCH.compare_exchange(0, jetzt, Ordering::Relaxed, Ordering::Relaxed);
    }
}

/// The ordered end after the keys, from [`tick`]: record, result, file systems, end. [`uhr`] watches it.
fn abbruch() -> ! {
    // not a second time should anything below come back to `tick`
    DEADLINE.store(u64::MAX, Ordering::Relaxed);
    let s = crate::arch::uptime_ms() / 1000;
    crate::kprintln!("[ferntest] Strg+Alt+Entf dreimal: Lauf nach {s} s beendet");
    log_now();
    if crate::fs::stat("/data/ultar/ferntest").is_some() {
        crate::fs::write_file("/data/ultar/ferntest/ende.txt", alloc::format!("tasten {s}\n").into_bytes());
    }
    crate::fs::sync_all();
    crate::fs::settle_all();
    crate::kprintln!("[ferntest] Dateisysteme abgeschlossen");
    log_now();
    ende()
}

/// From the timer interrupt of every core, also of one that waits for a disk: the end of the test when
/// nobody else brings it. Only atomics until then.
pub fn uhr() {
    let frist = DEADLINE.load(Ordering::Relaxed);
    if frist == 0 {
        return;
    }
    let jetzt = crate::arch::uptime_ms();
    let seit = |t: &AtomicU64| match t.load(Ordering::Relaxed) {
        0 => 0,
        t => jetzt.saturating_sub(t),
    };
    if ENDE.load(Ordering::Relaxed) != 0 {
        // the firmware's restart hangs on another core
        if seit(&ENDE) > ORDNUNG_MS {
            crate::power::neustart()
        }
        return;
    }
    if seit(&HERZ) > HERZ_MS || seit(&ABBRUCH) > ORDNUNG_MS || jetzt.saturating_sub(frist) > ORDNUNG_MS {
        ende()
    }
}

/// DMA protection off for this test start?
pub fn noiommu() -> bool {
    NO_IOMMU.load(Ordering::Relaxed)
}

/// Right after the timer is set up: the restart deadline of a flag the firmware read.
pub fn armieren() {
    let secs = EARLY_SECS.load(Ordering::Relaxed);
    if secs > 0 && DEADLINE.load(Ordering::Relaxed) == 0 {
        HERZ.store(crate::arch::uptime_ms().max(1), Ordering::Relaxed);
        crate::apic::arm_deadline(secs * 1000);
        DEADLINE.store(crate::arch::uptime_ms() + secs * 1000, Ordering::Relaxed);
    }
}

/// Called once at start, after the file systems are mounted.
pub fn starten() {
    core::hint::black_box(&KENNUNG);
    // `spur:<word>` in the flag file: failing system calls of processes whose name holds the word
    // (`spur:` alone: of every process) go into the kernel log – the record of a test without console
    if let Some(text) = crate::fs::fat_read_any(FLAG) {
        if let Some(w) = core::str::from_utf8(&text).unwrap_or("").split_whitespace().find_map(|w| w.strip_prefix("spur:")) {
            crate::syscall::trace_errors(Some(w));
        }
    }
    let secs = match EARLY_SECS.load(Ordering::Relaxed) {
        0 => {
            let Some(text) = crate::fs::fat_read_any(FLAG) else { return };
            let words = core::str::from_utf8(&text).unwrap_or("");
            KALT.store(words.split_whitespace().any(|w| w == "kalt"), Ordering::Relaxed);
            seconds(&text)
        }
        s => s,
    };
    if DEADLINE.load(Ordering::Relaxed) == 0 {
        HERZ.store(crate::arch::uptime_ms().max(1), Ordering::Relaxed);
        crate::apic::arm_deadline(secs * 1000);
        DEADLINE.store(crate::arch::uptime_ms() + secs * 1000, Ordering::Relaxed);
    }
    let wie = if KALT.load(Ordering::Relaxed) { "cold restart" } else { "power off, clock alarm" };
    crate::kprintln!("[ferntest] end in {secs} s ({wie}), log in {LOG}");
    log_now();
    if crate::fs::stat(SHELL).is_none() {
        return;
    }
    let envp: Vec<String> = ["PATH=/usr/bin:/bin:/usr/sbin:/sbin", "HOME=/root", "LANG=C.UTF-8", "ULTAR_KERN=1"]
        .iter()
        .map(|s| String::from(*s))
        .collect();
    let argv = alloc::vec![String::from("sh"), String::from("-c"), String::from(LOOP)];
    if let Err(e) = crate::proc::spawn_hintergrund(SHELL, argv, envp.clone(), crate::isolation::rights::Rights::ALL, None) {
        crate::kprintln!("[ferntest] no record loop: {e}");
    }
    pruefung(envp);
}

/// The operator's check script `ultar/pruefung.sh` from a start partition, once, in the background:
/// as root with every right (like the record loop), the output in `/data/ultar/ferntest/pruefung.txt`.
/// The script waits itself for what it needs (e.g. `/run/ultar/bus/desktop.sock`). Only the
/// laboratory kernel has this; whoever can write the start partition can also exchange the kernel.
fn pruefung(envp: Vec<String>) {
    let Some(text) = crate::fs::fat_read_any(SKRIPT) else { return };
    let Ok(text) = core::str::from_utf8(&text) else {
        crate::kprintln!("[ferntest] {SKRIPT}: not UTF-8, not run");
        return;
    };
    if text.len() > SKRIPT_MAX || text.contains('\0') {
        crate::kprintln!("[ferntest] {SKRIPT}: {} bytes (at most {SKRIPT_MAX}, no NUL), not run", text.len());
        return;
    }
    let argv = alloc::vec![String::from("sh"), String::from("-c"), String::from(SKRIPT_LAUF), String::from("pruefung-lauf"), String::from(text)];
    match crate::proc::spawn_hintergrund(SHELL, argv, envp, crate::isolation::rights::Rights::ALL, None) {
        Ok(pid) => crate::kprintln!("[ferntest] {SKRIPT} ({} bytes) runs as root, pid {pid}, output /data/ultar/ferntest/pruefung.txt", text.len()),
        Err(e) => crate::kprintln!("[ferntest] {SKRIPT} not started: {e}"),
    }
}

/// The kernel log into the prepared file on the start partition.
fn log_now() {
    let now = crate::arch::uptime_ms();
    LAST.store(now, Ordering::Relaxed);
    let mut v = alloc::format!("uptime_ms {now}\n").into_bytes();
    crate::klog::dump(|b| v.extend_from_slice(b));
    let on_disk = crate::fs::fat_overwrite(LOG, &v).is_some();
    // no start partition of Ultar to write (its disk does not work): the firmware keeps the record
    if !on_disk && now.saturating_sub(LAST_EFI.load(Ordering::Relaxed)) >= 60_000 {
        LAST_EFI.store(now, Ordering::Relaxed);
        to_firmware(&v);
    }
}

/// The last part of the record into three firmware variables (`UltarKernLog0..2`).
fn to_firmware(v: &[u8]) {
    let tail = &v[v.len().saturating_sub(3 * EFI_CHUNK)..];
    let rt = crate::efi::runtime();
    // SAFETY: the firmware's runtime code runs with the kernel's page table and interrupts off (as
    // the restart does); the previous page table and interrupt state are restored afterwards.
    unsafe {
        let flags: u64;
        core::arch::asm!("pushfq; pop {}", out(reg) flags);
        core::arch::asm!("cli");
        let cr3: u64;
        core::arch::asm!("mov {}, cr3", out(reg) cr3);
        let k = crate::paging::kernel_pml4();
        if k != 0 {
            core::arch::asm!("mov cr3, {}", in(reg) k);
        }
        for (i, part) in tail.chunks(EFI_CHUNK).enumerate() {
            let name = alloc::format!("UltarKernLog{i}");
            let _ = crate::efi::set_variable(rt, &name, &LOG_GUID, part);
        }
        core::arch::asm!("mov cr3, {}", in(reg) cr3);
        if flags & (1 << 9) != 0 {
            core::arch::asm!("sti");
        }
    }
}

/// Core (number + 1) that handles a kernel stop during the test; 0 = none yet.
static ABSTURZ: AtomicU64 = AtomicU64::new(0);

/// The kernel stopped (exception in the kernel, panic) while a test is armed: the record goes into
/// the firmware variables once, then the test ends as usual ([`ende`]) – the machine comes back
/// instead of standing with the stop message until someone presses the power button. Without a test
/// this returns and the caller halts. A second stop on the same core (while saving the record) ends
/// the test at once; other cores halt in their caller.
pub fn nach_absturz() {
    if !scharf() {
        return;
    }
    let ich = crate::percpu::id() as u64 + 1;
    match ABSTURZ.compare_exchange(0, ich, Ordering::SeqCst, Ordering::SeqCst) {
        Ok(_) => {
            let mut v = alloc::format!("uptime_ms {} (kernel stop)\n", crate::arch::uptime_ms()).into_bytes();
            crate::klog::dump(|b| v.extend_from_slice(b));
            to_firmware(&v);
            ende()
        }
        Err(c) if c == ich => ende(),
        Err(_) => {}
    }
}

/// From the kernel's loops (process loop, start page, console): the log every 10 s and the restart
/// when the time is over. Cheap when no test runs.
pub fn tick() {
    let deadline = DEADLINE.load(Ordering::Relaxed);
    if deadline == 0 {
        return;
    }
    let now = crate::arch::uptime_ms();
    HERZ.store(now.max(1), Ordering::Relaxed);
    if ABBRUCH.load(Ordering::Relaxed) != 0 {
        abbruch()
    }
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) >= 10_000 {
        log_now();
        befehl();
    }
    if now > deadline {
        LAST_EFI.store(0, Ordering::Relaxed);
        if !KALT.load(Ordering::Relaxed) {
            crate::kprintln!("[ferntest] power off, clock alarm in {WECKER_S} s");
        }
        log_now();
        ende();
    }
}

/// A command of the check script for the kernel (`/data/ultar/ferntest/befehl`, written by
/// `pruefung.sh` as root): read every 10 s with the log, removed when taken. Only what the console
/// offers to check a recovery path on real hardware – `iommu stopp <bb:dd.f|vvvv:dddd> [sturm|fest]`
/// (HW-11, OFFEN-PLAN 7.31 H2); anything else is logged and dropped. Laboratory kernel only.
fn befehl() {
    const DATEI: &str = "/data/ultar/ferntest/befehl";
    let Some(text) = crate::fs::read_all(DATEI) else { return };
    crate::fs::unlink(DATEI);
    let line = core::str::from_utf8(&text).unwrap_or("").trim();
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        ["iommu", "stopp", dev, rest @ ..] if rest.len() <= 1 => {
            crate::kprintln!("[ferntest] befehl: {line}");
            crate::start::iommu_stopp(dev, rest.first().copied().unwrap_or("sturm"));
        }
        _ => crate::kprintln!("[ferntest] befehl verworfen (nur `iommu stopp`): {line}"),
    }
}
