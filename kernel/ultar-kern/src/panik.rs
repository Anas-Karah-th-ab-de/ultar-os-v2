//! Kernel stop (SECURITY-AUDIT K-08): what happens after a panic, a kernel exception or damaged
//! kernel memory (`main.rs::stop`, `arch.rs::fault`, `trap.rs`).
//!
//! 1. **Every other core is halted** ([`eintritt`]): a non-maskable interrupt to all other cores
//!    (`nmi_an_andere`); each one parks in [`parken`] with interrupts off and never returns, so
//!    no core goes on changing data (disks, page tables) while the machine is in an unknown state.
//!    The stopping core waits up to 200 ms for their answers and then checks that the timer of no
//!    other core runs any more (`apic::epoch` stands still): `[panik] N von N weiteren Kernen
//!    angehalten, Zeitgeber still`. A core that stops while another one already does parks too.
//! 2. **The record is kept in a firmware variable** ([`sichern`]): `UltarAbsturz` (vendor GUID
//!    [`GUID`], non-volatile, boot and runtime access), at most [`MAX`] bytes of text – a short header
//!    (time, uptime, core, slot, crashes in a row, version) and the kernel log around the stop (the
//!    stop's own lines first, then up to [`KONTEXT`] bytes before it). Only log text, the same the
//!    serial console shows: no memory dump, no registers beyond the stop line's addresses, no keys
//!    (the data key is wiped before the restart, `power.rs`). The variable is written from a stack of
//!    its own ([`STAPEL`]; a double fault runs on an 8-KiB IST stack) with the kernel's page table and
//!    interrupts off, only when no runtime call was interrupted (`im_aufruf`) and the kernel's page
//!    table exists (a stop before `paging::init` keeps no record: the firmware's runtime services
//!    faulted from there, `docs/integration/boot-ab.md`). A firmware that refuses the size gets the first
//!    [`KLEIN`] bytes.
//! 3. **Restart policy** ([`ende`]): a trial start of a new slot restarts at once (`bootslot::start_failed`)
//!    – it never counts as confirmed, the loader spends the attempt and falls back. Otherwise the machine
//!    restarts after [`wartezeit`] seconds (10; `ULTAR_PANIK_S` at build time for emulator tests). The
//!    [`SCHLEIFE`]-th stop in a row within 5 minutes of the start stays down instead (the watchdog is
//!    halted): no endless restart loop that wears the firmware's flash.
//! 4. **After the restart** the kernel reads the record in the firmware phase ([`firmware_phase`]),
//!    deletes it from the firmware store and keeps it for the running start: `/proc/ultar/absturz`
//!    (root `0400`, `perm.rs`) and the console command `absturz`; one line in the start log says that
//!    the last start ended with a stop. The next stop overwrites it (one record, the newest).
//!
//! A second stop on the stopping core while it handles the first (e.g. a fault in the firmware call)
//! restarts at once without a record; a third halts (the TCO watchdog then restarts the machine).

use crate::kprintln;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};

/// Name of the firmware variable.
const NAME: &str = "UltarAbsturz";
/// Vendor GUID of the record variable (only Ultar uses it).
const GUID: crate::efi::Guid = crate::efi::Guid(
    0x5b1f_3a7e,
    0x0c42,
    0x4d8b,
    [0xa1, 0x6e, 0x39, 0x52, 0x7d, 0xe0, 0x14, 0xc8],
);
/// Largest record (bytes): below the variable size every common firmware accepts.
pub const MAX: usize = 4096;
/// The record when the firmware refuses [`MAX`] bytes.
const KLEIN: usize = 1024;
/// Log bytes before the stop that go into the record.
const KONTEXT: usize = 1536;
/// Stops in a row (each within [`FRUEH_MS`] of its start) after which the machine stays down.
pub const SCHLEIFE: u32 = 3;
/// A stop this early after the start continues a series of stops.
const FRUEH_MS: u64 = 5 * 60 * 1000;
/// First line of every record (format version 1).
const KOPF: &str = "ULTAR-ABSTURZ 1\n";

