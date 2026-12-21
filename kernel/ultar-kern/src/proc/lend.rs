//! Lending the processor to a driver process from inside the kernel.
//!
//! A block driver that runs as a process (`svcdev/pci/block.rs`) is asked from kernel paths that
//! cannot wait the way a program waits: they hold locks and are not written to be left and
//! entered again (the block layer, a file system above it). Such a path waits in place - and
//! because the driver may have no other core to run on (one core, or every other core spinning on
//! the lock this path holds), the waiting core runs the driver's thread itself: a nested resume on
//! top of the waiting kernel stack, the way the scheduler resumes a thread.
//!
//! What keeps this safe:
//! * the waiting path's locks stay held, so the lent thread may only do what needs none of them:
//!   its system calls are held to a short list ([`may`]: its device handle, memory, time); any
//!   other call is not run here - the thread goes back to the ready queue with the call still
//!   ahead of it and makes it when the scheduler runs it;
//! * interrupts are taken as during a wait for a disk (`irqwait`): only handlers that count; the
//!   rest runs later from a place without locks. The tick only ends a lent thread whose time is up;
//! * the process table is only taken with `try_lock` before the thread runs: a path that already
//!   holds it gets an error after the time limit instead of hanging on itself;
//! * everything the scheduler set up for the waiting thread on this core (stack, segments, address
//!   space, its mark, accounting, the per-core fields) is put back before the wait goes on.

use super::*;

/// Per core: the thread that runs on loan (0: none) and when its time is up (ms since start).
static LENT: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(0) }; crate::arch::MAXCPU];
static UNTIL: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(0) }; crate::arch::MAXCPU];
/// A lent thread asked for a call that is not made on loan ([`put_off`]): the thread and its
/// group's count of runs then. Until another core's scheduler has run it (the count moved), no
/// core takes it on loan again - it would only ask again.
static OFF_PID: AtomicU64 = AtomicU64::new(0);
static OFF_RUNS: AtomicU64 = AtomicU64::new(0);
/// Per core: the count of runs of the lent thread's group when the loan began.
static RUNS: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(0) }; crate::arch::MAXCPU];
/// Times a core ran a driver's thread on loan, and waits that ended without the driver.
static LOANS: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);

/// `(loans, failed waits)` since the start (`/proc/ultar/pci-griffe`).
pub fn counts() -> (u64, u64) {
    (LOANS.load(Ordering::Relaxed), FAILED.load(Ordering::Relaxed))
}

/// Whether the thread running on this core runs on loan.
pub fn active() -> bool {
    LENT[crate::percpu::id() % LENT.len()].load(Ordering::Relaxed) != 0
}

/// The system calls a lent thread makes at once (`f`: its call); see the module text.
pub fn may(f: &TrapFrame) -> bool {
    match f.rax {
        // read: only on its device handle
        0 => crate::svcdev::pci::is_handle(f.rdi),
        // ioctl: on its device handle, or on a virtual input device it holds open (a USB
        // controller's process passes key presses on; that path takes none of the waiter's locks)
        16 => crate::svcdev::pci::is_handle(f.rdi) || crate::svcdev::uinput::is_node(f.rdi),
        // write: its own output, or events of such an input device
        1 => matches!(f.rdi, 1 | 2) || crate::svcdev::uinput::is_node(f.rdi),
        // close: only such an input device (the device was pulled)
        3 => crate::svcdev::uinput::is_node(f.rdi),
        // mmap: memory of its own (no file), or registers of its device (the handle)
        9 => f.r8 as i32 == -1 || crate::svcdev::pci::is_handle(f.r8),
        // mprotect, munmap, brk, signal mask and return, sched_yield, madvise, nanosleep, getpid,
        // exit, gettid, futex, clock_gettime, clock_nanosleep, exit_group, getrandom
        10 | 11 | 12 | 13 | 14 | 15 | 24 | 28 | 35 | 39 | 60 | 186 | 202 | 228 | 230 | 231 | 318 => true,
        _ => false,
    }
}

/// A lent thread asked for a call outside [`may`]: it leaves the processor with the call still
/// ahead of it (the `syscall` instruction is two bytes).
pub fn put_off(f: &mut TrapFrame) -> ! {
    let c = crate::percpu::id() % LENT.len();
    OFF_RUNS.store(RUNS[c].load(Ordering::Relaxed), Ordering::Relaxed);
    OFF_PID.store(LENT[c].load(Ordering::Relaxed), Ordering::Release);
    f.rip -= 2;
    switch_out(f, None)
}

