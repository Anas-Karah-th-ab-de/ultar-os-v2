//! Signale nach Linux-Art: Handler (sigaction), Masken, Zustellung über einen Rahmen auf dem Benutzerstapel
//! (rt_sigframe mit ucontext/siginfo/FPU-Zustand), rt_sigreturn, unterbrochene Systemaufrufe (EINTR/SA_RESTART).

use crate::proc::{self, Proc, Procs, State, Wait, PROCS};
use crate::trap::TrapFrame;
use stop::{stops, Kid, SIGSTOP};

pub mod stop;

pub const SIGINT: u64 = 2;
pub const SIGKILL: u64 = 9;
pub const SIGSEGV: u64 = 11;
pub const SIGPIPE: u64 = 13;
#[allow(dead_code)] // nothing uses it yet; kept, see docs/referenz/WARNUNGEN.md
pub const SIGTERM: u64 = 15;
pub const SIGCHLD: u64 = 17;
const SA_NOCLDSTOP: u64 = 1;
const SA_NOCLDWAIT: u64 = 2;
const SA_ONSTACK: u64 = 0x0800_0000;
const SA_RESTART: u64 = 0x1000_0000;
const SA_NODEFER: u64 = 0x4000_0000;
const SA_RESETHAND: u64 = 0x8000_0000;

fn bit(sig: u64) -> u64 {
    1u64 << (sig - 1)
}

/// Standardverhalten: ignorieren (true), sonst anhalten (`stop::stops`) oder beenden
fn default_ignores(sig: u64) -> bool {
    matches!(sig, 17 | 18 | 23 | 28)
}

/// Signal an einen Faden (`tid`) oder eine Gruppe (`tgid`, tid = 0) senden. Sperre `PROCS` wird gehalten.
pub fn send_locked(ps: &mut Procs, tgid: u64, tid: u64, sig: u64) -> bool {
    if sig == 0 || sig > 64 {
        return false;
    }
    stop::before(ps, tgid, sig);
    let Some(lead) = ps.iter().find(|p| p.tgid == tgid && !matches!(p.state, State::Zombie(_) | State::Dead)) else { return false };
    let (act, stopped) = (lead.g.sigact[sig as usize], lead.g.stop.on());
    // (nobody blocks, handles or ignores these two)
    let must = matches!(sig, SIGKILL | SIGSTOP);
    crate::waitkey::Key::signals(tgid).changed(crate::kernspeed::Src::Signal);
    // von allen Fäden gesperrt: nur vormerken (z. B. für signalfd, sigwait), keine Standardaktion. A signal for one
    // thread waits at that thread, whatever the others let through: a thread that takes such signals itself blocks them,
    // the rest of the program need not. glibc's raise()/abort() block every signal around tgkill and unblock afterwards –
    // the signal must then reach the caller, not the group's first thread (which may sleep in a futex for ever: the
    // program did not end after abort())
    let to = |p: &Proc| p.tgid == tgid && (tid == 0 || p.pid == tid) && !matches!(p.state, State::Zombie(_) | State::Dead);
    let blocked = |p: &Proc| p.sigmask & bit(sig) != 0;
    if !must && ps.iter().any(|p| to(p)) && ps.iter().filter(|p| to(p)).all(|p| blocked(p)) {
        if let Some(p) = ps.iter_mut().find(|p| to(p)) {
            p.pending |= bit(sig);
        }
        return true;
    }
    if !must && act.handler == 1 {
        return true;
    }
    if must || act.handler == 0 {
        if stops(sig) {
            if let Some(p) = ps.iter_mut().find(|p| to(p)) {
                p.g.stop.wish(sig);
                stop::settle(ps, tgid);
            }
            return true;
        }
        // (what ends a stopped process waits until it goes on, but for SIGKILL: as on Linux)
        if sig == SIGKILL || !default_ignores(sig) && !stopped {
            proc::kill_group(ps, tgid, sig as i32);
            return true;
        }
        if default_ignores(sig) {
            return true;
        }
    }
    // Empfänger: gewünschter Faden, sonst einer, der das Signal nicht sperrt
    let idx = ps
        .iter()
        .position(|p| p.tgid == tgid && (tid == 0 || p.pid == tid) && p.sigmask & bit(sig) == 0 && matches!(p.state, State::Ready | State::Blocked(_) | State::Running(_)))
        .or_else(|| ps.iter().position(|p| p.tgid == tgid && (tid == 0 || p.pid == tid) && matches!(p.state, State::Ready | State::Blocked(_) | State::Running(_))));
    let Some(i) = idx else { return false };
    let p = &mut ps[i];
    p.pending |= bit(sig);
    if p.sigmask & bit(sig) == 0 {
        interrupt(p, act.flags & SA_RESTART != 0);
    }
    true
}