/// Core (id + 1) that handles the stop; 0 = none.
static OWNER: AtomicUsize = AtomicUsize::new(0);
/// Stops on the owning core so far (a stop while handling a stop).
static TIEFE: AtomicU32 = AtomicU32::new(0);
/// Other cores that parked.
static PARKED: AtomicU32 = AtomicU32::new(0);
/// Other cores that were asked to park.
static ANDERE: AtomicU32 = AtomicU32::new(0);
/// The timers of the other cores stood still after the halt (checked once).
static STILL: AtomicBool = AtomicBool::new(false);
/// Log position where this stop's lines begin.
static MARK: AtomicU64 = AtomicU64::new(0);

/// The record of the previous start (read in the firmware phase) and its length.
static mut ALT: [u8; MAX] = [0; MAX];
static ALT_LEN: AtomicUsize = AtomicUsize::new(0);
/// Whether deleting it from the firmware store worked.
static ALT_GELOESCHT: AtomicBool = AtomicBool::new(false);
/// The record of this stop.
static mut NEU: [u8; MAX] = [0; MAX];

/// Stack of the owning core from [`ende`] on: enough for building the record and the firmware call.
#[repr(C, align(16))]
struct Stapel([u8; 64 * 1024]);
static mut STAPEL: Stapel = Stapel([0; 64 * 1024]);

/// Whether a kernel stop is under way (the halt NMI parks a core then, `trap.rs`).
pub fn aktiv() -> bool {
    OWNER.load(SeqCst) != 0
}

/// A core leaves the work for good: the halt NMI arrived, or it stopped while another core already
/// handles a stop. Interrupts off; non-maskable interrupts stay blocked (no `iret` follows).
pub fn parken() -> ! {
    // SAFETY: interrupts off on this core only.
    unsafe { core::arch::asm!("cli", options(nomem, nostack)) };
    PARKED.fetch_add(1, SeqCst);
    crate::arch::halt_forever()
}

/// Start of every trap (`trap.rs`): the halt NMI (vector 2) of a stop on another core parks this core.
pub fn bei_nmi(vector: u64) {
    if vector == 2 && aktiv() {
        parken()
    }
}

/// First step of every kernel stop, before its lines are printed: interrupts off, this core takes the
/// stop (or parks when another core has it), the other cores are halted and the console is free.
pub fn eintritt() {
    // SAFETY: interrupts off on this core only.
    unsafe { core::arch::asm!("cli", options(nomem, nostack)) };
    let ich = crate::percpu::id() + 1;
    match OWNER.compare_exchange(0, ich, SeqCst, SeqCst) {
        Ok(_) => {
            TIEFE.store(1, SeqCst);
        }
        Err(o) if o == ich => {
            // a stop while handling the stop (perhaps in the firmware call): no record, no waiting
            if TIEFE.fetch_add(1, SeqCst) == 1 {
                crate::console::panik_entsperren();
                kprintln!("[panik] erneuter Stopp waehrend des Stopps - Neustart ohne Protokoll");
                crate::power::neustart()
            }
            crate::arch::halt_forever()
        }
        Err(_) => parken(),
    }
    andere_anhalten();
    crate::console::panik_entsperren();
    MARK.store(crate::klog::stand(), SeqCst);
}

/// The kernel stop (`panik.rs`): a non-maskable interrupt to every other core (ICR delivery mode NMI,
/// shorthand "all excluding self"); it reaches a core also with its interrupts off. Nothing when no
/// other core was started (the local APIC may not even be set up yet).
fn nmi_an_andere() {
    if crate::apic::ONLINE.load(SeqCst) > 1 {
        crate::apic::icr(0, 0b100 << 8 | 1 << 14 | 0b11 << 18);
    }
}