/// Timer tick on a core that waits in the kernel: it is only acknowledged (`irqwait.rs`). If user
/// code ran, that is a thread on loan: one whose time is up leaves the processor.
pub fn tick(f: &TrapFrame) {
    crate::apic::eoi();
    let c = crate::percpu::id() % LENT.len();
    if f.from_user() && LENT[c].load(Ordering::Relaxed) != 0 && crate::arch::uptime_ms() > UNTIL[c].load(Ordering::Relaxed) {
        switch_out(f, None);
    }
}

/// What the waiting thread had on this core.
struct Saved {
    cpu: [u64; 11],
    fs: u64,
    gs: u64,
    segs: [u16; 3],
    /// `(tls, stack top, address space, group, uid, rights, speculation choice)` of the waiting thread,
    /// if a thread waits (the kernel console and the start have none).
    #[allow(clippy::type_complexity)]
    thread: Option<([u64; crate::arch::TLS_COUNT], u64, Option<Arc<AddrSpace>>, u64, u32, u64, ultar_cpu_schutz::spek::Wahl)>,
    mark: crate::paging::mark::Parked,
}

fn fields() -> [u64; 11] {
    let c = crate::percpu::me();
    [c.user_rsp, c.kstack_top, c.current, c.sched_ctx, c.sys_rip, c.charge, c.fallible, c.denied, c.errno, c.zuteilfehler, c.undo]
}

fn set_fields(v: &[u64; 11]) {
    let c = crate::percpu::me();
    [c.user_rsp, c.kstack_top, c.current, c.sched_ctx, c.sys_rip, c.charge, c.fallible, c.denied, c.errno, c.zuteilfehler, c.undo] = *v;
}

enum Step {
    /// The thread ran on this core.
    Ran,
    /// It runs on another core, or the process table is busy: look again at once.
    Elsewhere,
    /// It waits (for its device): nothing to do until something happens.
    Blocked,
    /// It asked for a call that is not made on loan and waits for a scheduler to run it.
    Off,
    /// It is gone or ending: nobody will answer.
    Gone,
}

/// Waits until `done` says so, at most `ms` milliseconds, and lets the thread `pid` (the driver
/// that makes `done` come true) run on this core whenever it is ready. `false`: the time is up
/// or the thread is gone. Called with or without interrupts on; they are off while a thread of
/// the kernel path waits and are left as they were.
///
/// While the driver waits for its device this core sleeps until an interrupt comes. The device's
/// own may never reach a core that takes it (it is aimed at a core that spins with interrupts
/// off on a lock this path holds): so the timer runs fast meanwhile, and a sleep that ended
/// without the driver getting ready calls `poke` - the caller makes the driver look at its device.
pub fn until(pid: u64, ms: u64, done: &mut dyn FnMut() -> bool, poke: &dyn Fn()) -> bool {
    let was_on = crate::arch::interrupts_on();
    // SAFETY: `cli` only masks interrupts on this core; undone below if they were on.
    unsafe { core::arch::asm!("cli") };
    let hold = crate::irqwait::hold();
    let end = crate::arch::uptime_ms() + ms;
    let (mut fast, mut slept) = (false, false);
    let ok = loop {
        if done() {
            break true;
        }
        if crate::arch::uptime_ms() > end {
            break false;
        }
        match step(pid, end) {
            Step::Ran => slept = false,
            Step::Gone => break done(),
            Step::Elsewhere => (0..32).for_each(|_| core::hint::spin_loop()),
            Step::Off => {
                // SAFETY: as below; the timer ends the sleep (another core may have run the thread).
                unsafe { core::arch::asm!("sti; hlt; cli") };
            }
            Step::Blocked if slept => {
                poke();
                slept = false;
            }
            Step::Blocked => {
                if !fast {
                    crate::apic::fast_timer(true);
                    fast = true;
                }
                // SAFETY: as in `irqwait::halt_unless`: `sti; hlt` lets exactly the interrupts
                // through that the trap handler admits for a waiting core (the device's only
                // count, the timer is acknowledged); one that came since `cli` ends the `hlt` at once.
                unsafe { core::arch::asm!("sti; hlt; cli") };
                slept = true;
            }
        }
    };
    if fast {
        crate::apic::fast_timer(false);
    }
    crate::irqwait::release(hold);
    if !ok {
        FAILED.fetch_add(1, Ordering::Relaxed);
    }
    if was_on {
        crate::arch::sti();
    }
    ok
}