/// Something became of the process `child`, a child of the process `parent`: `SIGCHLD`. `false`: the parent takes none of
/// its children that ended, as on Linux one that ignores the signal (it gets none then) or set `SA_NOCLDWAIT` (it does).
pub fn child_changed(ps: &mut Procs, parent: u64, child: u64, news: stop::News) -> bool {
    let lives = |p: &Proc| p.tgid == parent && !matches!(p.state, State::Zombie(_) | State::Dead);
    let waits = |p: &Proc| lives(p) && p.pending & bit(SIGCHLD) != 0;
    let Some(p) = ps.iter().find(|p| lives(p)) else { return true };
    let act = p.g.sigact[SIGCHLD as usize];
    let kid = ps.iter().find(|c| c.pid == child).map(|c| Kid::of(c, p, news));
    let ignored = act.handler == 1;
    if ignored || !matches!(news, stop::News::Ended(_)) && act.flags & SA_NOCLDSTOP != 0 {
        // (a thread of it that waits for the child looks again)
        crate::waitkey::Key::signals(parent).changed(crate::kernspeed::Src::Signal);
    } else {
        // (of the news of several children the signal tells the first: it waits once, as on Linux)
        let told = ps.iter().any(|p| waits(p));
        send_locked(ps, parent, 0, SIGCHLD);
        if let Some(p) = ps.iter_mut().find(|p| waits(p) && !told) {
            p.g.kid = kid;
        }
    }
    !ignored && act.flags & SA_NOCLDWAIT == 0
}

/// wartenden Faden für die Signalzustellung wecken (Systemaufruf endet mit EINTR oder wird wiederholt)
fn interrupt(p: &mut Proc, restart: bool) {
    let State::Blocked(w) = p.state else { return };
    // the handler goes first now, also before a call that is made again after it
    p.again = false;
    match w {
        _ if w.again() => {
            p.poll_dl = None;
            p.opening = None;
            // (such a wait keeps the number of its call in rax)
            if !restart || NEVER_AGAIN.contains(&p.frame.rax) {
                p.frame.rip += 2;
                // a write that already delivered part of its data reports that part
                let done = core::mem::take(&mut p.io_done);
                p.frame.rax = if done > 0 { done } else { (-4i64) as u64 };
            }
        }
        // (its call is done and has its result: the signal comes when it goes on)
        Wait::Vfork(_) | Wait::Brake(_) => return,
        _ => p.frame.rax = (-4i64) as u64,
    }
    p.make_ready();
}

/// Calls that end with `EINTR` whatever `SA_RESTART` says, as on Linux (signal(7)): poll, select, epoll_wait,
/// pselect6, ppoll, epoll_pwait, epoll_pwait2, and the wait for a signal (rt_sigtimedwait). A program whose handler only
/// sets a word and that looks at it when `select` returns waited on otherwise.
const NEVER_AGAIN: [u64; 8] = [7, 23, 128, 232, 270, 271, 281, 441];

/// The thread `p` is about to wait, and a signal came while it was on its way there: ready to look again after a
/// wake-up that was not for it, or running. Nobody ended the wait for that signal, so it ends here: as on Linux first the
/// look at what the call waits for, then the signal. Before, the handler ran, the call was made again, and
/// `alarm(1)` around a `poll` or `flock` ended nothing when the look after a second (`proc::recheck`) came in the
/// same pass (`weckertest`, 25.12.2026).
pub fn came_meanwhile(p: &mut Proc) {
    if let Some(act) = due_but_stops(p) {
        interrupt(p, act.flags & SA_RESTART != 0);
    }
}