/// The halt NMI to every other core; waits (bounded) for their answers and checks the timers.
fn andere_anhalten() {
    let andere = crate::apic::ONLINE.load(SeqCst).saturating_sub(1);
    ANDERE.store(andere, SeqCst);
    if andere == 0 {
        return;
    }
    nmi_an_andere();
    let t = crate::arch::uptime_ms();
    while PARKED.load(SeqCst) < andere && crate::arch::uptime_ms().saturating_sub(t) < 200 {
        crate::arch::pause();
    }
    // the other cores' timers count `epoch`; this core's interrupts are off: it must stand still
    let e = crate::apic::epoch();
    crate::arch::sleep_us(50_000);
    STILL.store(crate::apic::epoch() == e, SeqCst);
}

/// Seconds until the restart after a stop.
pub fn wartezeit() -> u64 {
    option_env!("ULTAR_PANIK_S")
        .and_then(|s| s.parse().ok())
        .unwrap_or(10)
}

/// The end of every kernel stop, after its lines were printed: record, then the restart policy.
/// Runs on [`STAPEL`] from here on.
pub fn ende() -> ! {
    // SAFETY: only the owning core gets here (`eintritt` parked every other one), once; the stack
    // it leaves is never used again.
    unsafe {
        let top =
            (core::ptr::addr_of!(STAPEL) as u64 + core::mem::size_of::<Stapel>() as u64) & !15;
        core::arch::asm!("mov rsp, {top}", "call {f}", "ud2", top = in(reg) top, f = sym ende_fest, options(noreturn))
    }
}

extern "C" fn ende_fest() -> ! {
    let andere = ANDERE.load(SeqCst);
    if andere > 0 {
        let p = PARKED.load(SeqCst).min(andere);
        kprintln!(
            "[panik] {p} von {andere} weiteren Kernen angehalten, Zeitgeber {}",
            if STILL.load(SeqCst) {
                "still"
            } else {
                "LAUFEN WEITER"
            }
        );
    }
    let folge = folge();
    sichern(folge);
    // laboratory remote test: its own record and end (ferntest.rs); returns in a shipped kernel
    crate::ferntest::nach_absturz();
    // a counted attempt of a new slot restarts at once: the loader spends it, never a confirmed start
    crate::bootslot::start_failed("kernel stop");
    if folge >= SCHLEIFE {
        kprintln!("[panik] {folge}. Stopp in Folge kurz nach dem Start - der Rechner bleibt stehen (Protokoll: `absturz` nach dem naechsten Einschalten)");
        crate::wachhund::stop();
        crate::arch::halt_forever()
    }
    let s = wartezeit();
    kprintln!("[panik] Neustart in {s} s");
    crate::arch::sleep_us(s * 1_000_000);
    crate::power::neustart()
}

/// Number of this stop in a series: one more than the previous start's record when that start
/// ended in a stop and this one comes early after the start (within an hour of the last one).
fn folge() -> u32 {
    if crate::arch::uptime_ms() >= FRUEH_MS {
        return 1;
    }
    // SAFETY: written only in the firmware phase, before any other core runs.
    let alt = unsafe { &(&*core::ptr::addr_of!(ALT))[..ALT_LEN.load(SeqCst)] };
    let Some((zeit, n)) = kopf(alt) else { return 1 };
    let jetzt = crate::syscall::epoch_secs();
    // both times from a set clock (after 2020) and far apart: not a series
    if zeit > 1_577_836_800 && jetzt > 1_577_836_800 && jetzt.abs_diff(zeit) > 3600 {
        return 1;
    }
    n.saturating_add(1)
}

/// Time and number in a series from a record's header.
fn kopf(rec: &[u8]) -> Option<(u64, u32)> {
    let kopf = &rec[..rec.len().min(512)];
    // the header is ASCII; the log after it may be cut inside a character
    let text = core::str::from_utf8(kopf)
        .unwrap_or_else(|e| core::str::from_utf8(&kopf[..e.valid_up_to()]).unwrap_or(""));
    let text = text.strip_prefix(KOPF)?;
    let wert = |k: &str| {
        text.lines()
            .take(10)
            .find_map(|l| l.strip_prefix(k)?.trim().parse::<u64>().ok())
    };
    Some((wert("zeit ")?, wert("folge ")?.min(1000) as u32))
}