/// Whether the thread can run on this core now: its place in the table, or why not.
fn ready(ps: &[Box<Proc>], pid: u64) -> core::result::Result<usize, Step> {
    let Some(i) = ps.iter().position(|p| p.pid == pid) else { return Err(Step::Gone) };
    let p = &ps[i];
    if p.killed.is_some() || p.quit || p.g.space.is_none() || matches!(p.state, State::Zombie(_) | State::Dead | State::Exiting) {
        return Err(Step::Gone);
    }
    // threads of one address space wait for each other in the kernel (`paging::mark`) and for
    // the other cores' flushes: one of them is never run from a path that cannot be left
    if p.g.space.as_ref().is_some_and(|s| s.is_multi()) {
        return Err(Step::Gone);
    }
    if p.on_cpu || matches!(p.state, State::Running(_)) {
        return Err(Step::Elsewhere);
    }
    if p.state != State::Ready || crate::groups::freeze::held(p.g.res) {
        return Err(Step::Blocked);
    }
    // (put off and not run by a scheduler since: it sleeps for this core like a blocked one)
    if OFF_PID.load(Ordering::Acquire) == pid && OFF_RUNS.load(Ordering::Relaxed) == p.g.acct.0.runs {
        return Err(Step::Off);
    }
    Ok(i)
}

/// The waiting thread `me` (0: none): its time so far is booked, what the scheduler loaded for
/// it on this core is noted.
fn note(ps: &mut [Box<Proc>], me: u64, mark: crate::paging::mark::Parked) -> Saved {
    let (ran, sys) = crate::acct::off();
    let thread = ps.iter_mut().find(|p| me != 0 && p.pid == me).map(|t| {
        t.tune.run += ran;
        crate::acct::book(&mut t.g, ran, sys);
        (t.tls, kstack_top(t), t.g.space.clone(), t.tgid, t.g.iso.cred.euid(), t.g.iso.rights.bits(), t.spek)
    });
    // SAFETY: reads this core's FS/GS base MSRs - the waiting thread's values; no memory is touched.
    let (fs, gs) = unsafe { (crate::paging::rdmsr(0xC000_0100), crate::paging::rdmsr(0xC000_0102)) };
    Saved { cpu: fields(), fs, gs, segs: crate::arch::user_segs(), thread, mark }
}

/// Loads the thread `p` on this core the way the scheduler does (`run_one`); the address of its
/// frame on its kernel stack.
fn load(p: &mut Proc, cpu: usize) -> u64 {
    let top = kstack_top(p);
    let fp = (top - core::mem::size_of::<TrapFrame>() as u64) & !63;
    p.state = State::Running(cpu);
    p.on_cpu = true;
    // SAFETY: as in `run_one`: `fp` lies 64-aligned inside the thread's own kernel stack, which
    // no one uses while it is not running (`on_cpu` was false); interrupts are off; the MSRs exist.
    unsafe {
        core::ptr::write(fp as *mut TrapFrame, (*p.frame).clone());
        crate::percpu::me().kstack_top = top;
        crate::arch::set_kernel_stack(top);
        crate::arch::set_tls(&p.tls);
        crate::arch::load_user_segs(&p.segs, &p.tls);
        crate::paging::wrmsr(0xC000_0100, p.fs_base);
        crate::paging::wrmsr(0xC000_0102, p.gs_base);
    }
    crate::cpuschutz::wechsel(p.tgid, p.g.iso.cred.euid(), p.g.iso.rights.bits());
    crate::cpuschutz::spek_anwenden(&p.spek);
    p.space().activate();
    let c = crate::percpu::me();
    (c.current, c.errno, c.zuteilfehler) = (p.pid, 0, 0);
    crate::heap::set_context(p.g.res);
    crate::heap::clear_refused();
    p.g.acct.0.runs += 1;
    RUNS[cpu % RUNS.len()].store(p.g.acct.0.runs, Ordering::Relaxed);
    p.ready_at = 0;
    crate::acct::on();
    fp
}

