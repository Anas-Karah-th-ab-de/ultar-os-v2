//! Probes of SMAP and SMEP (remediation plan 3.4 / K-06, `docs/integration/kernel-cpu-schutz.md`).
//!
//! `schutztest` asks the kernel (`prctl`, uid 0 only) to break the rule on purpose: read a page of
//! the caller without `stac` (SMAP), or call into an executable page of the caller (SMEP). With
//! the protection on, the processor raises a page fault; [`catch`] recognises the probe's own
//! instruction, lets it return "caught", and the kernel reports it and runs on. Without SMAP the
//! read succeeds and the probe says so (the test turns red). Without SMEP the kernel does not make
//! the call at all (that would run user code with the kernel's rights) and answers `ENODEV`.

use crate::trap::TrapFrame;
use core::sync::atomic::{AtomicU64, Ordering::SeqCst};

/// `prctl` options: probe SMAP / SMEP at the user address in the second argument. Result: 1 the
/// fault was caught, 0 the access went through (protection missing), or a negative error.
pub const PR_ULTAR_PROBE_SMAP: u64 = 0x554c_5220;
pub const PR_ULTAR_PROBE_SMEP: u64 = 0x554c_5221;

const EPERM: i64 = 1;
const EFAULT: i64 = 14;
const ENODEV: i64 = 19;
const READ: u64 = 1;
const CALL: u64 = 2;

core::arch::global_asm!(
    r#"
.global ultar_probe_read
.global ultar_probe_read_at
.global ultar_probe_call
.global ultar_probe_caught
ultar_probe_read:
ultar_probe_read_at:
    movzx eax, byte ptr [rdi]
    xor eax, eax
    ret
ultar_probe_call:
    call rdi
    xor eax, eax
    ret
ultar_probe_caught:
    mov eax, 1
    ret
"#
);

extern "sysv64" {
    fn ultar_probe_read(at: u64) -> u64;
    fn ultar_probe_call(at: u64) -> u64;
    static ultar_probe_read_at: u8;
    static ultar_probe_caught: u8;
}

/// The user address of the probe running now (0: none) and its kind.
static TARGET: AtomicU64 = AtomicU64::new(0);
static KIND: AtomicU64 = AtomicU64::new(0);
static ERR: AtomicU64 = AtomicU64::new(0);
/// One probe at a time.
static LOCK: spin::Mutex<()> = spin::Mutex::new(());

/// A page fault in kernel mode: if it is the running probe's, the probe returns "caught" and
/// `true` is returned (the fault is handled). Called from the trap handler.
pub fn catch(f: &mut TrapFrame) -> bool {
    let target = TARGET.load(SeqCst);
    // only a protection fault (bit 0: the page was present) of a kernel access (bit 2 clear)
    if target == 0 || f.err & 1 == 0 || f.err & 4 != 0 {
        return false;
    }
    let cr2: u64;
    // SAFETY: reading CR2 has no side effect.
    unsafe { core::arch::asm!("mov {}, cr2", out(reg) cr2) };
    let caught = core::ptr::addr_of!(ultar_probe_caught) as u64;
    match KIND.load(SeqCst) {
        READ if f.rip == core::ptr::addr_of!(ultar_probe_read_at) as u64 && cr2 == target => {
            f.rip = caught
        }
        // the fetch from the user page: return address of `call rdi` on the stack, dropped
        CALL if f.rip == target && cr2 == target && f.err & 0x10 != 0 => {
            f.rsp += 8;
            f.rip = caught;
        }
        _ => return false,
    }
    ERR.store(f.err, SeqCst);
    TARGET.store(0, SeqCst);
    true
}

/// The `prctl` options above.
pub fn prctl(option: u64, at: u64) -> Option<i64> {
    let kind = match option {
        PR_ULTAR_PROBE_SMAP => READ,
        PR_ULTAR_PROBE_SMEP => CALL,
        _ => return None,
    };
    if crate::cred::current().euid() != 0 {
        return Some(-EPERM);
    }
    // a present user page of the caller; for the call an executable one (else the fault would be NX's)
    let (present, user, exec) = user_rights(at);
    if !present || !user || (kind == CALL && !exec) {
        return Some(-EFAULT);
    }
    Some(probe(kind, at))
}

/// Runs one probe with interrupts off (the fault must come from this core's probe).
fn probe(kind: u64, at: u64) -> i64 {
    let flags: u64;
    // SAFETY: saves the flags and blocks interrupts on this core; restored below.
    unsafe { core::arch::asm!("pushfq; pop {}; cli", out(reg) flags) };
    let guard = LOCK.lock();
    let cr4: u64;
    // SAFETY: reading CR4 has no side effect.
    unsafe { core::arch::asm!("mov {}, cr4", out(reg) cr4) };
    let r = if kind == CALL && cr4 & (1 << 20) == 0 {
        // without SMEP the call would run user code with the kernel's rights
        -ENODEV
    } else {
        KIND.store(kind, SeqCst);
        TARGET.store(at, SeqCst);
        // SAFETY: `at` is a present user page of the caller (checked); a fault is caught by `catch`.
        let r = unsafe {
            if kind == READ {
                ultar_probe_read(at)
            } else {
                ultar_probe_call(at)
            }
        };
        TARGET.store(0, SeqCst);
        r as i64
    };
    drop(guard);
    if flags & (1 << 9) != 0 {
        // SAFETY: interrupts were on before.
        unsafe { core::arch::asm!("sti") };
    }
    let what = if kind == READ { "smap" } else { "smep" };
    match r {
        1 => crate::kprintln!("{}", crate::msg::probe_caught(what, at, ERR.load(SeqCst))),
        0 => crate::kprintln!("{}", crate::msg::probe_missing(what)),
        _ => {}
    }
    r
}

/// (present, user, executable) of `va` in the current address space.
fn user_rights(va: u64) -> (bool, bool, bool) {
    use crate::paging::{tabelle, ADDR_MASK, HUGE, NX, P, U};
    if va >= crate::paging::USER_TOP {
        return (false, false, false);
    }
    let mut t: u64;
    // SAFETY: reading CR3 has no side effect.
    unsafe { core::arch::asm!("mov {}, cr3", out(reg) t) };
    t &= ADDR_MASK;
    let (mut user, mut exec) = (true, true);
    for sh in [39u64, 30, 21, 12] {
        let e = tabelle(t)[((va >> sh) & 511) as usize];
        if e & P == 0 {
            return (false, false, false);
        }
        (user, exec) = (user && e & U != 0, exec && e & NX == 0);
        if sh == 12 || (sh != 39 && e & HUGE != 0) {
            break;
        }
        t = e & ADDR_MASK;
    }
    (true, user, exec)
}