/// Writes into a byte buffer without the heap; what does not fit is dropped.
struct Puffer<'a> {
    b: &'a mut [u8],
    n: usize,
}

impl Write for Puffer<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        Ok(())
    }
}

/// Builds the record into `NEU`; its length.
fn bauen(folge: u32) -> usize {
    // SAFETY: only the owning core builds the record, once.
    let buf: &mut [u8; MAX] = unsafe { &mut *core::ptr::addr_of_mut!(NEU) };
    let mut p = Puffer {
        b: &mut buf[..],
        n: 0,
    };
    let slot = crate::bootslot::slot().map_or("-", |s| s.letter());
    let _ = write!(
        p,
        "{KOPF}zeit {}\nlaufzeit_ms {}\nkern {}\nslot {slot}{}\nfolge {folge}\nversion {}\n--- protokoll ---\n",
        crate::syscall::epoch_secs(),
        crate::arch::uptime_ms(),
        crate::percpu::id(),
        if crate::bootslot::trial() { " probestart" } else { "" },
        env!("CARGO_PKG_VERSION"),
    );
    let mut n = p.n;
    // the stop's own lines take what is left after half the context; the context before them the rest
    let mark = MARK.load(SeqCst);
    let rest = MAX - n;
    let stopp =
        (crate::klog::stand().saturating_sub(mark) as usize).min(rest - (KONTEXT / 2).min(rest));
    let kontext = (rest - stopp).min(KONTEXT);
    let mut k = [0u8; KONTEXT];
    let kn = crate::klog::auszug(mark.saturating_sub(kontext as u64), mark, &mut k[..kontext]);
    // the context from the start of a line (when the ring held all of it, its first line is cut)
    let anfang = if kn == kontext {
        k[..kn]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(kn, |i| i + 1)
    } else {
        0
    };
    buf[n..n + kn - anfang].copy_from_slice(&k[anfang..kn]);
    n += kn - anfang;
    n += crate::klog::auszug(mark, mark + stopp as u64, &mut buf[n..n + stopp]);
    n
}

/// Keeps this stop's record in the firmware variable (see the module text for when it does not).
fn sichern(folge: u32) {
    if crate::paging::kernel_pml4() == 0 {
        kprintln!(
            "[panik] Absturzprotokoll nicht gesichert (Stopp vor dem Einrichten der Seitentabelle)"
        );
        return;
    }
    if im_aufruf() {
        kprintln!(
            "[panik] Absturzprotokoll nicht gesichert (ein Firmware-Aufruf wurde unterbrochen)"
        );
        return;
    }
    let n = bauen(folge);
    // SAFETY: `NEU` was just built; only this core runs.
    let rec: &[u8] = unsafe { &(&*core::ptr::addr_of!(NEU))[..n] };
    // SAFETY: the runtime call through `laufzeit` (kernel page table, interrupts off), with a valid
    // name, GUID and buffer; the other cores are halted, no other runtime call is under way.
    let ok = unsafe {
        laufzeit(|rt| {
            crate::efi::set_variable(rt, NAME, &GUID, rec)
                || crate::efi::set_variable(rt, NAME, &GUID, &rec[..n.min(KLEIN)])
        })
    };
    match ok {
        Some(true) => kprintln!("[panik] Absturzprotokoll gesichert ({n} Bytes, Firmware-Variable {NAME}, Folge {folge})"),
        _ => kprintln!("[panik] Absturzprotokoll NICHT gesichert (die Firmware nahm die Variable {NAME} nicht)"),
    }
}