/// As [`due`], but a signal that only stops the process ends no call: the thread stands still where it is, and a wait goes
/// on with it.
pub fn due_but_stops(p: &mut Proc) -> Option<proc::SigAct> {
    while let Some((sig, act)) = due(p) {
        if act.handler != 0 || !stops(sig) {
            return Some(act);
        }
        p.pending &= !bit(sig);
        p.g.stop.wish(sig);
    }
    None
}

/// The first signal that waits for the thread `p`, that its mask lets through and that is not ignored.
pub fn due(p: &Proc) -> Option<(u64, proc::SigAct)> {
    let ready = p.pending & !p.sigmask;
    if ready == 0 {
        return None;
    }
    (1..=64u64).filter(|s| ready & bit(*s) != 0).find_map(|s| {
        let act = p.g.sigact[s as usize];
        (act.handler != 1 && (act.handler != 0 || !default_ignores(s))).then_some((s, act))
    })
}

/// The signal mask at `mask` (`size` bytes) holds for the wait of the calling thread. The old one is back when the
/// call is over (`proc::syscall_done`) or, if a signal ended it, when its handler returns ([`deliver`]). A program
/// that blocks a signal everywhere but in such a wait never got it before: the mask was not looked at.
pub fn mask_for_wait(mask: u64, size: u64) -> Result<(), i64> {
    if size != 8 {
        return Err(-22); // EINVAL
    }
    let m = crate::syscall::get(mask, 8).and_then(|b| crate::le::u64_at(&b, 0)).ok_or(-14i64)?; // EFAULT
    crate::syscall::with(|p| {
        // (a call that is made again after a wait has it in force already)
        let now = p.sigmask;
        p.sus_mask.get_or_insert(now);
        p.sigmask = m & !(bit(SIGKILL) | bit(SIGSTOP));
    });
    Ok(())
}

/// Strg+C: SIGINT an alle Gruppen
pub fn interrupt_all() {
    let mut ps = PROCS.lock();
    for i in 0..ps.len() {
        if ps[i].pid == ps[i].tgid && !matches!(ps[i].state, State::Zombie(_) | State::Dead) {
            let g = ps[i].tgid;
            send_locked(&mut ps, g, 0, SIGINT);
        }
    }
}

fn r32(buf: &[u8], o: usize) -> u32 {
    let mut w = [0u8; 4];
    w.copy_from_slice(&buf[o..o + 4]);
    u32::from_le_bytes(w)
}
fn w64(buf: &mut [u8], o: usize, v: u64) {
    buf[o..o + 8].copy_from_slice(&v.to_le_bytes());
}
fn r64(buf: &[u8], o: usize) -> u64 {
    let mut w = [0u8; 8];
    w.copy_from_slice(&buf[o..o + 8]);
    u64::from_le_bytes(w)
}

const UC: usize = 8;
const UC_SIZE: usize = 304;
const INFO: usize = UC + UC_SIZE;
const FRAME: usize = INFO + 128;

/// The bytes of a signal frame (rt_sigframe): return address, ucontext (registers, mask, `uc_stack`,
/// the FPU state at `fx_addr`) and siginfo (with the address and code of a fault).
fn frame_bytes(f: &TrapFrame, restorer: u64, sig: u64, old_mask: u64, (alt, fault): (&proc::AltStack, Option<(u64, i32)>), fx_addr: u64) -> alloc::vec::Vec<u8> {
    let mut b = alloc::vec![0u8; FRAME];
    w64(&mut b, 0, restorer);
    let cr2 = fault.map_or(0, |x| x.0);
    // csgsfs as Linux: cs, gs, fs, ss – the code selector tells Wine whether 32-bit code was running
    let csgsfs = (f.cs & 0xffff) | ((crate::arch::user_segs()[2] as u64) << 32) | ((f.ss & 0xffff) << 48);
    let regs = [
        f.r8, f.r9, f.r10, f.r11, f.r12, f.r13, f.r14, f.r15, f.rdi, f.rsi, f.rbp, f.rbx, f.rdx, f.rax, f.rcx, f.rsp, f.rip, f.rflags, csgsfs, f.err, f.vector, old_mask, cr2,
    ];
    for (i, r) in regs.iter().enumerate() {
        w64(&mut b, UC + 40 + i * 8, *r);
    }
    w64(&mut b, UC + 224, fx_addr);
    w64(&mut b, UC + 296, old_mask);
    write_uc_stack(&mut b, alt, f.rsp);
    b[INFO..INFO + 4].copy_from_slice(&(sig as i32).to_le_bytes());
    if let Some((addr, code)) = fault {
        b[INFO + 8..INFO + 12].copy_from_slice(&code.to_le_bytes());
        w64(&mut b, INFO + 16, addr);
    }
    b
}