/// One look at the thread; runs it here if it is ready.
fn step(pid: u64, end: u64) -> Step {
    let cpu = crate::percpu::id();
    let me = current();
    let (fp, saved) = {
        let Some(mut ps) = PROCS.try_lock() else { return Step::Elsewhere };
        wake(&mut ps);
        let i = match ready(&ps, pid) {
            Ok(i) => i,
            Err(why) => return why,
        };
        // the waiting thread's mark is put aside; the driver's is taken as the scheduler takes it
        let mark = crate::paging::mark::park();
        if !ps[i].g.space.as_ref().map(crate::paging::mark::try_take).unwrap_or(false) {
            crate::paging::mark::unpark(mark);
            return Step::Elsewhere;
        }
        let mut fr = (*ps[i].frame).clone();
        match crate::signal::deliver(&mut ps[i], &mut fr) {
            Ok(_) => *ps[i].frame = fr,
            Err(sig) => {
                let t = ps[i].tgid;
                end_group(&mut ps, t, sig);
                crate::paging::mark::clear();
                crate::paging::mark::unpark(mark);
                return Step::Gone;
            }
        }
        let saved = note(&mut ps, me, mark);
        (load(&mut ps[i], cpu), saved)
    };
    LENT[cpu % LENT.len()].store(pid, Ordering::Relaxed);
    UNTIL[cpu % UNTIL.len()].store(end, Ordering::Relaxed);
    LOANS.fetch_add(1, Ordering::Relaxed);
    // SAFETY: `fp` holds a complete frame on the thread's kernel stack (`load`, interrupts off).
    // `sched_ctx` is this core's slot: it takes this kernel stack, where `ultar_back` returns when
    // the lent thread leaves the processor; the scheduler's own entry is in `saved` (`back`).
    let _ = unsafe { ultar_resume(fp as *mut TrapFrame, sched_ctx()) };
    LENT[cpu % LENT.len()].store(0, Ordering::Relaxed);
    crate::arch::kernel_cr3();
    let (ran, in_kernel) = crate::acct::off();
    crate::paging::mark::clear();
    left(cpu, pid, ran, in_kernel);
    back(saved);
    Step::Ran
}

/// The lent thread left the processor: what the scheduler notes after a thread ran.
fn left(cpu: usize, pid: u64, ran: u64, in_kernel: u64) {
    let mut ps = PROCS.lock();
    let (mut ended, mut parent) = (None, None);
    if let Some(p) = ps.iter_mut().find(|p| p.pid == pid) {
        p.on_cpu = false;
        parent = Some(p.ppid).filter(|pp| *pp != 0 && p.pid == p.tgid && matches!(p.state, State::Zombie(_)));
        p.tune.run += ran;
        crate::acct::book(&mut p.g, ran, in_kernel);
        if p.state == State::Running(cpu) {
            p.make_ready();
        }
        if p.quit && !matches!(p.state, State::Zombie(_) | State::Dead | State::Exiting) {
            p.state = if p.pid == p.tgid { State::Exiting } else { State::Dead };
        }
        if !matches!(p.state, State::Zombie(_) | State::Dead) {
            ended = p.killed.map(|st| (p.tgid, st));
        }
    }
    if let Some((tgid, st)) = ended {
        end_group(&mut ps, tgid, st);
    }
    if let Some(pp) = parent {
        crate::signal::send_locked(&mut ps, pp, 0, crate::signal::SIGCHLD);
    }
}

/// Puts back what the waiting thread had on this core.
fn back(s: Saved) {
    set_fields(&s.cpu);
    crate::arch::set_kernel_stack(s.cpu[1]);
    if let Some((tls, _, space, tgid, uid, rights, spek)) = &s.thread {
        // SAFETY: interrupts are off; the selectors and bases are the waiting thread's own values,
        // read on this core before the loan (`step`); the MSRs exist on x86_64.
        unsafe {
            crate::arch::set_tls(tls);
            crate::arch::load_user_segs(&s.segs, tls);
            crate::paging::wrmsr(0xC000_0100, s.fs);
            crate::paging::wrmsr(0xC000_0102, s.gs);
        }
        crate::cpuschutz::wechsel(*tgid, *uid, *rights);
        crate::cpuschutz::spek_anwenden(spek);
        if let Some(sp) = space {
            sp.activate();
        }
        crate::acct::on();
        crate::acct::enter();
    }
    crate::paging::mark::unpark(s.mark);
}