/// Firmware phase of the start (boot services still there): the record of the previous start into
/// memory, then deleted from the firmware store.
// SAFETY: (caller) `st` is the system table the firmware passed, boot services not yet left.
pub unsafe fn firmware_phase(st: *mut crate::efi::SystemTable) {
    let rt = (*st).runtime;
    let alt = &mut *core::ptr::addr_of_mut!(ALT);
    if let Some(n) = crate::efi::get_variable(rt, NAME, &GUID, alt) {
        ALT_LEN.store(n.min(MAX), SeqCst);
        // a zero size deletes the variable (UEFI 2.10 §8.2.3)
        ALT_GELOESCHT.store(crate::efi::set_variable(rt, NAME, &GUID, &[]), SeqCst);
    }
}

/// One line in the start log when the previous start ended with a kernel stop.
pub fn melden() {
    let n = ALT_LEN.load(SeqCst);
    if n == 0 {
        return;
    }
    // SAFETY: written only in the firmware phase.
    let alt = unsafe { &(&*core::ptr::addr_of!(ALT))[..n] };
    let folge = kopf(alt).map_or(0, |(_, f)| f);
    kprintln!(
        "[boot] der letzte Start endete mit einem Kernstopp (Folge {folge}, {n} Bytes Protokoll{}) - lesen: `absturz` oder /proc/ultar/absturz",
        if ALT_GELOESCHT.load(SeqCst) { ", aus der Firmware geloescht" } else { "" }
    );
}

/// `/proc/ultar/absturz` and the console's `absturz`: the record of the previous start as text (control
/// characters other than line ends shown as `?`: the variable could have been written by another system),
/// or `-` when it ended without a stop.
pub fn text() -> alloc::string::String {
    let n = ALT_LEN.load(SeqCst);
    if n == 0 {
        return alloc::string::String::from("-\n");
    }
    // SAFETY: written only in the firmware phase.
    let alt = unsafe { &(&*core::ptr::addr_of!(ALT))[..n] };
    let mut s: alloc::string::String = alloc::string::String::from_utf8_lossy(alt)
        .chars()
        .map(|c| if c == '\n' || !c.is_control() { c } else { '?' })
        .collect();
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// Path of the record in `/proc` (root `0400`, `perm.rs`).
pub const PFAD: &str = "/proc/ultar/absturz";

/// Set while [`laufzeit`] runs a firmware call: a kernel stop that interrupts one does not call the
/// firmware again (its state is unknown) – it keeps no record then (`panik.rs`).
static IM_AUFRUF: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Whether a firmware runtime call made through [`laufzeit`] is under way (on any core).
fn im_aufruf() -> bool {
    IM_AUFRUF.load(core::sync::atomic::Ordering::SeqCst)
}

/// Runs `f` with the firmware's runtime services the way they need it after the start: interrupts
/// off and the kernel's page table (its 1:1 map holds the runtime regions; a process's address space
/// does not, `power.rs`); restores both afterwards. `None` when another call is under way (the
/// runtime services are not reentrant) or there are none.
// SAFETY: (caller) `f` calls only runtime services of the table it is given, with valid arguments.
unsafe fn laufzeit<R>(f: impl FnOnce(*mut crate::efi::RuntimeServices) -> R) -> Option<R> {
    use core::sync::atomic::Ordering::SeqCst;
    let rt = crate::efi::runtime();
    if rt.is_null()
        || IM_AUFRUF
            .compare_exchange(false, true, SeqCst, SeqCst)
            .is_err()
    {
        return None;
    }
    let flags: u64;
    core::arch::asm!("pushfq; pop {}; cli", out(reg) flags);
    let cr3: u64;
    core::arch::asm!("mov {}, cr3", out(reg) cr3);
    let k = crate::paging::kernel_pml4();
    if k != 0 && k != cr3 {
        core::arch::asm!("mov cr3, {}", in(reg) k);
    }
    let r = f(rt);
    if k != 0 && k != cr3 {
        core::arch::asm!("mov cr3, {}", in(reg) cr3);
    }
    IM_AUFRUF.store(false, SeqCst);
    if flags & (1 << 9) != 0 {
        core::arch::asm!("sti");
    }
    Some(r)
}