/// Offenes Signal zustellen: Rahmen auf den Benutzerstapel legen und `f` auf den Handler umstellen.
/// Liefert false, wenn nichts zuzustellen war. Bei Standardaktion „beenden“ wird die Gruppe beendet; hält das Signal sie an,
/// steht das danach in `p.g.stop`, und der Faden darf nicht weiterlaufen.
pub fn deliver(p: &mut Proc, f: &mut TrapFrame) -> Result<bool, i32> {
    if p.g.space.is_none() {
        return Ok(false);
    }
    let ready = p.pending & !p.sigmask;
    // the first that is not ignored; the ignored ones before it are gone with it
    let first = due(p);
    p.pending &= !(ready & first.map_or(u64::MAX, |(sig, _)| u64::MAX >> (64 - sig)));
    let Some((sig, act)) = first else {
        // (a wait may have ended without one, `stop::settle`: the mask of before it is back)
        p.sigmask = p.sus_mask.take().unwrap_or(p.sigmask);
        return Ok(false);
    };
    if act.handler == 0 && stops(sig) {
        p.g.stop.wish(sig);
        return Ok(false);
    }
    if act.handler == 0 {
        return Err(sig as i32);
    }
    // a handler outside the user half: `iretq` to an address that is not canonical raises #GP in the
    // kernel (it stopped the core: CI run 47696793166, sysfuzz). Linux lets the return fault and sends
    // SIGSEGV; here the group ends with SIGSEGV before the return.
    if act.handler >= crate::syscall::USER_TOP {
        return Err(SIGSEGV as i32);
    }
    let old_mask = p.sus_mask.take().unwrap_or(p.sigmask);
    let alt = p.altstack;
    let fault = p.fault.take().filter(|_| is_fault_signal(sig));
    // SA_ONSTACK: the handler runs on the alternate stack unless it already does (no red zone there)
    let use_alt = act.flags & SA_ONSTACK != 0 && alt.size != 0 && !on_stack(&alt, f.rsp);
    let mut sp = if use_alt { alt.sp + alt.size } else { f.rsp.wrapping_sub(128) };
    // Gleitkomma-/Vektorzustand wie im Rahmen (FXSAVE oder XSAVE-Standardformat), auf 64 Byte
    sp = (sp - crate::trap::FX_SIZE as u64) & !63;
    let fx_addr = sp;
    sp -= FRAME as u64;
    let frame = (sp & !15) - 8;
    let mut b = frame_bytes(f, act.restorer, sig, old_mask, (&alt, fault), fx_addr);
    name_sender(p, sig, &mut b[INFO..]);
    let sp_ok = {
        let space = p.space();
        proc::write_user(space, fx_addr, &f.fx) && proc::write_user(space, frame, &b)
    };
    if !sp_ok {
        return Err(SIGSEGV as i32);
    }
    if act.flags & SA_NODEFER == 0 {
        p.sigmask |= bit(sig);
    }
    p.sigmask |= act.mask;
    p.sigmask &= !(bit(SIGKILL) | bit(SIGSTOP));
    if act.flags & SA_RESETHAND != 0 {
        p.g.sigact[sig as usize] = Default::default();
    }
    if use_alt && alt.flags & SS_AUTODISARM != 0 {
        p.altstack = proc::AltStack::default();
    }
    enter_handler(f, act.handler, sig, frame);
    Ok(true)
}

/// Fills into the `siginfo` `b` which timer of the program or which child the signal `sig` that `p` takes tells of.
fn name_sender(p: &mut Proc, sig: u64, b: &mut [u8]) {
    if let Some(t) = crate::ptimer::taken(p.tgid, p.pid, sig) {
        t.fill_siginfo(b);
        p.pending |= if t.more { bit(sig) } else { 0 };
    }
    if let Some(kid) = (sig == SIGCHLD).then(|| p.g.kid.take()).flatten() {
        kid.siginfo(b);
    }
}

/// Stellt `f` auf den Handler um: Rahmen als Stapel, (sig, siginfo, ucontext) als Argumente, DF aus.
fn enter_handler(f: &mut TrapFrame, handler: u64, sig: u64, frame: u64) {
    f.rip = handler;
    f.rsp = frame;
    f.rdi = sig;
    f.rsi = frame + INFO as u64;
    f.rdx = frame + UC as u64;
    f.rax = 0;
    f.rflags &= !0x400; // DF
    // the handler is 64-bit code, also when the signal came while 32-bit code ran
    f.cs = crate::arch::UCODE;
    f.ss = crate::arch::UDATA;
}

/// Den vom Programm zurückgegebenen Sicherungsbereich so beschneiden, dass `fxrstor`/`xrstor` keinen #GP auslösen:
/// MXCSR-Reservebits, im XSAVE-Kopf nur eingeschaltete Zustände, Standardformat (XCOMP_BV = 0), Reserve null.
fn sanitize_fx(fx: &mut [u8; crate::trap::FX_SIZE]) {
    let mut m = [0u8; 4];
    m.copy_from_slice(&fx[24..28]);
    fx[24..28].copy_from_slice(&(u32::from_le_bytes(m) & 0xffff).to_le_bytes());
    let mut bv = [0u8; 8];
    bv.copy_from_slice(&fx[512..520]);
    fx[512..520].copy_from_slice(&(u64::from_le_bytes(bv) & crate::arch::xcr0()).to_le_bytes());
    fx[520..576].fill(0);
}

/// rt_sigreturn: Zustand aus dem ucontext zurückholen
pub fn sigreturn(p: &mut Proc, f: &mut TrapFrame) -> bool {
    let uc = f.rsp;
    let Some(space) = p.g.space.as_ref() else { return false };
    let Some(b) = proc::read_user(space, uc, UC_SIZE) else { return false };
    let g = |i: usize| r64(&b, 40 + i * 8);
    f.r8 = g(0);
    f.r9 = g(1);
    f.r10 = g(2);
    f.r11 = g(3);
    f.r12 = g(4);
    f.r13 = g(5);
    f.r14 = g(6);
    f.r15 = g(7);
    f.rdi = g(8);
    f.rsi = g(9);
    f.rbp = g(10);
    f.rbx = g(11);
    f.rdx = g(12);
    f.rax = g(13);
    f.rcx = g(14);
    f.rsp = g(15);
    f.rip = g(16);
    // the same for an instruction pointer the program put into its ucontext: no return there, the
    // caller ends the group with SIGSEGV (as Linux, whose faulting `iret` becomes SIGSEGV)
    if f.rip >= crate::syscall::USER_TOP {
        return false;
    }
    f.rflags = (g(17) & 0xcd5) | 0x202;
    // back into 32-bit code if the context says so (Wine resumes Windows code this way); any other
    // code selector means 64 bit. In compatibility mode the instruction pointer has 32 bits.
    f.cs = if g(18) & 0xffff == crate::arch::UCODE32 { crate::arch::UCODE32 } else { crate::arch::UCODE };
    if f.cs == crate::arch::UCODE32 && f.rip > u32::MAX as u64 {
        return false;
    }
    f.ss = crate::arch::UDATA;
    let fx = r64(&b, 224);
    if fx != 0 {
        if let Some(d) = proc::read_user(p.space(), fx, crate::trap::FX_SIZE) {
            f.fx.copy_from_slice(&d);
            sanitize_fx(&mut f.fx);
        }
    }
    p.sigmask = r64(&b, 296) & !(bit(SIGKILL) | bit(SIGSTOP));
    restore_altstack(p, &b, f.rsp);
    true
}

// ------------------------------------------------------------------ alternate signal stack

const SS_ONSTACK: u32 = 1;
const SS_DISABLE: u32 = 2;
const SS_AUTODISARM: u32 = 1 << 31;
/// Smallest alternate stack (`MINSIGSTKSZ`).
const MIN_ALT: u64 = 2048;

/// Whether `sp` lies on the alternate stack `alt`.
fn on_stack(alt: &proc::AltStack, sp: u64) -> bool {
    alt.size != 0 && sp > alt.sp && sp - alt.sp <= alt.size
}

/// The `ss_flags` the program reads back for `alt` while its stack pointer is `sp`.
fn ss_flags(alt: &proc::AltStack, sp: u64) -> u32 {
    if alt.size == 0 {
        SS_DISABLE
    } else if on_stack(alt, sp) {
        SS_ONSTACK
    } else {
        alt.flags & SS_AUTODISARM
    }
}

/// `uc_stack` of the ucontext (stack_t: sp, flags, size) at offset 16.
fn write_uc_stack(b: &mut [u8], alt: &proc::AltStack, sp: u64) {
    w64(b, UC + 16, alt.sp);
    b[UC + 24..UC + 28].copy_from_slice(&ss_flags(alt, sp).to_le_bytes());
    w64(b, UC + 32, alt.size);
}

/// rt_sigreturn puts back the alternate stack saved in `uc_stack` (as Linux' `restore_altstack`).
fn restore_altstack(p: &mut Proc, uc: &[u8], sp: u64) {
    let flags = r32(uc, 24);
    let (ss_sp, size) = (r64(uc, 16), r64(uc, 32));
    let _ = set_altstack(p, sp, ss_sp, flags, size);
}

/// Set the alternate stack; `Err(errno)` as Linux' `do_sigaltstack`.
fn set_altstack(p: &mut Proc, sp: u64, ss_sp: u64, flags: u32, size: u64) -> Result<(), i64> {
    if on_stack(&p.altstack, sp) {
        return Err(-1); // EPERM: the program runs on it
    }
    match flags & !SS_AUTODISARM {
        SS_DISABLE => p.altstack = proc::AltStack::default(),
        0 | SS_ONSTACK if size < MIN_ALT => return Err(-12), // ENOMEM
        0 | SS_ONSTACK => p.altstack = proc::AltStack { sp: ss_sp, size, flags: flags & SS_AUTODISARM },
        _ => return Err(-22), // EINVAL
    }
    Ok(())
}

/// `sigaltstack(ss, old_ss)`: `sp` is the caller's stack pointer.
pub fn sigaltstack(p: &mut Proc, sp: u64, ss: u64, old: u64) -> i64 {
    let before = p.altstack;
    if ss != 0 {
        let Some(b) = proc::read_user(p.space(), ss, 24) else { return -14 };
        let flags = r32(&b, 8);
        if let Err(e) = set_altstack(p, sp, r64(&b, 0), flags, r64(&b, 16)) {
            return e;
        }
    }
    if old != 0 {
        let mut o = [0u8; 24];
        o[0..8].copy_from_slice(&before.sp.to_le_bytes());
        o[8..12].copy_from_slice(&ss_flags(&before, sp).to_le_bytes());
        o[16..24].copy_from_slice(&before.size.to_le_bytes());
        if !proc::write_user(p.space(), old, &o) {
            return -14;
        }
    }
    0
}

// ------------------------------------------------------------------ processor exceptions

fn is_fault_signal(sig: u64) -> bool {
    matches!(sig, 4 | 7 | 8 | 11)
}

/// What a processor exception reports (`si_addr`, `si_code`): the page-fault address with
/// SEGV_MAPERR/SEGV_ACCERR, else the instruction (ILL_ILLOPN, FPE_INTDIV, SEGV/BUS: SI_KERNEL).
pub fn fault_info(vector: u64, f: &TrapFrame, cr2: u64) -> (u64, i32) {
    match vector {
        14 => (cr2, if f.err & 1 == 0 { 1 } else { 2 }),
        6 => (f.rip, 2),
        0 => (f.rip, 1),
        16 | 19 => (f.rip, 0),
        _ => (0, 0x80),
    }
}
