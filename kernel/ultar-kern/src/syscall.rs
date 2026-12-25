//! Systemaufrufe – Linux-kompatible Nummern und Strukturen (x86_64), damit statische Linux-Programme
//! (z. B. Ubuntus `busybox`) unverändert auf dem Ultar-Kern laufen. Eigene Umsetzung, kein Linux-Code.

use crate::fs;
use crate::isolation::path::{link_at, Loc, View};
use crate::isolation::rights::Rights;
use crate::isolation::{calls, signals};
use crate::proc::{self, Fd, FdKind, Pipe, Proc, State, Wait, PROCS};
use crate::trap::TrapFrame;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

mod futex;
mod futexop;
mod pollset;
mod sigwait;

const EPERM: i64 = 1;
const ENOENT: i64 = 2;
const ESRCH: i64 = 3;
const ENOEXEC: i64 = 8;
const EBADF: i64 = 9;
const ECHILD: i64 = 10;
const EAGAIN: i64 = 11;
const ENOMEM: i64 = 12;
const EACCES: i64 = 13;
/// `mmap` protection bit: executable pages.
const PROT_EXEC: u64 = 4;
const EINTR: i64 = 4;
const EFAULT: i64 = 14;
const EEXIST: i64 = 17;
const ENOTEMPTY: i64 = 39;
const EXDEV: i64 = 18;
const ENOTDIR: i64 = 20;
const EISDIR: i64 = 21;
const EINVAL: i64 = 22;
const ENOTTY: i64 = 25;
const EIO: i64 = 5;
const ESPIPE: i64 = 29;
const ENOSPC: i64 = 28;
const EROFS: i64 = 30;
const EBUSY: i64 = 16;
const EPIPE: i64 = 32;
const ERANGE: i64 = 34;
const ENOSYS: i64 = 38;
const ELOOP: i64 = 40;
const ENOTCONN_U: i64 = 107;

// ------------------------------------------------------------------ Terminal (Zeilendisziplin)

struct Tty {
    line: Vec<u8>,
    ready: VecDeque<u8>,
    eof: bool,
    icanon: bool,
    echo: bool,
}

static TTY: Mutex<Tty> = Mutex::new(Tty {
    line: Vec::new(),
    ready: VecDeque::new(),
    eof: false,
    icanon: true,
    echo: true,
});

fn echo(b: &[u8]) {
    // nicht über kprint!: Programmausgaben gehören nicht ins Kernprotokoll (siehe console::UserOut)
    let _ = core::fmt::Write::write_str(&mut crate::console::UserOut, &String::from_utf8_lossy(b));
}

/// Tastatur und serielle Schnittstelle abfragen
pub fn poll_input() {
    // the terminal's buffers belong to the kernel, whoever happens to poll
    crate::kernspeed::timed(0, || crate::heap::kernel(poll_terminal))
}

fn poll_terminal() {
    // only background services run: the keys belong to the kernel console (`proc::run_all`)
    if !proc::vordergrund_laeuft() {
        return;
    }
    let mut t = TTY.lock();
    for _ in 0..64 {
        let c = match crate::console::serial_get() {
            Some(b) => b as char,
            None if crate::eingabe::roh() => break,
            None => match crate::drivers::ps2kbd::poll() {
                Some(c) => c,
                None => break,
            },
        };
        let mut buf = [0u8; 4];
        let bytes: &[u8] = c.encode_utf8(&mut buf).as_bytes();
        let b0 = if bytes[0] == b'\r' { b'\n' } else { bytes[0] };
        if b0 == 3 {
            t.line.clear();
            proc::INTERRUPT.store(true, Ordering::Relaxed);
            continue;
        }
        if t.icanon {
            tty_canonical(&mut t, b0, bytes);
        } else {
            if b0 == bytes[0] {
                t.ready.extend(bytes.iter().copied());
            } else {
                t.ready.push_back(b0);
            }
            if t.echo {
                echo(bytes);
            }
        }
    }
}

/// A byte of a canonical (line-edited) terminal: line end, erase, end of file, else into the line.
fn tty_canonical(t: &mut Tty, b0: u8, bytes: &[u8]) {
    match b0 {
        b'\n' => {
            t.line.push(b'\n');
            let l = core::mem::take(&mut t.line);
            t.ready.extend(l);
            if t.echo {
                echo(b"\n");
            }
        }
        0x7f | 0x08 => {
            if t.line.pop().is_some() && t.echo {
                echo(b"\x08 \x08");
            }
        }
        4 => {
            if t.line.is_empty() {
                t.eof = true;
            } else {
                let l = core::mem::take(&mut t.line);
                t.ready.extend(l);
            }
        }
        _ => {
            if b0 == bytes[0] {
                t.line.extend_from_slice(bytes);
            } else {
                t.line.push(b0);
            }
            if t.echo {
                echo(bytes);
            }
        }
    }
}

pub fn input_ready() -> bool {
    // the scheduler asks on every pass under the process lock: it does not wait for the terminal
    // (a poll of the terminal may hold it); an answer one pass later is soon enough
    let t0 = crate::arch::rdtsc();
    let r = match TTY.try_lock() {
        Some(t) => !t.ready.is_empty() || t.eof,
        None => false,
    };
    crate::kernspeed::wake_part(1, crate::arch::rdtsc().wrapping_sub(t0));
    r
}

// ------------------------------------------------------------------ Hilfen

/// Random bits for user programs (getrandom, AT_RANDOM): straight from the kernel's DRBG
/// (`zufall.rs`), no generator of its own in between.
pub fn random_u64() -> u64 {
    crate::zufall::u64()
}

/// getrandom: only from a seeded generator (zufall.rs). Not seeded yet: `GRND_NONBLOCK` answers
/// EAGAIN, otherwise the caller sleeps and the call is repeated. `GRND_INSECURE` waits too (Linux
/// would hand out bytes of an unseeded generator; this kernel never gives weak values).
fn sys_getrandom(buf: u64, len: u64, flags: u64) -> Res {
    const GRND_NONBLOCK: u64 = 1;
    const GRND_RANDOM: u64 = 2;
    const GRND_INSECURE: u64 = 4;
    if flags & !(GRND_NONBLOCK | GRND_RANDOM | GRND_INSECURE) != 0
        || flags & (GRND_RANDOM | GRND_INSECURE) == GRND_RANDOM | GRND_INSECURE
    {
        return Res::Val(-EINVAL);
    }
    let n = len.min(1 << 20) as usize;
    let Some(mut b) = crate::mem::try_vec(n) else {
        return Res::Val(-ENOMEM);
    };
    if !crate::zufall::versuchen(&mut b) {
        if flags & GRND_NONBLOCK != 0 {
            return Res::Val(-EAGAIN);
        }
        return Res::Block(Wait::Sleep(crate::arch::uptime_ms() + 10));
    }
    Res::Val(if put(buf, &b) { n as i64 } else { -EFAULT })
}

static EPOCH: AtomicU64 = AtomicU64::new(0);

fn cmos(r: u8) -> u8 {
    // SAFETY: the CMOS index/data ports 0x70/0x71; reading a clock register changes no memory.
    unsafe {
        crate::arch::outb(0x70, r);
        crate::arch::inb(0x71)
    }
}

/// Uhrzeit aus der Echtzeituhr (CMOS) lesen – einmal beim Start (`ultar_ringe::uhr`: nie ein Stand, den die Uhr
/// zwischen zwei Registern weitergestellt hat). Ohne gültige Uhr bleibt es bei 1970, bis jemand die Zeit stellt.
pub fn init_clock() {
    match ultar_ringe::uhr::lesen(cmos) {
        Some(t) => EPOCH.store(
            t.sekunden().saturating_sub(crate::arch::uptime_ms() / 1000),
            Ordering::Relaxed,
        ),
        None => crate::kprintln!("[zeit] Echtzeituhr ohne gueltige Zeit"),
    }
}

pub fn epoch_secs() -> u64 {
    now_ns(0) / 1_000_000_000
}

/// Sets the wall clock from the seconds of a `timeval`/`timespec` at `at`; `other`: a clock
/// that cannot be set was named.
fn set_clock(at: u64, other: bool) -> i64 {
    if other {
        return -EINVAL;
    }
    let Some(b) = get(at, 16) else { return -EFAULT };
    let seconds = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
    let sub = u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]);
    // between 2020 and 2200: a caller's garbage must not move every time stamp
    if !(1_577_836_800..7_258_118_400).contains(&seconds) || sub >= 1_000_000_000 {
        return -EINVAL;
    }
    let up = crate::arch::uptime_ns() / 1_000_000_000;
    EPOCH.store(seconds - up, Ordering::Relaxed);
    crate::kprintln!(
        "[zeit] clock set to {seconds} s since 1970 by {}",
        proc::current()
    );
    0
}

/// The wall clock in ns (`CLOCK_REALTIME`).
pub(crate) fn wall_ns() -> u64 {
    now_ns(0)
}

/// The wall-clock time of the system's start in ns.
pub(crate) fn start_ns() -> u64 {
    EPOCH.load(Ordering::Relaxed) * 1_000_000_000
}

fn now_ns(clk: u64) -> u64 {
    // CLOCK_PROCESS_CPUTIME_ID, CLOCK_THREAD_CPUTIME_ID: time on a processor, not time passed
    if clk == 2 || clk == 3 {
        let ticks = with(|p| if clk == 2 { p.g.acct.0.run } else { p.tune.run }).unwrap_or(0);
        return crate::acct::ns(ticks + crate::acct::so_far());
    }
    let up = crate::arch::uptime_ns();
    if clk == 0 || clk == 8 {
        EPOCH.load(Ordering::Relaxed) * 1_000_000_000 + up
    } else {
        up
    }
}

pub(crate) fn with<R>(f: impl FnOnce(&mut Proc) -> R) -> Option<R> {
    let mut ps = proc::PROCS.lock();
    let i = proc::my_index(&ps)?;
    Some(f(&mut ps[i]))
}

pub(crate) fn ustr(path: u64) -> Option<String> {
    with(|p| proc::read_cstr(p.space(), path)).flatten()
}

/// Resolve a path of the calling process inside its view (mount namespace + root, see isolation::path).
/// A relative path starts at the working directory or, with a directory descriptor, at the view path that
/// descriptor was opened with – but only if it was opened in the caller's current view (else `EXDEV`).
/// A descriptor that is no directory is `ENOTDIR`, a number that is not open `EBADF`, as on Linux.
/// `follow`: follow a symbolic link in the last component. `Err` carries the negative error number.
pub(crate) fn locate(dirfd: i64, path: &str, follow: bool) -> Result<Loc, i64> {
    /// "Relative to the working directory" as the directory descriptor of an `*at` call.
    const AT_FDCWD: i64 = -100;
    let snap = with(|p| {
        let view = View::of(&p.g.iso);
        // an absolute path needs no base; an empty one keeps the working directory (the callers
        // with `AT_EMPTY_PATH` take the descriptor itself before they come here)
        let base = if dirfd != AT_FDCWD && !path.starts_with('/') && !path.is_empty() {
            match p.fd(dirfd as u64).map(|f| &f.kind) {
                Some(FdKind::Dir(d)) => {
                    if d.tag != view.tag() {
                        return Err(crate::isolation::path::PathError::OtherView.errno());
                    }
                    d.place(&view)?
                }
                // a relative path starts at a directory, never at the working directory instead
                Some(_) => return Err(-ENOTDIR),
                None => return Err(-EBADF),
            }
        } else {
            p.g.cwd.clone()
        };
        Ok((
            view,
            base,
            p.g.iso.cred,
            p.g.iso.rights.has(Rights::FILE_ADMIN),
        ))
    });
    let (view, base, cred, admin) = snap.unwrap_or(Err(-ENOENT))?;
    let loc = view.walk(&base, path, follow).map_err(|e| e.errno())?;
    // search permission on the directories that lead there (see perm.rs)
    crate::perm::search(&view, &loc, &cred, admin)?;
    Ok(loc)
}

/// Number under which the calling thread sees the kernel-wide thread number `global` (0: not visible).
pub(crate) fn shown(p: &Proc, global: u64) -> i64 {
    p.link.ns().local(global).unwrap_or(0) as i64
}

pub(crate) fn put(va: u64, data: &[u8]) -> bool {
    with(|p| proc::write_user(p.space(), va, data)).unwrap_or(false)
}

pub(crate) fn get(va: u64, n: usize) -> Option<Vec<u8>> {
    with(|p| proc::read_user(p.space(), va, n)).flatten()
}

enum Res {
    Val(i64),
    /// Register nicht anfassen (rt_sigreturn)
    Keep,
    /// warten und Aufruf danach wiederholen
    Block(Wait),
    /// warten, Ergebnis steht schon fest
    BlockWith(Wait, i64),
    /// `write` delivered this many bytes and must wait for room to deliver the rest: the call is
    /// repeated for the remainder, its result is the sum
    Partial(u64, Wait),
    /// `writev` delivered this many bytes (in this round) and must wait for room: the same call is
    /// repeated unchanged, it skips what earlier rounds delivered (`io_done`), its result is the sum
    PartialSame(u64, Wait),
}

/// What a call for a file lock answers: done, or again when a lock went.
fn locked(a: crate::flock::Answer) -> Res {
    match a {
        crate::flock::Answer::Val(v) => Res::Val(v),
        crate::flock::Answer::Wait(seen) => Res::Block(Wait::Net(seen)),
    }
}

/// Error number of a refused request for memory.
fn refused_errno(r: Res) -> Res {
    match r {
        Res::Val(v) if (-4095..0).contains(&v) => {
            let cpu = crate::percpu::me();
            let forced = core::mem::replace(&mut cpu.errno, 0) as i64;
            let refused = crate::heap::take_refused();
            // a lower layer named the error (group files), or the call failed because memory was refused
            Res::Val(if forced != 0 {
                -forced
            } else if refused {
                -ENOMEM
            } else {
                v
            })
        }
        r => r,
    }
}

/// The end of a `write`/`sendto` that was continued after [`Res::Partial`]: it reports everything it
/// delivered, also when the rest fails, and the count ends with the call. Some ends of the continued
/// call did not look at the count (the copy from the caller refused under memory pressure, a
/// terminal that took the rest whole, the descriptor closed meanwhile): the call reported an error
/// or too little, and the left-over count was added to the next write of the thread – a nonblocking
/// `writev` then reported bytes the pipe never got (ZUTEILFEHLER, `readv – Daten falsch`).
fn continued(nr: u64, r: Res) -> Res {
    match r {
        Res::Val(v) if matches!(nr, 1 | 20 | 44) => {
            match with(|p| core::mem::take(&mut p.io_done)).unwrap_or(0) as i64 {
                0 => Res::Val(v),
                done if v < 0 => Res::Val(done),
                done => Res::Val(v + done),
            }
        }
        r => r,
    }
}

fn block(f: &mut TrapFrame, w: Wait, restart: bool, val: i64) -> ! {
    if restart {
        f.rip -= 2;
    } else {
        f.rax = val as u64;
    }
    proc::switch_out(f, Some(State::Blocked(w)))
}

static UNKNOWN: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// Systemaufrufe protokollieren (`spur an` in der Kern-Konsole)
pub static TRACE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// `spur fehler <wort>`: failing calls of processes whose name holds the word (or ends in `.exe`),
/// at most [`TRACE_ERR_MAX`] lines – how a foreign program's missing kernel behaviour is found.
static TRACE_ERR: spin::Mutex<Option<String>> = spin::Mutex::new(None);
static TRACE_ERR_ON: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static TRACE_ERR_LEFT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
const TRACE_ERR_MAX: u32 = 4000;

/// mmap's EEXIST answers while the trace runs (Wine probing for free space) and the last address asked.
static MMAP_EEXIST: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static MMAP_EEXIST_LAST: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// With the trace of failing calls on: every 10 s one line per traced thread with its state (what a
/// hanging Windows program waits for). From the timer on core 0; skipped when the table is busy.
pub fn trace_tick() {
    static NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    if !TRACE_ERR_ON.load(Ordering::Relaxed) || crate::percpu::id() != 0 {
        return;
    }
    let now = crate::arch::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + 10_000, Ordering::Relaxed);
    crate::kprintln!(
        "[spur-mmap] EEXIST {} letzte Adresse {:#x}",
        MMAP_EEXIST.load(Ordering::Relaxed),
        MMAP_EEXIST_LAST.load(Ordering::Relaxed)
    );
    let Some(word) = TRACE_ERR.try_lock() else {
        return;
    };
    let Some(word) = word.as_deref() else { return };
    proc::each_state(|p, f, cmd| {
        if word.is_empty() || p.name.contains(word) || p.name.ends_with(".exe") {
            crate::kprint!(
                "[spur-zustand {} {}] {:?} tgid {} cs {:#x} rip {:#x} rax {:#x} |",
                p.pid,
                p.name,
                p.state,
                p.tgid,
                f.cs,
                f.rip,
                f.rax
            );
            for a in cmd.iter().take(4) {
                crate::kprint!(" {}", a.get(..a.len().min(60)).unwrap_or(""));
            }
            crate::kprintln!("");
        }
    });
}

/// Turns the trace of failing calls on (`Some(word)`, empty: every process) or off (`None`).
pub fn trace_errors(word: Option<&str>) {
    trace_with(word, TRACE_ERR_MAX);
}

/// `spur zustand <wort>`: only what the threads wait for, every 10 s. A program that hangs once in a
/// while hangs with it as without it: no line per call changes how fast it runs.
pub fn trace_states(word: &str) {
    trace_with(Some(word), 0);
}

fn trace_with(word: Option<&str>, calls: u32) {
    *TRACE_ERR.lock() = word.map(String::from);
    TRACE_ERR_LEFT.store(calls, Ordering::Relaxed);
    TRACE_ERR_ON.store(word.is_some(), Ordering::Relaxed);
}

fn trace_error(nr: u64, a: &[u64; 6], v: i64) {
    let Some(name) = with(|p| p.name.clone()) else {
        return;
    };
    let hit = match TRACE_ERR.lock().as_deref() {
        Some(w) => w.is_empty() || name.contains(w) || name.ends_with(".exe"),
        None => false,
    };
    if !hit
        || TRACE_ERR_LEFT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_err()
    {
        return;
    }
    let named = match nr {
        2 | 4 | 6 | 21 | 59 | 82..=90 | 92 => Some(a[0]),
        257 | 258 | 262..=265 | 267..=269 | 316 | 332 | 439 => Some(a[1]),
        _ => None,
    };
    let file = named.and_then(ustr).unwrap_or_default();
    // the second name of a call that takes two
    let second = match nr {
        82 | 86 | 88 => Some(a[1]),
        264 | 265 | 316 => Some(a[3]),
        _ => None,
    };
    let second = second.and_then(ustr).unwrap_or_default();
    crate::kprintln!(
        "[spur-fehler {} {name}] {nr}({:#x}, {:#x}, {:#x}, {:#x}) = {v} {file} {second}",
        proc::current(),
        a[0],
        a[1],
        a[2],
        a[3]
    );
}

/// Carry out the system call in `f`. `allowed`: what the caller's system call filter says
/// (`isolation/sysfilter.rs`); a refused call is `EPERM` and does nothing else.
pub fn dispatch(f: &mut TrapFrame, allowed: bool) {
    let nr = f.rax;
    crate::percpu::me().sys_rip = f.rip;
    let a = [f.rdi, f.rsi, f.rdx, f.r10, f.r8, f.r9];
    let trace = TRACE.load(Ordering::Relaxed) && nr != 1 && nr != 20;
    if trace {
        crate::kprintln!(
            "[spur {}] {nr}({:#x}, {:#x}, {:#x}, {:#x})",
            proc::current(),
            a[0],
            a[1],
            a[2],
            a[3]
        );
        // calls that name a file: show the name (first or, with a directory descriptor, second argument)
        let named = match nr {
            2 | 4 | 6 | 21 | 59 | 89 => Some(a[0]),
            257 | 262 | 267 | 269 | 332 | 439 => Some(a[1]),
            _ => None,
        };
        if let Some(name) = named.and_then(ustr) {
            crate::kprintln!("[spur {}] {nr}: {name}", proc::current());
        }
    }
    let r = match nr {
        // refused by the caller's system call filter
        _ if !allowed => Res::Val(-EPERM),
        // refused by the argument rules of the profile `app` (ultar_sysfilter::argumente, OFFEN-PLAN 7.13)
        n if crate::isolation::sysfilter::args_refused(n, &a) => Res::Val(-EPERM),
        // calls guarded by a right the caller does not hold
        n if calls::gate(n).is_some() => Res::Val(-EPERM),
        155 => Res::Val(calls::sys_pivot_root(a[0], a[1])),
        161 => Res::Val(calls::sys_chroot(a[0])),
        165 => Res::Val(calls::sys_mount(a[0], a[1], a[2], a[3], a[4])),
        166 => Res::Val(calls::sys_umount(a[0], a[1])),
        272 => Res::Val(calls::sys_unshare(a[0])),
        319 => Res::Val(crate::memfd::create(a[1])),
        285 => Res::Val(crate::memfd::fallocate(a[0], a[1], a[2], a[3]).unwrap_or(-ENOSYS)),
        308 => Res::Val(calls::sys_setns(a[0], a[1])),
        88 => Res::Val(calls::sys_symlink(a[0], -100, a[1])),
        266 => Res::Val(calls::sys_symlink(a[0], a[1] as i32 as i64, a[2])),
        0 => sys_read(a[0], a[1], a[2], None),
        1 => crate::rtnl::route_fd(a[0])
            .map(|_| sys_sendto(a[0], a[1], a[2], 0, 0, 0))
            .unwrap_or_else(|| write_res(a[0], a[1], a[2])),
        2 => Res::Val(sys_open(-100, a[0], a[1], a[2])),
        // get_mempolicy(mode, nodemask, maxnode, addr, flags): one memory node, the default policy
        239 => Res::Val({
            let words = (a[2] as usize).div_ceil(64).min(16);
            if (a[0] == 0 || put(a[0], &0i32.to_le_bytes()))
                && (a[1] == 0 || words == 0 || put(a[1], &alloc::vec![0u8; words * 8]))
            {
                0
            } else {
                -EFAULT
            }
        }),
        // processor time and scheduling class (prio.rs)
        98 | 100 | 140..=148 => Res::Val(crate::prio::call(nr, a).unwrap_or(-ENOSYS)),
        // creat(path, mode) = open(path, O_CREAT | O_WRONLY | O_TRUNC, mode) – the Wine server uses it
        85 => Res::Val(sys_open(-100, a[0], 0o1101, a[1])),
        3 => Res::Val(sys_close(a[0])),
        436 => Res::Val(crate::fdcalls::close_range(a[0], a[1], a[2])),
        277 => Res::Val(crate::fdcalls::sync_file_range(a[0], a[3])),
        26 => Res::Val(crate::fdcalls::msync(a[0], a[1], a[2])),
        81 => Res::Val(crate::fdcalls::fchdir(a[0])),
        4 => Res::Val(sys_stat_path(-100, a[0], a[1], 0)),
        6 => Res::Val(sys_stat_path(-100, a[0], a[1], 0x100)),
        5 => Res::Val(sys_fstat(a[0], a[1])),
        7 => pollset::sys_poll(a[0], a[1], a[2] as i32 as i64),
        8 => Res::Val(sys_lseek(a[0], a[1] as i64, a[2])),
        9 => Res::Val(sys_mmap(a[0], a[1], a[2], a[3], a[4] as i32 as i64, a[5])),
        // mlock/munlock/mlockall/munlockall (149–152): Speicher wird nie ausgelagert – nichts zu tun
        // user and group ids (cred.rs)
        102 | 104..=108 | 113..=120 | 122 | 123 => {
            Res::Val(crate::cred::call(nr, a).unwrap_or(-ENOSYS))
        }
        // modes and owners (perm.rs)
        90 => Res::Val(crate::perm::sys_chmod(-100, a[0], a[1], 0)),
        91 => Res::Val(crate::perm::sys_fchmod(a[0], a[1])),
        92 | 94 => Res::Val(crate::perm::sys_chown(
            -100,
            a[0],
            a[1],
            a[2],
            if nr == 94 { 0x100 } else { 0 },
        )),
        93 => Res::Val(crate::perm::sys_fchown(a[0], a[1], a[2])),
        260 => Res::Val(crate::perm::sys_chown(
            a[0] as i32 as i64,
            a[1],
            a[2],
            a[3],
            a[4],
        )),
        268 | 452 => Res::Val(crate::perm::sys_chmod(
            a[0] as i32 as i64,
            a[1],
            a[2],
            if nr == 452 { a[3] } else { 0 },
        )),
        74 | 75 => Res::Val(sys_fsync(a[0])),
        10 => Res::Val(sys_mprotect(a[0], a[1], a[2])),
        149 | 150 | 151 | 152 => Res::Val(0),
        273 if a[1] == proc::robust::HEAD => {
            Res::Val(with(|p| p.robust = a[0]).map_or(-ESRCH, |()| 0))
        }
        273 => Res::Val(-EINVAL),
        28 => Res::Val(sys_madvise(a[0], a[1], a[2])),
        // setpgid, getpgid: real process groups (the terminal stops a program with all it started)
        109 => Res::Val(sys_setpgid(a[0] as i32 as i64, a[1] as i32 as i64)),
        121 => Res::Val(sys_getpgid(a[0] as i32 as i64)),
        131 => {
            Res::Val(with(|p| crate::signal::sigaltstack(p, f.rsp, a[0], a[1])).unwrap_or(-EINVAL))
        }
        11 => Res::Val(sys_munmap(a[0], a[1])),
        12 => Res::Val(sys_brk(a[0])),
        13 => Res::Val(sys_sigaction(a[0], a[1], a[2])),
        14 => Res::Val(sys_sigprocmask(a[0], a[1], a[2])),
        15 => {
            let ok = with(|p| crate::signal::sigreturn(p, f)).unwrap_or(false);
            if !ok {
                proc::exit_current(11);
            }
            Res::Keep
        }
        36 => Res::Val(crate::itimer::sys_getitimer(a[0], a[1])),
        37 => Res::Val(crate::itimer::sys_alarm(a[0])),
        38 => Res::Val(crate::itimer::sys_setitimer(a[0], a[1], a[2])),
        16 => match crate::shm::vsync_wait(a[0], a[1]) {
            Some(until) => Res::BlockWith(Wait::Sleep(until), 0),
            None => match sys_ioctl(a[0], a[1], a[2]) {
                // a wait on the GPU node that is not over: the call repeats – at once while the wait
                // is young (other threads run in between), later after a timer tick
                crate::svcdev::dri::RETRY => Res::Block(crate::svcdev::dri::retry_wait()),
                r => Res::Val(r),
            },
        },
        25 => Res::Val(crate::shm::mremap(a[0], a[1], a[2], a[3], a[4])),
        17 => sys_read(a[0], a[1], a[2], Some(a[3])),
        18 => Res::Val(sys_pwrite(a[0], a[1], a[2], a[3])),
        19 => sys_readv(a[0], a[1], a[2]),
        20 => sys_writev(a[0], a[1], a[2]),
        21 => Res::Val(crate::perm::sys_access(-100, a[0], a[1], 0)),
        22 => Res::Val(sys_pipe(a[0], 0)),
        24 => {
            f.rax = 0;
            proc::switch_out(f, None)
        }
        32 => Res::Val(sys_dup(a[0], None, 0)),
        33 => Res::Val(sys_dup(a[0], Some(a[1]), 0)),
        35 => sys_sleep(a[0], false),
        39 => Res::Val(with(|p| shown(p, p.tgid)).unwrap_or(0)),
        186 => Res::Val(with(|p| shown(p, p.pid)).unwrap_or(0)),
        202 => futex::sys_futex(a),
        204 => {
            let (on, _) = crate::apic::cpu_count();
            let mask: u64 = if on >= 64 { u64::MAX } else { (1u64 << on) - 1 };
            Res::Val(if put(a[2], &mask.to_le_bytes()) {
                8
            } else {
                -EFAULT
            })
        }
        56 => Res::Val(sys_fork(f, a[0], a[1], a[2], a[3], a[4])),
        57 => Res::Val(sys_fork(f, 0x11, 0, 0, 0, 0)),
        58 => Res::Val(sys_fork(f, 0x4111, 0, 0, 0, 0)),
        59 => Res::Val(sys_execve(f, a[0], a[1], a[2])),
        60 => proc::exit_thread(((a[0] & 0xff) << 8) as i32, false),
        231 => proc::exit_thread(((a[0] & 0xff) << 8) as i32, true),
        // wait4: the rusage of the child it takes (its times and those of its waited-for children,
        // largest memory); zeros when it takes none – never the caller's uninitialised memory
        // (busybox `time` printed 439041099 hours)
        61 => {
            if a[3] != 0 && !put(a[3], &[0u8; 144]) {
                Res::Val(-EFAULT)
            } else {
                sys_wait4(a[0] as i32 as i64, a[1], a[2], a[3])
            }
        }
        247 => match crate::waitid::waitid(a[0], a[1], a[2], a[3]) {
            crate::waitid::Outcome::Val(v) => Res::Val(v),
            crate::waitid::Outcome::Block(pid) => Res::Block(Wait::Child(pid)),
        },
        62 => Res::Val(sys_kill(a[0] as i32 as i64, a[1])),
        63 => Res::Val(sys_uname(a[0])),
        // F_GETLK, F_SETLK, F_SETLKW and the same for a description (F_OFD_)
        72 if matches!(a[1], 5..=7 | 36..=38) => locked(crate::reclock::sys_lock(a[0], a[1], a[2])),
        72 => Res::Val(sys_fcntl(a[0], a[1], a[2])),
        73 => locked(crate::flock::sys_flock(a[0], a[1])),
        79 => Res::Val(sys_getcwd(a[0], a[1])),
        80 => Res::Val(sys_chdir(a[0])),
        83 => Res::Val(sys_mkdir(-100, a[0], a[1])),
        87 => Res::Val(sys_unlink(-100, a[0], false)),
        84 => Res::Val(sys_unlink(-100, a[0], true)),
        89 => Res::Val(sys_readlink(-100, a[0], a[1], a[2])),
        267 => Res::Val(sys_readlink(a[0] as i32 as i64, a[1], a[2], a[3])),
        40 => sys_sendfile(a[0], a[1], a[2], a[3]),
        // prctl: was der Kern nicht kennt, ist EINVAL (`ultar_sysfilter::prctl`) – auch PR_GET_AUXV (Linux 6.4+):
        // glibc/Rust nehmen dann ihren Rückfallweg (sonst lesen Ubuntu-26-Programme eine leere Hilfstabelle)
        // PR_GET/SET_SPECULATION_CTRL take five arguments (cpuschutz.rs)
        157 if a[0] == 52 || a[0] == 53 => {
            Res::Val(crate::cpuschutz::spek_prctl(a[0], a[1], a[2], a[3], a[4]))
        }
        157 => Res::Val(calls::sys_prctl(a[0], [a[1], a[2], a[3], a[4]])),
        170 | 171 | 203 | 221 => Res::Val(0),
        // sync, syncfs: the changes are in the journals, the devices' write caches still to be emptied
        162 | 306 => {
            fs::sync_all();
            Res::Val(0)
        }
        // utimensat, futimesat, utimes, utime (perm/times.rs)
        280 => Res::Val(crate::perm::sys_utimensat(
            a[0] as i32 as i64,
            a[1],
            a[2],
            a[3],
        )),
        261 => Res::Val(crate::perm::sys_futimesat(a[0] as i32 as i64, a[1], a[2])),
        235 => Res::Val(crate::perm::sys_futimesat(-100, a[0], a[1])),
        132 => Res::Val(crate::perm::sys_utime(a[0], a[1])),
        82 => Res::Val(sys_rename(-100, a[0], -100, a[1])),
        264 | 316 => Res::Val(sys_rename(
            a[0] as i32 as i64,
            a[1],
            a[2] as i32 as i64,
            a[3],
        )),
        77 => Res::Val(sys_ftruncate(a[0], a[1])),
        188..=199 => Res::Val(-95),
        41 => Res::Val(sys_socket(a[0], a[1], a[2])),
        169 => Res::Val(sys_reboot(a[2], a[3])),
        213 | 291 => Res::Val(sys_epoll_create(if nr == 291 { a[0] } else { 0 })),
        233 => Res::Val(sys_epoll_ctl(a[0], a[1], a[2] as i32 as i64, a[3])),
        232 => sys_epoll_wait(a[0], a[1], a[2], a[3] as i32 as i64),
        // epoll_pwait, epoll_pwait2 (its limit is a timespec)
        281 | 441 => masked(a[4], a[5], || {
            sys_epoll_wait(
                a[0],
                a[1],
                a[2],
                if nr == 441 {
                    limit_ms(a[3])
                } else {
                    a[3] as i32 as i64
                },
            )
        }),
        284 | 290 => Res::Val({
            let (init, fl) = (a[0] & 0xffff_ffff, if nr == 290 { a[1] } else { 0 });
            with(|p| {
                p.add_fd(
                    Fd {
                        kind: FdKind::EventFd(Arc::new(spin::Mutex::new(init)), fl & 1 != 0),
                        cloexec: fl & 0x80000 != 0,
                        flags: 2 | (fl as u32 & 0x800),
                    },
                    0,
                )
            })
            .unwrap_or(-EBADF)
        }),
        283 => Res::Val(
            with(|p| {
                p.add_fd(
                    Fd {
                        kind: FdKind::TimerFd(Arc::new(spin::Mutex::new((0, 0)))),
                        cloexec: a[1] & 0x80000 != 0,
                        flags: 2 | (a[1] as u32 & 0x800),
                    },
                    0,
                )
            })
            .unwrap_or(-EBADF),
        ),
        286 => Res::Val(sys_timerfd_settime(a[0], a[1], a[2], a[3])),
        287 => Res::Val({
            let v = with(|p| match p.fd(a[0]).map(|d| &d.kind) {
                Some(FdKind::TimerFd(t)) => Some(*t.lock()),
                _ => None,
            })
            .flatten();
            match v {
                Some((dl, iv)) => {
                    let rem = dl.saturating_sub(crate::arch::uptime_ms());
                    let mut o = vec![0u8; 32];
                    o[0..8].copy_from_slice(&(iv / 1000).to_le_bytes());
                    o[8..16].copy_from_slice(&((iv % 1000) * 1_000_000).to_le_bytes());
                    o[16..24].copy_from_slice(&(rem / 1000).to_le_bytes());
                    o[24..32].copy_from_slice(&((rem % 1000) * 1_000_000).to_le_bytes());
                    if put(a[1], &o) {
                        0
                    } else {
                        -EFAULT
                    }
                }
                None => -EINVAL,
            }
        }),
        282 | 289 => Res::Val(sys_signalfd(
            a[0] as i32 as i64,
            a[1],
            if nr == 289 { a[3] } else { 0 },
        )),
        42 => sys_connect(a[0], a[1], a[2]),
        43 => sys_accept(a[0], a[1], a[2], 0),
        288 => sys_accept(a[0], a[1], a[2], a[3]),
        44 if crate::scm::is_conn(a[0]) => match get(a[1], a[2].min(1 << 20) as usize) {
            Some(d) => scm_res(crate::scm::send(a[0], &d, &[], a[3])),
            None => Res::Val(-EFAULT),
        },
        44 => sys_sendto(a[0], a[1], a[2], a[3], a[4], a[5]),
        45 => sys_recvfrom(a[0], a[1], a[2], a[3], a[4], a[5]),
        46 => sys_sendmsg(a[0], a[1], a[2]),
        47 => sys_recvmsg(a[0], a[1], a[2]),
        307 => sys_sendmmsg(a[0], a[1], a[2]),
        48 => Res::Val(sys_shutdown(a[0], a[1])),
        49 => Res::Val(sys_bind(a[0], a[1], a[2])),
        50 => Res::Val(match sock_id(a[0]) {
            Some(id) => crate::socket::listen(id),
            None if unix_sock(a[0]).is_some() => 0,
            None => -88,
        }),
        51 => Res::Val(sys_sockname(a[0], a[1], a[2], false)),
        // getpeername: the real answer for an internet socket. For every other socket (local
        // ones) it stays what it always was here – success without an address –, because
        // call 52 used to stand in the "does nothing" list above and hid this line.
        52 => Res::Val(if sock_id(a[0]).is_some() {
            sys_sockname(a[0], a[1], a[2], true)
        } else {
            0
        }),
        53 => Res::Val(sys_socketpair(a[0], a[1], a[3])),
        54 => Res::Val(
            crate::uds::setsockopt(a[0], a[1], a[2], a[3], a[4])
                .or_else(|| crate::rtnl::setsockopt(a[0], a[1], a[2], a[3], a[4]))
                .or_else(|| sock_timeout(a[0], a[1], a[2], a[3], a[4]))
                .or_else(|| sock_only_v6(a[0], a[1], a[2], a[3], a[4]))
                .or_else(|| sock_alive(a[0], a[1], a[2], a[3], a[4]))
                .unwrap_or_else(|| sock_ignored(a[0], a[1], a[2])),
        ),
        55 => Res::Val(sys_getsockopt(a[0], a[1], a[2], a[3], a[4])),
        137 | 138 => Res::Val(sys_statfs(nr == 138, a[0], a[1])),
        334 | 332 | 435 | 326 | 425 | 426 | 427 => Res::Val(-ENOSYS),
        86 => Res::Val(sys_link(-100, a[0], -100, a[1], 0)),
        265 => Res::Val(sys_link(
            a[0] as i32 as i64,
            a[1],
            a[2] as i32 as i64,
            a[3],
            a[4],
        )),
        95 => Res::Val(
            with(|p| core::mem::replace(&mut p.g.umask, a[0] as u32 & 0o777) as i64).unwrap_or(0),
        ),
        96 => {
            let ns = now_ns(0);
            if a[0] != 0 {
                let mut b = Vec::new();
                b.extend_from_slice(&(ns / 1_000_000_000).to_le_bytes());
                b.extend_from_slice(&((ns % 1_000_000_000) / 1000).to_le_bytes());
                put(a[0], &b);
            }
            Res::Val(0)
        }
        97 => Res::Val(crate::rlimit::sys_prlimit(0, a[0], 0, a[1])),
        160 => Res::Val(crate::rlimit::sys_prlimit(0, a[0], a[1], 0)),
        // settimeofday(tv, tz), clock_settime(CLOCK_REALTIME, ts): the wall clock; the caller's
        // right `set_time` was checked before (isolation/calls.rs). The clock chip is not written.
        164 | 227 => Res::Val(set_clock(
            if nr == 164 { a[0] } else { a[1] },
            nr == 227 && a[0] != 0,
        )),
        99 => Res::Val(sys_sysinfo(a[0])),

        110 => Res::Val(with(|p| shown(p, p.ppid)).unwrap_or(0)),
        111 => Res::Val(with(|p| shown(p, p.pgid)).unwrap_or(0)),
        // setsid: there are no sessions, but the caller leads a new group of its own (as on Linux)
        112 => {
            let _ = sys_setpgid(0, 0);
            Res::Val(with(|p| shown(p, p.pid)).unwrap_or(0))
        }
        124 => Res::Val(with(|p| shown(p, p.pid)).unwrap_or(0)),
        158 => Res::Val(sys_arch_prctl(a[0], a[1])),
        200 => Res::Val(sys_tgkill(None, a[0], a[1])),
        234 => Res::Val(sys_tgkill(Some(a[0]), a[1], a[2])),
        201 => {
            let s = now_ns(0) / 1_000_000_000;
            if a[0] != 0 {
                put(a[0], &s.to_le_bytes());
            }
            Res::Val(s as i64)
        }
        217 => Res::Val(crate::ofile::getdents(a[0], a[1], a[2])),
        218 => Res::Val(
            with(|p| {
                p.clear_tid = a[0];
                shown(p, p.pid)
            })
            .unwrap_or(0),
        ),
        228 => {
            let ns = now_ns(a[0]);
            let mut b = Vec::new();
            b.extend_from_slice(&(ns / 1_000_000_000).to_le_bytes());
            b.extend_from_slice(&(ns % 1_000_000_000).to_le_bytes());
            Res::Val(if put(a[1], &b) { 0 } else { -EFAULT })
        }
        229 => {
            let mut b = vec![0u8; 16];
            b[8..16].copy_from_slice(&1u64.to_le_bytes());
            if a[1] != 0 {
                put(a[1], &b);
            }
            Res::Val(0)
        }
        230 => sys_sleep(a[2], a[1] & 1 != 0),
        257 => Res::Val(sys_open(a[0] as i32 as i64, a[1], a[2], a[3])),
        258 => Res::Val(sys_mkdir(a[0] as i32 as i64, a[1], a[2])),
        262 => Res::Val(sys_stat_path(a[0] as i32 as i64, a[1], a[2], a[3])),
        // unlinkat: AT_REMOVEDIR (0x200) makes it rmdir
        263 => Res::Val(sys_unlink(a[0] as i32 as i64, a[1], a[2] & 0x200 != 0)),
        269 | 439 => Res::Val(crate::perm::sys_access(
            a[0] as i32 as i64,
            a[1],
            a[2],
            if nr == 439 { a[3] } else { 0 },
        )),
        // select: timeval (microseconds), rounded up to whole milliseconds
        23 => pollset::sys_select(
            a[0],
            [a[1], a[2], a[3]],
            if a[4] == 0 {
                -1
            } else {
                get(a[4], 16)
                    .map(|b| {
                        u64::from_le_bytes(b[0..8].try_into().unwrap_or([0; 8]))
                            .saturating_mul(1000)
                            .saturating_add(
                                u64::from_le_bytes(b[8..16].try_into().unwrap_or([0; 8]))
                                    .min(999_999)
                                    .div_ceil(1000),
                            )
                            .min(i64::MAX as u64) as i64
                    })
                    .unwrap_or(-1)
            },
        ),
        // pselect6: the last argument points to the mask and its size
        270 => {
            let word = |o| {
                get(a[5], 16)
                    .and_then(|b| crate::le::u64_at(&b, o))
                    .unwrap_or(0)
            };
            let (mask, size) = if a[5] == 0 {
                (0, 0)
            } else {
                (word(0), word(8))
            };
            masked(mask, size, || {
                pollset::sys_select(a[0], [a[1], a[2], a[3]], limit_ms(a[4]))
            })
        }
        128 => sigwait::sys_sigtimedwait(a[0], a[1], a[2], a[3]),
        130 | 34 => {
            if nr == 130 {
                let m = get(a[0], 8)
                    .and_then(|b| crate::le::u64_at(&b, 0))
                    .unwrap_or(0);
                with(|p| {
                    p.sus_mask = Some(p.sigmask);
                    p.sigmask = m & !(1 << 8);
                });
            }
            Res::BlockWith(Wait::Signal, -4)
        }
        // ppoll: the timespec with its nanoseconds (rounded up to whole milliseconds, never to 0 early)
        271 => masked(a[3], a[4], || pollset::sys_poll(a[0], a[1], limit_ms(a[2]))),
        292 => Res::Val(sys_dup(a[0], Some(a[1]), a[2])),
        293 => Res::Val(sys_pipe(a[0], a[1])),
        302 => Res::Val(crate::rlimit::sys_prlimit(
            a[0] as u32 as u64,
            a[1],
            a[2],
            a[3],
        )),
        318 => sys_getrandom(a[0], a[1], a[2]),
        _ => {
            crate::heap::kernel(|| {
                let mut u = UNKNOWN.lock();
                // bounded: random numbers (a fuzzing program) must not grow the list without end
                if u.len() < 64 && !u.contains(&nr) {
                    u.push(nr);
                    crate::kprintln!("[syscall] noch nicht umgesetzt: {nr}");
                }
            });
            Res::Val(-ENOSYS)
        }
    };
    if trace {
        if let Res::Val(v) = &r {
            crate::kprintln!("[spur {}] {nr} = {v}", proc::current());
        }
    }
    if TRACE_ERR_ON.load(Ordering::Relaxed) {
        if let Res::Val(v) = &r {
            // expected by the thousand and harmless (they filled the 4000 lines before the interesting ones):
            // mmap's EEXIST (Wine probing with MAP_FIXED_NOREPLACE), readlink's EINVAL (not a link),
            // ioctl's ENOTTY, the xattr calls' EOPNOTSUPP
            let expected = matches!(
                (nr, *v),
                (9, -17) | (89, -22) | (16, -25) | (188..=199, -95)
            );
            if nr == 9 && *v == -17 {
                MMAP_EEXIST.fetch_add(1, Ordering::Relaxed);
                MMAP_EEXIST_LAST.store(a[0], Ordering::Relaxed);
            }
            if *v < 0 && !matches!(*v, -2 | -11 | -4) && !expected {
                trace_error(nr, &a, *v);
            }
        }
    }
    match continued(nr, refused_errno(r)) {
        Res::Val(v) => f.rax = v as u64,
        Res::Keep => {}
        Res::Block(w) => block(f, w, true, 0),
        Res::BlockWith(w, v) => block(f, w, false, v),
        Res::Partial(done, w) => {
            with(|p| p.io_done += done);
            f.rsi += done;
            f.rdx -= done;
            block(f, w, true, 0)
        }
        Res::PartialSame(done, w) => {
            with(|p| p.io_done += done);
            block(f, w, true, 0)
        }
    }
    // offene Signale vor der Rückkehr zustellen
    let over = |p: &mut Proc| {
        proc::syscall_done(p);
        crate::signal::deliver(p, f)
    };
    if let Some(Err(sig)) = with(over) {
        proc::exit_current(sig);
    }
}

// ------------------------------------------------------------------ Dateien

fn sys_read(fd: u64, buf: u64, n: u64, at: Option<u64>) -> Res {
    if let Some(r) = crate::rawpart::sys_read(fd, buf, n, at) {
        return Res::Val(r);
    }
    match crate::svcdev::tun::sys_read(fd, buf, n) {
        Some(crate::svcdev::pci::Io::Val(v)) => return Res::Val(v),
        Some(crate::svcdev::pci::Io::Block(seen)) => {
            return Res::Block(Wait::Poll(seen, crate::arch::uptime_ms() + 1000))
        }
        None => {}
    }
    match crate::svcdev::hci::sys_read(fd, buf, n) {
        Some(crate::svcdev::hci::Io::Val(v)) => return Res::Val(v),
        // a record, a halted endpoint and the controller's end move the key (`gen_xhci::pump_input`, `svcdev/pci/hci.rs`)
        Some(crate::svcdev::hci::Io::Block(seen)) => return Res::Block(Wait::Poll(seen, 0)),
        None => {}
    }
    if let Some(r) = crate::svcdev::uinput::sys_read(fd) {
        return Res::Val(r);
    }
    match crate::svcdev::pci::sys_read(fd, buf, n) {
        Some(crate::svcdev::pci::Io::Val(v)) => return Res::Val(v),
        // the device's interrupt moves the key; a second as the net below (waitkey)
        Some(crate::svcdev::pci::Io::Block(seen)) => {
            return Res::Block(Wait::Poll(seen, crate::arch::uptime_ms() + 1000))
        }
        None => {}
    }
    match crate::svcdev::pcm::sys_read(fd, buf, n) {
        Some(crate::svcdev::pcm::Io::Val(v)) => return Res::Val(v),
        // the stream moves 192 bytes per millisecond: look again in 5 ms
        Some(crate::svcdev::pcm::Io::Block) => {
            return Res::Block(Wait::Sleep(crate::arch::uptime_ms() + 5))
        }
        None => {}
    }
    match crate::svcdev::kamera::sys_read(fd, buf, n) {
        Some(crate::svcdev::kamera::Io::Val(v)) => return Res::Val(v),
        // the camera's transfers are taken while waiting: look again in 4 ms
        Some(crate::svcdev::kamera::Io::Block) => {
            return Res::Block(Wait::Sleep(crate::arch::uptime_ms() + 4))
        }
        None => {}
    }
    let n = n.min(1 << 24) as usize;
    if let Some(r) = crate::ofile::read_fd(fd, buf, n, at) {
        return Res::Val(r);
    }
    enum Src {
        Data(Vec<u8>),
        /// already copied to the caller (or failed): the result
        Done(i64),
        Sock(usize),
        SigFd(u64, bool),
        Console,
        Block(Wait),
        Err(i64),
        /// data of a Unix socket with `SO_RCVTIMEO`: its kept deadline ends
        DataEndsWait(Vec<u8>),
        /// nothing yet on a Unix socket with `SO_RCVTIMEO` (milliseconds, event counter)
        Timed(u64, crate::waitkey::Seen),
    }
    let src = with(|p| {
        // sources that are copied straight into the caller's memory (no buffer of the caller's size)
        enum Direct {
            Fill(bool),
            File(Arc<Vec<u8>>, u64),
            Shared(Arc<crate::memfd::MemObj>, u64),
            Mem(Arc<crate::memfd::MemObj>, u64),
            No,
        }
        let direct = match p.fd(fd).map(|d| &d.kind) {
            Some(FdKind::Zero) => Direct::Fill(false),
            Some(FdKind::Random) => Direct::Fill(true),
            // a file mapped shared somewhere: its object holds the current bytes (filemap.rs)
            Some(FdKind::File { of, .. }) => match crate::filemap::live(of.node()) {
                Some(obj) => Direct::Shared(obj, of.pos()),
                None => Direct::File(of.data(), of.pos()),
            },
            Some(FdKind::Mem(m, d)) => Direct::Mem(m.clone(), d.pos.load(Ordering::SeqCst)),
            _ => Direct::No,
        };
        match direct {
            Direct::Fill(random) => {
                // /dev/random and /dev/urandom: only from a seeded generator; until then the reader
                // sleeps and the call is repeated (never weak values)
                if random && !crate::zufall::versuchen(&mut []) {
                    return Src::Block(Wait::Sleep(crate::arch::uptime_ms() + 10));
                }
                let mut page = [0u8; 4096];
                let mut done = 0;
                while done < n {
                    let k = (n - done).min(4096);
                    if random {
                        crate::zufall::bytes(&mut page[..k]);
                    }
                    if !proc::write_user(p.space(), buf + done as u64, &page[..k]) {
                        return Src::Done(if done > 0 { done as i64 } else { -EFAULT });
                    }
                    done += k;
                }
                return Src::Done(n as i64);
            }
            Direct::File(data, pos) => {
                let start = at.unwrap_or(pos).min(data.len() as u64) as usize;
                let end = (start + n).min(data.len());
                if end > start && !proc::write_user(p.space(), buf, &data[start..end]) {
                    return Src::Done(-EFAULT);
                }
                if at.is_none() {
                    if let Some(FdKind::File { of, .. }) = p.fd(fd).map(|d| &d.kind) {
                        of.set_pos(end as u64);
                    }
                }
                return Src::Done((end - start) as i64);
            }
            Direct::Shared(m, pos) => {
                let bytes = match m.read(at.unwrap_or(pos), n) {
                    Ok(b) => b,
                    Err(e) => return Src::Done(e),
                };
                if !bytes.is_empty() && !proc::write_user(p.space(), buf, &bytes) {
                    return Src::Done(-EFAULT);
                }
                if at.is_none() {
                    if let Some(FdKind::File { of, .. }) = p.fd(fd).map(|d| &d.kind) {
                        of.set_pos(of.pos() + bytes.len() as u64);
                    }
                }
                return Src::Done(bytes.len() as i64);
            }
            Direct::Mem(m, pos) => {
                // (a piece at a time: all of it at once needs as much memory again, in one piece)
                let (from, mut done) = (at.unwrap_or(pos), 0usize);
                while done < n {
                    let bytes = match m.read(from + done as u64, (n - done).min(1 << 20)) {
                        Ok(b) if !b.is_empty() => b,
                        Err(e) if done == 0 => return Src::Done(e),
                        _ => break,
                    };
                    if !proc::write_user(p.space(), buf + done as u64, &bytes) {
                        return Src::Done(-EFAULT);
                    }
                    done += bytes.len();
                }
                if at.is_none() {
                    if let Some(FdKind::Mem(_, d)) = p.fd(fd).map(|d| &d.kind) {
                        d.pos.fetch_add(done as u64, Ordering::SeqCst);
                    }
                }
                return Src::Done(done as i64);
            }
            Direct::No => {}
        }
        // (what a queue gives away is gone: the caller's pages for it are made ready first)
        let space = p.g.space.clone();
        let ready = |n: usize| space.as_ref().is_some_and(|s| s.ready_to_write(buf, n));
        let Some(d) = p.fd(fd) else {
            return Src::Err(-EBADF);
        };
        match &mut d.kind {
            FdKind::Console => Src::Console,
            FdKind::Null => Src::Data(Vec::new()),
            // handled above (copied straight into the caller's memory)
            FdKind::Zero
            | FdKind::Random
            | FdKind::File { .. }
            | FdKind::RawPart(_)
            | FdKind::Mem(..)
            | FdKind::Hci(_)
            | FdKind::Tun(_)
            | FdKind::Uinput(_)
            | FdKind::Dri(_)
            | FdKind::Accel(_)
            | FdKind::Pcm(_)
            | FdKind::Kamera(_)
            | FdKind::Pci(_) => Src::Err(-EBADF),
            FdKind::Dir(_) => Src::Err(-EISDIR),
            FdKind::Ns(_) => Src::Err(-EINVAL),
            FdKind::Fb(f) => match at {
                Some(off) => {
                    crate::eingabe::fb_lesen(f.1, off, n).map_or(Src::Err(-ENOMEM), Src::Data)
                }
                None => Src::Err(-EINVAL),
            },
            FdKind::Eingabe(e) => {
                // (seen before the look: an event queued right after it ends the wait)
                let seen = crate::waitkey::Key::INPUT_NODES.seen();
                match if e.0 >= crate::input::FIRST {
                    crate::input::read(e.0, e.2, n)
                } else {
                    Ok(crate::eingabe::lesen(e.2, n))
                } {
                    Ok(Some(d)) => Src::Data(d),
                    Ok(None) if d.flags & 0x800 != 0 => Src::Err(-11),
                    Ok(None) => Src::Block(Wait::Poll(seen, 0)),
                    Err(e) => Src::Err(e),
                }
            }
            FdKind::PipeR(pp) | FdKind::UnixConn(pp, _) | FdKind::Pty(pp, _, _) => {
                let timeout = pp.read_timeout_ms.load(Ordering::Relaxed);
                // read before the look at the buffer and the writers: bytes or an end closing
                // right after that look still end the wait
                let seen = pp.key().seen();
                let mut b = pp.buf.lock();
                if b.is_empty() {
                    if pp.write_closed() {
                        Src::Data(Vec::new())
                    } else if d.flags & 0x800 != 0 {
                        Src::Err(-11)
                    } else if timeout != 0 {
                        // SO_RCVTIMEO: wait at most that long (deadline kept across the repeats)
                        Src::Timed(timeout, seen)
                    } else {
                        Src::Block(Wait::Net(seen))
                    }
                } else if !ready(pp.next_read(&b, n)) {
                    Src::Err(-EFAULT)
                } else {
                    match pp.take(&mut b, n) {
                        Some(out) => {
                            // (`take` told a waiting writer that there is room)
                            if timeout != 0 {
                                Src::DataEndsWait(out)
                            } else {
                                Src::Data(out)
                            }
                        }
                        None => Src::Err(-ENOMEM),
                    }
                }
            }
            FdKind::PipeW(_) => Src::Err(-EBADF),
            FdKind::Sock(h) => Src::Sock(h.0),
            FdKind::SigFd(m) => Src::SigFd(*m, d.flags & 0x800 != 0),
            FdKind::UnixSock(_) => Src::Err(-ENOTCONN_U),
            FdKind::Epoll(_) => Src::Err(-EINVAL),
            FdKind::EventFd(c, sem) => {
                let mut v = c.lock();
                if *v == 0 {
                    if d.flags & 0x800 != 0 {
                        Src::Err(-11)
                    } else {
                        Src::Block(Wait::Poll(crate::waitkey::Key::of(c).seen(), 0))
                    }
                } else if !ready(8) {
                    Src::Err(-EFAULT)
                } else {
                    let out = if *sem { 1 } else { *v };
                    *v -= out;
                    crate::waitkey::Key::of(c).changed(crate::kernspeed::Src::EventFd);
                    Src::Data(out.to_le_bytes().to_vec())
                }
            }
            FdKind::TimerFd(t) => {
                let mut st = t.lock();
                let now = crate::arch::uptime_ms();
                let (dl, iv) = *st;
                if dl == 0 || now < dl {
                    if d.flags & 0x800 != 0 {
                        Src::Err(-11)
                    } else if dl == 0 {
                        Src::Block(Wait::Poll(crate::waitkey::Key::of(t).seen(), 0))
                    } else {
                        Src::Block(Wait::Poll(crate::waitkey::Key::of(t).seen(), dl))
                    }
                } else if !ready(8) {
                    Src::Err(-EFAULT)
                } else {
                    let n = if iv > 0 { 1 + (now - dl) / iv } else { 1 };
                    st.0 = if iv > 0 { dl + n * iv } else { 0 };
                    Src::Data(n.to_le_bytes().to_vec())
                }
            }
        }
    })
    .unwrap_or(Src::Err(-EBADF));
    match src {
        Src::Data(d) => Res::Val(if put(buf, &d) || d.is_empty() {
            d.len() as i64
        } else {
            -EFAULT
        }),
        Src::DataEndsWait(d) => {
            with(|p| p.poll_dl = None);
            Res::Val(if put(buf, &d) || d.is_empty() {
                d.len() as i64
            } else {
                -EFAULT
            })
        }
        Src::Timed(ms, seen) => match poll_wait(ms as i64, 0, seen) {
            // the deadline passed: EAGAIN, as a Linux read with SO_RCVTIMEO
            Res::Val(_) => Res::Val(-11),
            r => r,
        },
        Src::Done(v) => Res::Val(v),
        Src::Err(e) => Res::Val(e),
        Src::Block(w) => Res::Block(w),
        Src::Sock(id) => sock_recv(id, buf, n as u64, 0, 0, 0),
        Src::SigFd(m, nb) => {
            // read before the look: a signal sent right after it still ends the wait
            let seen = crate::waitkey::Key::signals(proc::current_group()).seen();
            if !ready_for(&[(buf, 128)], 128) {
                return Res::Val(-EFAULT);
            }
            let sig = take_signal(m);
            if sig == 0 {
                return if nb {
                    Res::Val(-11)
                } else {
                    Res::Block(Wait::Poll(seen, 0))
                };
            }
            let mut b = vec![0u8; 128];
            b[0..4].copy_from_slice(&(sig as u32).to_le_bytes());
            Res::Val(if put(buf, &b) { 128 } else { -EFAULT })
        }
        Src::Console => {
            poll_input();
            let mut t = TTY.lock();
            if t.ready.is_empty() {
                if t.eof {
                    t.eof = false;
                    return Res::Val(0);
                }
                return Res::Block(Wait::Input);
            }
            let mut out = Vec::new();
            while out.len() < n {
                let Some(c) = t.ready.pop_front() else { break };
                out.push(c);
                if c == b'\n' && t.icanon {
                    break;
                }
            }
            drop(t);
            Res::Val(if put(buf, &out) {
                out.len() as i64
            } else {
                -EFAULT
            })
        }
    }
}

/// Make the buffer of an open file writable with room for `len` bytes in total. The buffer is
/// shared with other descriptors and the stored file until the first write (copy on write).
/// `None`: no memory – the buffer is unchanged.
fn file_room(data: &mut Arc<Vec<u8>>, len: usize) -> Option<&mut Vec<u8>> {
    if Arc::get_mut(data).is_none() {
        let mut own = crate::mem::try_with_capacity(len.max(data.len()))?;
        own.extend_from_slice(data);
        *data = Arc::new(own);
    }
    let v = Arc::get_mut(data)?;
    if len > v.len() && !crate::mem::try_reserve(v, len - v.len()) {
        return None;
    }
    Some(v)
}

/// Room a resource group keeps for reading when one of its processes writes a file (`write_file`).
const ROOM_KEEP: u64 = 32 << 20;
/// What the group's programs keep besides a file's buffer that grows ([`crowds`]).
const ROOM_LEFT: u64 = 16 << 20;
/// Files up to this size (settings, state, most documents) stay in memory while there is any room.
const FILE_SMALL: u64 = 4 << 20;

/// Whether a write of `n` bytes into the open file `of` goes to its disk although the buffer could take it:
/// the writer's group would keep too little. A buffer that grows is copied into one of twice the size, so
/// both count. Before, a file stayed in memory up to [`ROOM_KEEP`] however small the group was: the launcher
/// (64 MiB) stood 0.5 MiB below its limit while it unpacked a package of 160 MiB (24.12.2026) – the next page
/// one of its threads touched could have ended it, and every app with it.
fn crowds(of: &crate::ofile::OpenFile, append: bool, n: u64) -> bool {
    let len = of.len();
    if len < FILE_SMALL {
        return false;
    }
    let room = crate::groups::room(crate::heap::context());
    let grows = append || of.pos().saturating_add(n) > len;
    grows && room < (2 * len).saturating_add(n).saturating_add(ROOM_LEFT)
        || len >= ROOM_KEEP && room < ROOM_KEEP.saturating_add(n)
}

/// A write into the open file `of` (`append`: at its end, else at the description's position, which moves
/// behind it); its mappings see the bytes, too. A file larger than memory holds goes to its disk
/// piece by piece (ofile.rs). So does a file written at its end whose buffer cannot grow because
/// the writer's resource group reached its `memory.max`: before, every further write failed with
/// `ENOMEM` – the Store (a cell of 120 MiB) could not download the Linux component of 254 MB
/// (G1, 17.12.2026). A file that cannot be spooled (not on a disk) keeps the error.
fn write_file(of: &crate::ofile::OpenFile, append: bool, data: &[u8]) -> Result<(), i64> {
    let _one = of.node().hold_bytes();
    let (at, end, told) = write_bytes_of(of, append, data)?;
    of.set_pos(end);
    if !told || crate::filemap::of_disk(of.node()) {
        crate::filemap::wrote(of.node(), false, at, data);
    }
    Ok(())
}

/// The bytes of [`write_file`] into the content; where they begin and end, and whether its mappings have them.
fn write_bytes_of(
    of: &crate::ofile::OpenFile,
    append: bool,
    data: &[u8],
) -> Result<(u64, u64, bool), i64> {
    let spooled = |r: Result<(u64, u64), i64>| r.map(|(at, end)| (at, end, false));
    if let Some(r) = of.spool_write(append, data, max_file_bytes()) {
        return spooled(r);
    }
    // a large file whose writer's group is nearly full goes to the disk before the group is:
    // otherwise the file took the last of the group, and the writer's next read failed with
    // ENOMEM (the Store joining the pieces of the Windows component, 659 MB, G1 18.12.2026);
    // small files (settings, state) stay in memory as before
    if crowds(of, append, data.len() as u64) {
        if let Some(r) = of.spool_write(append, data, 0) {
            return spooled(r);
        }
    }
    let path = of.node().last();
    let r = of.change(|bytes| {
        let mut pos = if append { bytes.len() as u64 } else { of.pos() };
        let at = pos;
        file_write(bytes, &mut pos, &path, data)?;
        crate::filemap::wrote(of.node(), true, at, data);
        Ok((at, pos, true))
    });
    match r {
        Err(e) if e == -ENOMEM => of.spool_write(append, data, 0).map_or(r, spooled),
        r => r,
    }
}

/// Write `data` at `*pos` into the buffer of an open file at host path `path`.
fn file_write(
    fd_data: &mut Arc<Vec<u8>>,
    pos: &mut u64,
    path: &str,
    data: &[u8],
) -> Result<(), i64> {
    let Some(end) = pos
        .checked_add(data.len() as u64)
        .filter(|&e| e <= max_file_bytes())
    else {
        return Err(-EFBIG);
    };
    // quota of the RAM tree the file lives in (tmpfs, RAM layer); other files have none
    if !fs::grow(path, end.max(fd_data.len() as u64)) {
        return Err(-ENOSPC);
    }
    let Some(v) = file_room(fd_data, end as usize) else {
        return Err(-ENOMEM);
    };
    let s = *pos as usize;
    if v.len() < s + data.len() {
        v.resize(s + data.len(), 0);
    }
    v[s..s + data.len()].copy_from_slice(data);
    *pos = end;
    Ok(())
}

/// Put `data` into a pipe or Unix socket direction for a `write`-like call. `Ok(n)`: `n` bytes
/// were taken (`n < data.len()`: the buffer is full now). `Err(Res)`: nothing was taken.
fn pipe_write(pp: &Pipe, data: &[u8], nonblock: bool) -> Result<usize, Res> {
    // read before trying: a reader that makes room right after the failed try still wakes this writer
    let seen = pp.key().seen();
    match pp.push(data) {
        Ok(k) => Ok(k),
        Err(crate::pipe::PushError::NoMemory) => Err(Res::Val(-ENOMEM)),
        Err(crate::pipe::PushError::TooBig) => Err(Res::Val(-90)),
        Err(crate::pipe::PushError::Full) if nonblock => Err(Res::Val(-11)),
        Err(crate::pipe::PushError::Full) => Err(Res::Block(Wait::Net(seen))),
    }
}

fn sys_write(fd: u64, buf: u64, n: u64) -> i64 {
    match write_res(fd, buf, n) {
        Res::Val(v) => v,
        Res::Partial(done, _) => done as i64,
        _ => -11,
    }
}

/// Where a `write` goes once the descriptor was looked at (under the process lock).
enum Out {
    Echo,
    Done(usize),
    Sock(usize),
    Fb(u8),
    Group(String),
    /// A file: its content is changed after the process lock is let go.
    File(Arc<crate::ofile::OpenFile>, bool),
    Res(Res),
}

/// A write to a pseudo-terminal end (pty.rs): through the line discipline, its echo back to the writer
/// (dropped when the writer's side is full, as a terminal does), a key that signals is reported in
/// `signal`. The count is that of the caller's bytes: a short write after `ONLCR` grew the data is
/// counted in the caller's bytes as far as they went out unchanged.
fn pty_write(
    rx: &Pipe,
    tx: &Pipe,
    end: &crate::pty::End,
    data: &[u8],
    nonblock: bool,
    signal: &mut Option<(u64, u64)>,
) -> Out {
    let cooked = crate::pty::cook(end, data);
    if !cooked.echo.is_empty() {
        let _ = pipe_write(rx, &cooked.echo, true);
    }
    *signal = cooked.signal;
    // read before the look at the reader's end and the room: a change right after still ends the wait
    let seen = tx.key().seen();
    if tx.read_closed() {
        return Out::Res(Res::Val(-EIO));
    }
    if cooked.data.is_empty() {
        return Out::Done(data.len());
    }
    match pipe_write(tx, &cooked.data, nonblock) {
        Ok(k) if k == cooked.data.len() => Out::Done(data.len()),
        Ok(k) if nonblock => Out::Done(k.min(data.len())),
        Ok(k) => Out::Res(Res::Partial(k.min(data.len()) as u64, Wait::Net(seen))),
        Err(Res::Block(_)) => Out::Res(Res::Block(Wait::Net(seen))),
        Err(r) => Out::Res(r),
    }
}

/// `write`: the result can be "wait and repeat" (full pipe) – see [`Res::Partial`].
fn write_res(fd: u64, buf: u64, n: u64) -> Res {
    if let Some(r) = crate::rawpart::sys_write(fd, buf, n, None) {
        return Res::Val(r);
    }
    if let Some(r) = crate::svcdev::tun::sys_write(fd, buf, n) {
        return Res::Val(r);
    }
    if let Some(r) = crate::svcdev::hci::sys_write(fd, buf, n) {
        return Res::Val(r);
    }
    if let Some(r) = crate::svcdev::uinput::sys_write(fd, buf, n) {
        return Res::Val(r);
    }
    match crate::svcdev::pcm::sys_write(fd, buf, n) {
        Some(crate::svcdev::pcm::Io::Val(v)) => return Res::Val(v),
        Some(crate::svcdev::pcm::Io::Block) => {
            return Res::Block(Wait::Sleep(crate::arch::uptime_ms() + 5))
        }
        None => {}
    }
    let want = n.min(1 << 24) as usize;
    // a large write to a pipe is delivered in pieces (see `Res::Partial`): copy from the caller only
    // what the pipe can hold at once, not the whole request each time the writer wakes up
    let piece = if want > crate::pipe::PIPE_DEFAULT as usize {
        with(|p| match p.fd(fd).map(|d| &d.kind) {
            Some(FdKind::PipeW(pp)) | Some(FdKind::UnixConn(_, pp)) => {
                want.min(pp.capacity() as usize)
            }
            // copied piece by piece while the send window has room (`sock_send`); a datagram is
            // smaller (larger: EMSGSIZE)
            Some(FdKind::Sock(_)) => want.min(SOCK_PIECE),
            _ => want,
        })
        .unwrap_or(want)
    } else {
        want
    };
    // RLIMIT_FSIZE (rlimit.rs): eine Datei wächst nicht über die Grenze; wer schon dort steht,
    // bekommt EFBIG und SIGXFSZ, sonst wird der Auftrag gekürzt
    let fsize = with(|p| {
        let grenze = p.g.rlim.weich(crate::rlimit::FSIZE);
        match p.fd(fd).map(|d| &d.kind) {
            Some(FdKind::File {
                of,
                write: true,
                append,
                ..
            }) if grenze != crate::rlimit::INF => {
                Some((if *append { of.len() } else { of.pos() }, grenze))
            }
            _ => None,
        }
    })
    .flatten();
    let piece = match fsize
        .map(|(start, grenze)| crate::rlimit::regel::schreiben_kuerzen(grenze, start, piece))
    {
        Some(None) => {
            with(|p| p.pending |= 1 << (25 - 1));
            return Res::Val(-27);
        }
        Some(Some(n)) => n,
        None => piece,
    };
    let Some(data) = get(buf, piece) else {
        return Res::Val(-EFAULT);
    };
    // `/dev/random`: into the pool without credit (outside the process table's lock)
    if with(|p| matches!(p.fd(fd).map(|d| &d.kind), Some(FdKind::Random))).unwrap_or(false) {
        crate::zufall::von_programm(&data);
    }
    // a key of a terminal's line discipline that signals its foreground group (^C …)
    let mut tty_signal: Option<(u64, u64)> = None;
    // SO_SNDTIMEO of a Unix socket
    let mut limit = 0;
    let r = with(|p| {
        let noted = crate::uds::note_writer(p, fd);
        let Some(d) = p.fd(fd) else {
            return Out::Res(Res::Val(-EBADF));
        };
        let nonblock = d.flags & 0x800 != 0;
        if !noted {
            return Out::Res(Res::Val(-ENOMEM));
        }
        match &mut d.kind {
            FdKind::Console => Out::Echo,
            FdKind::Null | FdKind::Zero | FdKind::Random => Out::Done(data.len()),
            FdKind::Mem(m, d) => match m.write(d.pos.load(Ordering::SeqCst), &data) {
                Ok(k) => {
                    d.pos.fetch_add(k as u64, Ordering::SeqCst);
                    Out::Done(k)
                }
                Err(e) => Out::Res(Res::Val(e)),
            },
            FdKind::File {
                of, write, append, ..
            } => {
                if !*write {
                    return Out::Res(Res::Val(-EBADF));
                }
                let path = of.node().last();
                if is_control(&path) {
                    return Out::Group(path);
                }
                // the file's content and its file system are worked on without the process lock
                // (a write may reach the disk, and a disk behind a driver process is asked through
                // the process table - svcdev/pci/block.rs)
                Out::File(of.clone(), *append)
            }
            FdKind::Sock(h) => Out::Sock(h.0),
            FdKind::Fb(f) => Out::Fb(f.1),
            FdKind::Eingabe(e) => {
                crate::eingabe::einspeisen(e.0, &data);
                Out::Done(data.len())
            }
            FdKind::EventFd(c, _) => {
                let Some(add) = crate::le::u64_at(&data, 0) else {
                    return Out::Res(Res::Val(-EINVAL));
                };
                *c.lock() += add;
                crate::waitkey::Key::of(c).changed(crate::kernspeed::Src::EventFd);
                Out::Done(data.len())
            }
            FdKind::Pty(rx, tx, end) => pty_write(rx, tx, end, &data, nonblock, &mut tty_signal),
            FdKind::PipeW(pp) | FdKind::UnixConn(_, pp) => {
                // read before the look at the reader's end and the room: a change right after
                // still ends the wait
                let seen = pp.key().seen();
                limit = pp.write_timeout_ms.load(Ordering::Relaxed);
                // a blocking write that was continued (see `Res::Partial`) reports everything it
                // delivered, also when the rest fails
                if pp.read_closed() {
                    p.pending |= 1 << (crate::signal::SIGPIPE - 1);
                    let done = core::mem::take(&mut p.io_done);
                    return if done > 0 {
                        Out::Done(done as usize)
                    } else {
                        Out::Res(Res::Val(-EPIPE))
                    };
                }
                match pipe_write(pp, &data, nonblock) {
                    Ok(k) if k == want || nonblock => {
                        Out::Done(k + core::mem::take(&mut p.io_done) as usize)
                    }
                    // a blocking writer waits until everything is delivered (the pipe's generation
                    // read before the write: room made in between is not missed)
                    Ok(k) => Out::Res(Res::Partial(k as u64, Wait::Net(seen))),
                    Err(Res::Block(_)) => Out::Res(Res::Block(Wait::Net(seen))),
                    Err(Res::Val(e)) => match core::mem::take(&mut p.io_done) {
                        0 => Out::Res(Res::Val(e)),
                        done => Out::Done(done as usize),
                    },
                    Err(r) => Out::Res(r),
                }
            }
            _ => Out::Res(Res::Val(-EBADF)),
        }
    })
    .unwrap_or(Out::Res(Res::Val(-EBADF)));
    if let Some((group, sig)) = tty_signal.filter(|(g, _)| *g != 0) {
        // the terminal signals its foreground group (a missing group: nothing to signal)
        let _ = sys_kill(-(group as i64), sig);
    }
    // the socket waits for room at most `limit` over all repeats of the call, then it reports what it
    // delivered (`continued` adds the earlier rounds), or EAGAIN
    let r = match r {
        r if limit == 0 => r,
        Out::Res(Res::Partial(k, Wait::Net(seen))) => match timed(limit, seen) {
            Res::Block(w) => Out::Res(Res::Partial(k, w)),
            _ => Out::Done(k as usize),
        },
        Out::Res(Res::Block(Wait::Net(seen))) => Out::Res(timed(limit, seen)),
        r => {
            poll_done();
            r
        }
    };
    Res::Val(match r {
        Out::Echo => {
            // the console's own buffers belong to the kernel, not to the writer
            crate::heap::kernel(|| echo(&data));
            data.len() as i64
        }
        Out::Done(k) => k as i64,
        // the end is taken under the content's lock: two appenders add up
        // a file beyond what memory holds goes to its disk piece by piece (ofile.rs)
        Out::File(of, append) => match write_file(&of, append, &data) {
            Ok(()) => data.len() as i64,
            Err(e) => e,
        },
        Out::Sock(id) => return sock_send(id, buf, data, want, None, false),
        Out::Fb(i) => crate::eingabe::fb_schreiben(i, 0, &data),
        Out::Group(path) => control_write(&path, data),
        Out::Res(r) => return r,
    })
}

/// Path of the control file for the largest pipe size.
const PIPE_MAX_FILE: &str = "/proc/sys/fs/pipe-max-size";

/// Whether a write to `path` is an order to the kernel ([`control_write`]).
fn is_control(path: &str) -> bool {
    let named = path == PIPE_MAX_FILE || path == crate::firewall::FILE;
    named
        || crate::groups::files::is_inside(path)
        || crate::devices::sysfs::is_control(path)
        || crate::isolation::userns::map_file(path).is_some()
}

/// A write to a kernel control file takes effect at once and reports its error (the data is not
/// kept in the descriptor): the group tree, the devices' files, the barrier's rules, the maps of a
/// user namespace and `/proc/sys/fs/pipe-max-size`.
fn control_write(path: &str, mut data: Vec<u8>) -> i64 {
    let r = control(path, &data);
    // the data key passed through this copy: it does not stay in freed memory
    if path == crate::crypt::CONTROL || path == crate::crypt_laufwerk::CONTROL {
        crate::crypt::wipe(&mut data);
    }
    r
}

fn control(path: &str, data: &[u8]) -> i64 {
    let text = core::str::from_utf8(data).unwrap_or("").trim();
    // the maps of a user namespace (isolation/userns.rs): the process itself, once
    if let Some((pid, file)) = crate::isolation::userns::map_file(path) {
        return crate::isolation::idmaps::write_map(pid, file, text)
            .map_or_else(|e| e, |()| data.len() as i64);
    }
    if crate::devices::sysfs::is_control(path) {
        if !calls::holds(crate::devices::sysfs::right_for(path)) {
            return -EPERM;
        }
        return crate::devices::sysfs::write(path, text).map_or_else(|e| e, |()| data.len() as i64);
    }
    if path == crate::firewall::FILE {
        return match calls::holds(Rights::NET_ADMIN) {
            false => -EPERM,
            true if crate::firewall::schreiben(text) => data.len() as i64,
            true => -EINVAL,
        };
    }
    if !calls::holds(Rights::MANAGE_GROUPS) {
        return -EPERM;
    }
    if path == PIPE_MAX_FILE {
        // a limit of the whole system: not with a right bounded to a service's own cells (V-06)
        if crate::cred::bounded() {
            return -EPERM;
        }
        return match text.parse::<u64>() {
            Ok(v) if crate::pipe::set_max_size(v) => data.len() as i64,
            _ => -EINVAL,
        };
    }
    let own_ns = with(|p| p.link.ns().clone());
    let pid_of = |local: u64| own_ns.as_ref().and_then(|ns| ns.global(local));
    match crate::groups::files::write(path, text, &pid_of) {
        Ok(()) => data.len() as i64,
        Err(e) => e,
    }
}

/// pwrite64: Dateien an Stelle, Bildspeicher ab Versatz
fn sys_pwrite(fd: u64, buf: u64, n: u64, off: u64) -> i64 {
    if let Some(r) = crate::rawpart::sys_write(fd, buf, n, Some(off)) {
        return r;
    }
    let fb = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Fb(f)) => Some(f.1),
        _ => None,
    })
    .flatten();
    if let Some(i) = fb {
        let Some(data) = get(buf, n.min(1 << 25) as usize) else {
            return -EFAULT;
        };
        return crate::eingabe::fb_schreiben(i, off, &data);
    }
    // a memory object: the position is shared with other processes and is not touched
    if let Some(Some(m)) = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Mem(m, _)) => Some(m.clone()),
        _ => None,
    }) {
        let Some(data) = get(buf, n.min(1 << 25) as usize) else {
            return -EFAULT;
        };
        return m.write(off, &data).map_or_else(|e| e, |k| k as i64);
    }
    // sonst: Position merken, schreiben, zurücksetzen
    let alt = with(|p| match p.fd(fd).map(|d| &mut d.kind) {
        Some(FdKind::File { of, append, .. }) if !*append => {
            let a = of.pos();
            of.set_pos(off);
            Some(a)
        }
        _ => None,
    })
    .flatten();
    let Some(alt) = alt else { return -ESPIPE };
    let r = sys_write(fd, buf, n);
    with(|p| match p.fd(fd).map(|d| &mut d.kind) {
        Some(FdKind::File { of, .. }) => of.set_pos(alt),
        _ => {}
    });
    r
}

fn iov(base: u64, cnt: u64) -> Vec<(u64, u64)> {
    let Some(b) = get(base, (cnt.min(1024) * 16) as usize) else {
        return Vec::new();
    };
    b.chunks_exact(16)
        .filter_map(|c| Some((crate::le::u64_at(c, 0)?, crate::le::u64_at(c, 8)?)))
        .collect()
}

/// `writev`: the vectors one after another. A blocking write to a full pipe or socket waits and
/// goes on with the rest, as Linux (Wine's requests to its server are one `writev` and a short
/// write ends the program: "partial write"); the bytes of earlier rounds (`io_done`) are skipped
/// and added to the result by `continued`.
fn sys_writev(fd: u64, base: u64, cnt: u64) -> Res {
    let mut skip = with(|p| p.io_done).unwrap_or(0);
    let mut total = 0;
    for (b, l) in iov(base, cnt) {
        if l <= skip {
            skip -= l;
            continue;
        }
        let (b, l) = (b + skip, l - skip);
        skip = 0;
        match write_res(fd, b, l) {
            Res::Val(r) if r < 0 => return Res::Val(if total > 0 { total } else { r }),
            Res::Val(r) => {
                total += r;
                if (r as u64) < l.min(1 << 24) {
                    break;
                }
            }
            Res::Partial(done, w) => return Res::PartialSame(total as u64 + done, w),
            Res::Block(w) if total > 0 => return Res::PartialSame(total as u64, w),
            other => return other,
        }
    }
    Res::Val(total)
}

fn sys_readv(fd: u64, base: u64, cnt: u64) -> Res {
    let v = iov(base, cnt);
    let mut total = 0i64;
    for (b, l) in v {
        if l == 0 {
            continue;
        }
        match sys_read(fd, b, l, None) {
            Res::Val(r) if r < 0 => return Res::Val(if total > 0 { total } else { r }),
            Res::Val(r) => {
                total += r;
                if (r as u64) < l {
                    break;
                }
            }
            other => {
                if total > 0 {
                    return Res::Val(total);
                }
                return other;
            }
        }
    }
    Res::Val(total)
}

fn sys_open(dirfd: i64, path: u64, flags: u64, _mode: u64) -> i64 {
    let Some(p) = ustr(path) else { return -EFAULT };
    let nofollow = flags & 0x20000 != 0;
    let loc = match locate(dirfd, &p, !nofollow) {
        Ok(l) => l,
        Err(e) => return e,
    };
    if nofollow && link_at(&loc).is_some() {
        // a name that is taken is `EEXIST` for `O_CREAT|O_EXCL`, by a link too, as on Linux
        const O_CREAT_EXCL: u64 = 0x40 | 0x80;
        return if flags & O_CREAT_EXCL == O_CREAT_EXCL {
            -EEXIST
        } else {
            -ELOOP
        };
    }
    let path = loc.host.clone();
    let acc = flags & 3;
    let (creat, excl, trunc, append, dironly, cloexec) = (
        flags & 0x40 != 0,
        flags & 0x80 != 0,
        flags & 0x200 != 0,
        flags & 0x400 != 0,
        flags & 0x10000 != 0,
        flags & 0x80000 != 0,
    );
    let rights = with(|p| p.g.iso.rights).unwrap_or(Rights::NONE);
    // namespace handle /proc/<pid>/ns/{mnt,pid} (argument of setns)
    if path.starts_with("/proc/") {
        if let Some((tgid, entry)) = crate::procfs::pid_entry(&path) {
            if let Some(kind) = entry.strip_prefix("ns/") {
                let Some(ns) = proc::ns_ref(tgid, kind) else {
                    return -ENOENT;
                };
                return with(|p| {
                    p.add_fd(
                        Fd {
                            kind: FdKind::Ns(ns),
                            cloexec,
                            flags: flags as u32,
                        },
                        0,
                    )
                })
                .unwrap_or(-EBADF);
            }
            // /proc/self/fd/N of the own group: what the descriptor stands for (ofile/again.rs)
            if let Some(n) = entry
                .strip_prefix("fd/")
                .and_then(|n| n.parse::<u64>().ok())
            {
                return if tgid == proc::current_group() {
                    crate::ofile::reopen(n, flags)
                } else {
                    -EACCES
                };
            }
        }
        if acc != 0 && path == crate::firewall::FILE && !rights.has(Rights::NET_ADMIN) {
            return -EACCES;
        }
    }
    // limits are changed through the group tree and /proc/sys/fs/pipe-max-size: only with the right
    if acc != 0
        && (crate::groups::files::is_tree(&path) || path == PIPE_MAX_FILE)
        && !rights.has(Rights::MANAGE_GROUPS)
    {
        return -EACCES;
    }
    // drivers are bound and unbound through the device tree: only its control files, only with the right
    if acc != 0
        && crate::devices::sysfs::is_tree(&path)
        && !(crate::devices::sysfs::is_control(&path)
            && rights.has(crate::devices::sysfs::right_for(&path)))
    {
        return -EACCES;
    }
    // the maps of a user namespace: only the process itself, only while its own namespace is new
    let map = crate::isolation::userns::map_file(&path).map(|(pid, _)| String::from(pid));
    if let (Some(pid), true) = (&map, acc != 0) {
        if !crate::isolation::idmaps::may_write_map(pid) {
            return -EACCES;
        }
    } else if let Err(e) = crate::perm::open_gate(&path, acc, trunc, creat) {
        return e;
    }
    // a file beyond what memory holds, written piece by piece or opened to grow (ofile/large.rs)
    if !dironly && !(creat && excl) && !(acc != 0 && (trunc || loc.read_only)) {
        match crate::ofile::OpenFile::open_large(&path, acc != 0, max_file_bytes()) {
            Some(Ok(of)) => {
                return with(|p| {
                    p.add_fd(
                        Fd {
                            kind: FdKind::File {
                                of,
                                append,
                                write: acc != 0,
                                no_exec: loc.no_exec,
                            },
                            cloexec,
                            flags: flags as u32,
                        },
                        0,
                    )
                })
                .unwrap_or(-EBADF)
            }
            Some(Err(e)) => return e,
            None => {}
        }
    }
    // a large file of a disk, read only: not read as a whole (bigfile.rs)
    let read_only = acc == 0 && !creat && !trunc && !dironly;
    let in_pages = |(obj, file)| {
        let kind = FdKind::Mem(obj, crate::ofile::MemFile::new(Some(file), loc.no_exec));
        with(|p| {
            p.add_fd(
                Fd {
                    kind,
                    cloexec,
                    flags: flags as u32,
                },
                0,
            )
        })
        .unwrap_or(-EBADF)
    };
    if let Some(big) = read_only.then(|| crate::bigfile::open(&path)).flatten() {
        return in_pages(big);
    }
    // a file that is emptied is not read before: beyond what memory holds that was refused, and nobody could write a
    // file of more than 256 MiB anew (`ENOMEM`; G1, 25.12.2026)
    let emptied = trunc && acc != 0 && matches!(fs::stat(&path), Some((0, _)));
    let stored = crate::ofile::stored_mappings();
    let found = if emptied {
        Some(fs::Node::File(Arc::default()))
    } else {
        fs::open(&path)
    };
    if let (true, Some(fs::Node::Dev(fs::EIO_NODE))) = (read_only, &found) {
        if let Some(file) = crate::bigfile::open_refused(&path) {
            return in_pages(file);
        }
    }
    let kind = match found {
        Some(_) if creat && excl => return -EEXIST,
        Some(fs::Node::Dev(d)) => match d {
            fs::EIO_NODE => return -5,
            "null" => FdKind::Null,
            "zero" => FdKind::Zero,
            "urandom" | "random" => FdKind::Random,
            d if d.starts_with("ultar/part/") => {
                match crate::rawpart::open(d, acc != 0, rights.has(Rights::RAW_DEVICE)) {
                    Ok(k) => k,
                    Err(e) => return e,
                }
            }
            "ultar/disk" | "ultar/medium" => {
                let dev = path.strip_prefix("/dev/").unwrap_or("");
                match crate::rawpart::open_installer(dev, acc != 0, rights.has(Rights::RAW_DEVICE))
                {
                    Ok(k) => k,
                    Err(e) => return e,
                }
            }
            crate::rawpart::wechsel::DIR => match crate::rawpart::wechsel::open(
                path.strip_prefix("/dev/").unwrap_or(""),
                acc != 0,
                rights.has(Rights::MOUNT),
            ) {
                Ok(k) => k,
                Err(e) => return e,
            },
            crate::rawpart::platte::DIR => match crate::rawpart::platte::open(
                path.strip_prefix("/dev/").unwrap_or(""),
                acc != 0,
                rights.has(Rights::MOUNT),
            ) {
                Ok(k) => k,
                Err(e) => return e,
            },
            "ptmx" | "pts" => match open_pty(&path, rights) {
                Ok(k) => k,
                Err(e) => return e,
            },
            d if crate::svcdev::node(d).is_some() => match crate::svcdev::open(d, rights, flags) {
                Ok(k) => k,
                Err(e) => return e,
            },
            "fb0" | "fb1" | "fb2" | "fb3" => match {
                let i = d.as_bytes()[2] - b'0';
                if acc == 0 {
                    crate::eingabe::FbFd::lesend(i)
                } else {
                    crate::eingabe::FbFd::neu(i)
                }
            } {
                Some(f) => FdKind::Fb(Arc::new(f)),
                None => return -19,
            },
            "input/event0" | "input/event1" | "input/usb" => {
                let Some(art) = path.rsplit('/').next().and_then(crate::input::parse) else {
                    return -ENOENT;
                };
                FdKind::Eingabe(Arc::new(if acc == 1 {
                    crate::eingabe::EingabeFd::schreibend(art)
                } else {
                    crate::eingabe::EingabeFd::neu(art)
                }))
            }
            _ => FdKind::Console,
        },
        Some(fs::Node::Dir(ents)) => {
            if acc != 0 {
                return -EISDIR;
            }
            let Some(dir) = crate::ofile::OpenDir::open(&path, loc.view.clone(), loc.tag, ents)
            else {
                return -ENOMEM;
            };
            FdKind::Dir(dir)
        }
        Some(fs::Node::File(data)) => {
            if dironly {
                return -ENOTDIR;
            }
            if acc != 0 && loc.read_only {
                return -EROFS;
            }
            // O_TRUNC empties the file for every description of it, and the stored file at once (a
            // shell that opened `> file` for a child must not find the old bytes there later). What the disk
            // refuses is refused here, not at the `close` nobody looks at
            let of = if trunc && acc != 0 {
                if let Err(e) = fs::store_empty(&path) {
                    return e;
                }
                let of = crate::ofile::OpenFile::open_empty(&path);
                // (what a mapping changed was just being stored: the old bytes came back)
                if crate::ofile::stored_mappings() != stored {
                    let _ = fs::store_empty(&path);
                }
                of
            } else {
                let of = crate::ofile::OpenFile::open(&path, data);
                if let Some(of) = of
                    .as_ref()
                    .filter(|_| crate::ofile::stored_mappings() != stored)
                {
                    of.read_again();
                }
                of
            };
            let Some(of) = of else { return -ENOMEM };
            FdKind::File {
                of,
                append,
                write: acc != 0,
                no_exec: loc.no_exec,
            }
        }
        None if creat => {
            if loc.read_only {
                return -EROFS;
            }
            if loc.confined && kernel_tree(&path) {
                return -EPERM;
            }
            if let Err(e) = folder_of(&path) {
                return e;
            }
            // nothing can be created in the kernel's control trees; elsewhere the RAM tree may be full
            if path.starts_with("/proc/") || crate::groups::files::is_tree(&path) {
                return -EPERM;
            }
            if let Err(e) = fs::store_empty(&path) {
                return e;
            }
            crate::perm::created(&path, crate::perm::S_IFREG, _mode as u32);
            crate::ftime::entry(&path);
            let Some(of) = crate::ofile::OpenFile::open_empty(&path) else {
                return -ENOMEM;
            };
            // a new file too is written only through a descriptor opened for writing
            FdKind::File {
                of,
                append,
                write: acc != 0,
                no_exec: loc.no_exec,
            }
        }
        None => return -ENOENT,
    };
    with(|p| {
        p.add_fd(
            Fd {
                kind,
                cloexec,
                flags: flags as u32,
            },
            0,
        )
    })
    .unwrap_or(-EBADF)
}

/// Host paths at or below `/proc` and `/dev`: the kernel's own trees. They are the same for every
/// process, so a confined view (a cell) must not add, replace or remove entries there – such an entry
/// would land in the host's global tree, visible to the host and to every other cell.
fn kernel_tree(host: &str) -> bool {
    ["/proc", "/dev"]
        .iter()
        .any(|d| crate::isolation::mount::below(host, d).is_some())
}

/// Largest size of one file held in memory (RAM layer, tmpfs, descriptor buffers – a file that is
/// written is kept in memory until it is closed). A size beyond it is refused with `EFBIG` instead
/// of asking the kernel heap for it. 64 MiB on small machines; a sixty-fourth of the memory where
/// that is more, at most the largest piece the page allocator hands out in one (256 MiB; Beelink,
/// 96 GiB: 256 MiB). Writing a file to the disk piece by piece – any size – is still missing.
fn max_file_bytes() -> u64 {
    let largest = (4096u64 << crate::buddy::MAX_ORDER).min(256 << 20);
    (crate::mem::total_bytes() / 64).clamp(64 << 20, largest)
}
/// End of the user half of the address space (canonical lower half). An instruction pointer at or above
/// it is not canonical (or names the kernel half): `iretq` to such an address raises #GP in the kernel on a
/// real processor (and under KVM), so no user frame may carry one (signal.rs, proc.rs `load_elf`).
pub(crate) const USER_TOP: u64 = 0x8000_0000_0000;
const EFBIG: i64 = 27;

fn stat_buf(mode: u32, size: u64, ino: u64, rdev: u64) -> Vec<u8> {
    let mut b = vec![0u8; 144];
    b[0..8].copy_from_slice(&1u64.to_le_bytes());
    b[8..16].copy_from_slice(&ino.to_le_bytes());
    b[16..24].copy_from_slice(&1u64.to_le_bytes());
    b[24..28].copy_from_slice(&mode.to_le_bytes());
    b[40..48].copy_from_slice(&rdev.to_le_bytes());
    b[48..56].copy_from_slice(&size.to_le_bytes());
    b[56..64].copy_from_slice(&4096u64.to_le_bytes());
    b[64..72].copy_from_slice(&size.div_ceil(512).to_le_bytes());
    // pipes, sockets, devices: the start of the system, never "now" (a watcher would see a change)
    crate::ftime::put(&mut b, crate::ftime::started());
    b
}

/// `struct stat` of the entry at host path `host` with its real mode, owner and group (perm.rs);
/// `fallback` is the mode of an entry that has gone meanwhile.
fn stat_entry(host: &str, fallback: u32, size: u64) -> Vec<u8> {
    let a = crate::perm::of(host).unwrap_or(crate::perm::Attr {
        mode: fallback,
        uid: 0,
        gid: 0,
    });
    let mut b = stat_buf(
        a.mode,
        size,
        crate::perm::number(host),
        crate::perm::rdev(host),
    );
    // the place the entry lives on: one number per mount, tmpfs and kernel tree (OFFEN-PLAN 3.27)
    b[0..8].copy_from_slice(&fs::device_of(host).to_le_bytes());
    crate::ftime::put(&mut b, crate::ftime::of(host));
    let (uid, gid) = crate::isolation::idmaps::shown(a.uid, a.gid);
    b[28..32].copy_from_slice(&uid.to_le_bytes());
    b[32..36].copy_from_slice(&gid.to_le_bytes());
    // on ext4 the number of its inode, which a rename leaves alone, and for a regular file the link count
    // (two names of a hard link are one file; a directory's count would hide what is mounted or lies in
    // memory below it from a program that counts on it, `find`)
    if let Some((ino, links)) = fs::disk_ino_links(host) {
        b[8..16].copy_from_slice(&ino.to_le_bytes());
        if a.mode & 0o170000 == 0o100000 {
            b[16..24].copy_from_slice(&links.max(1).to_le_bytes());
        }
    }
    b
}

fn sys_fsync(fd: u64) -> i64 {
    crate::rawpart::sys_fsync(fd).unwrap_or_else(|| crate::ofile::fsync(fd))
}

/// `close`: a written file is stored first, and an error doing so is the result (ofile/durable.rs).
pub(crate) fn sys_close(fd: u64) -> i64 {
    match with(|p| p.g.fds.get_mut(fd as u32 as usize).and_then(Option::take)).flatten() {
        Some(f) => {
            crate::reclock::closing(&f);
            crate::ofile::close(f)
        }
        None => -EBADF,
    }
}

fn sys_stat_path(dirfd: i64, path: u64, buf: u64, flags: u64) -> i64 {
    let Some(p) = ustr(path) else { return -EFAULT };
    if p.is_empty() && flags & 0x1000 != 0 {
        return sys_fstat(dirfd as u64, buf);
    }
    let loc = match locate(dirfd, &p, flags & 0x100 == 0) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let path = loc.host.clone();
    let nofollow = flags & 0x100 != 0;
    if nofollow {
        if let Some(target) = link_at(&loc) {
            return if put(buf, &stat_entry(&path, 0o120777, target.len() as u64)) {
                0
            } else {
                -EFAULT
            };
        }
    }
    if path.starts_with("/proc/") {
        if let Some(r) = stat_proc_link(&path, buf, nofollow) {
            return r;
        }
    }
    let b = match fs::stat(&path) {
        // an open file has the size its descriptors see, not the one last stored
        Some((0, size)) => stat_entry(
            &path,
            0o100755,
            crate::ofile::open_size(&path).unwrap_or(size),
        ),
        Some((1, _)) => stat_entry(&path, 0o040755, 4096),
        Some(_) => stat_entry(&path, 0o020666, 0),
        None => return -ENOENT,
    };
    if put(buf, &b) {
        0
    } else {
        -EFAULT
    }
}

/// `stat` of a link in `/proc/<pid>` (`procfs::is_link`): the link itself without following it, else – a
/// descriptor of the calling process – what is behind it. `None`: no such link.
fn stat_proc_link(path: &str, buf: u64, nofollow: bool) -> Option<i64> {
    let (tgid, entry) = crate::procfs::pid_entry(path).filter(|e| crate::procfs::is_link(e.1))?;
    let n = entry
        .strip_prefix("fd/")
        .and_then(|n| n.parse::<u64>().ok());
    if n.is_some_and(|n| {
        tgid != proc::current_group() || with(|p| p.fd(n).is_none()).unwrap_or(true)
    }) {
        return Some(-ENOENT);
    }
    if !nofollow {
        return n.map(|n| sys_fstat(n, buf));
    }
    let mut b = stat_entry(path, 0o120777, 0);
    b[24..28].copy_from_slice(&0o120777u32.to_le_bytes());
    Some(if put(buf, &b) { 0 } else { -EFAULT })
}

/// `struct stat` of an open file without a name: its own attributes, no link.
fn stat_gone(g: &crate::ofile::Gone) -> Vec<u8> {
    let mut b = stat_buf(g.attr.mode, g.size, g.ino, 0);
    b[0..8].copy_from_slice(&fs::device_of(&g.path).to_le_bytes());
    b[16..24].copy_from_slice(&0u64.to_le_bytes());
    let (uid, gid) = crate::isolation::idmaps::shown(g.attr.uid, g.attr.gid);
    b[28..32].copy_from_slice(&uid.to_le_bytes());
    b[32..36].copy_from_slice(&gid.to_le_bytes());
    b
}

fn sys_fstat(fd: u64, buf: u64) -> i64 {
    // removed or replaced while it is open: this file, not what stands at its name now
    if let Some(gone) = crate::ofile::gone(fd) {
        return if put(buf, &stat_gone(&gone)) {
            0
        } else {
            -EFAULT
        };
    }
    // a file's attributes are looked up after the process lock is released (a look into /proc takes it)
    let b = with(|p| {
        let d = p.fd(fd)?;
        Some(match &d.kind {
            FdKind::Console => Ok(stat_buf(0o020620, 0, 3, (136 << 8) | 0)),
            FdKind::Null | FdKind::Zero | FdKind::Random => {
                Ok(stat_buf(0o020666, 0, 4, (1 << 8) | 3))
            }
            // renamed since it was opened: the entry it is now
            FdKind::File { of, .. } => Err((of.node().last(), 0o100755, of.len())),
            FdKind::Mem(m, d) if d.file.is_some() => Err((
                d.file.as_ref().map(|n| n.last()).unwrap_or_default(),
                0o100755,
                m.size(),
            )),
            // a memory object: its size, and as many 512-byte blocks as its pages hold (all of it is allocated)
            FdKind::Mem(m, _) => {
                let mut b = stat_buf(0o100600, m.size(), 13, 0);
                b[64..72].copy_from_slice(&(m.pages() * 8).to_le_bytes());
                Ok(b)
            }
            FdKind::Dir(d) => Err((d.node.last(), 0o040755, 4096)),
            FdKind::PipeR(_) | FdKind::PipeW(_) => Ok(stat_buf(0o010600, 0, 5, 0)),
            FdKind::Sock(h) => Ok(stat_buf(0o140777, 0, 6 + h.0 as u64, 0)),
            FdKind::SigFd(_) => Ok(stat_buf(0o000600, 0, 7, 0)),
            FdKind::UnixConn(..) | FdKind::UnixSock(_) => Ok(stat_buf(0o140777, 0, 8, 0)),
            FdKind::Pty(_, _, e) if e.master => Ok(stat_buf(0o020666, 0, 15, 5 << 8 | 2)),
            FdKind::Pty(_, _, e) => Ok(stat_buf(
                0o020620,
                0,
                15,
                136 << 8 | (e.pty.num as u64 & 0xff),
            )),
            FdKind::Epoll(_) | FdKind::EventFd(..) | FdKind::TimerFd(_) => {
                Ok(stat_buf(0o000600, 0, 9, 0))
            }
            FdKind::Fb(f) => Err((alloc::format!("/dev/fb{}", f.1), 0o020600, 0)),
            FdKind::Eingabe(e) => Err((alloc::format!("/dev/input/event{}", e.0), 0o020600, 0)),
            FdKind::Ns(_) => Ok(stat_buf(0o100444, 0, 12, 0)),
            FdKind::RawPart(r) => Ok(stat_buf(0o060600, r.size(), 13, 0)),
            FdKind::Tun(_) => Ok(stat_buf(
                0o020600,
                0,
                14,
                crate::svcdev::rdev(crate::svcdev::tun::NODE).unwrap_or(0),
            )),
            FdKind::Hci(_) | FdKind::Uinput(_) => Ok(stat_buf(0o020600, 0, 14, 0)),
            FdKind::Pci(_) => Ok(stat_buf(
                0o020600,
                0,
                14,
                crate::svcdev::rdev(crate::svcdev::pci::NODE).unwrap_or(0),
            )),
            FdKind::Pcm(_) => Ok(stat_buf(
                0o020600,
                0,
                14,
                crate::svcdev::rdev(crate::svcdev::pcm::NODE).unwrap_or(0),
            )),
            FdKind::Kamera(k) => Ok(stat_buf(
                0o020600,
                0,
                14,
                crate::svcdev::rdev(k.2).unwrap_or(0),
            )),
            FdKind::Dri(_) => Ok(stat_buf(
                0o020600,
                0,
                14,
                crate::svcdev::rdev(crate::svcdev::dri::NODE).unwrap_or(0),
            )),
            FdKind::Accel(_) => Ok(stat_buf(
                0o020600,
                0,
                14,
                crate::svcdev::rdev(crate::svcdev::accel::NODE).unwrap_or(0),
            )),
        })
    })
    .flatten();
    match b.map(|r| r.unwrap_or_else(|(path, mode, size)| stat_entry(&path, mode, size))) {
        Some(b) => {
            if put(buf, &b) {
                0
            } else {
                -EFAULT
            }
        }
        None => -EBADF,
    }
}

fn sys_lseek(fd: u64, off: i64, wh: u64) -> i64 {
    if let Some(r) = crate::rawpart::sys_lseek(fd, off, wh) {
        return r;
    }
    with(|p| {
        let Some(d) = p.fd(fd) else { return -EBADF };
        match &mut d.kind {
            FdKind::File { of, .. } => {
                let base = match wh {
                    0 => 0,
                    1 => of.pos() as i64,
                    2 => of.len() as i64,
                    _ => return -EINVAL,
                };
                let n = base + off;
                if n < 0 {
                    return -EINVAL;
                }
                of.set_pos(n as u64);
                n
            }
            FdKind::Dir(d) => d.seek(off, wh),
            FdKind::Mem(m, d) => {
                let base = match wh {
                    0 => 0,
                    1 => d.pos.load(Ordering::SeqCst) as i64,
                    2 => m.size() as i64,
                    _ => return -EINVAL,
                };
                let n = base.saturating_add(off);
                if n < 0 {
                    return -EINVAL;
                }
                d.pos.store(n as u64, Ordering::SeqCst);
                n
            }
            FdKind::Null | FdKind::Zero | FdKind::Random => 0,
            _ => -ESPIPE,
        }
    })
    .unwrap_or(-EBADF)
}

fn sys_readlink(dirfd: i64, path: u64, buf: u64, n: u64) -> i64 {
    let Some(p) = ustr(path) else { return -EFAULT };
    let loc = match locate(dirfd, &p, false) {
        Ok(l) => l,
        Err(e) => return e,
    };
    // /proc/<pid>/exe (own process) and /proc/<pid>/ns/*; otherwise a symbolic link of the file tree
    let entry = if loc.host.starts_with("/proc/") {
        crate::procfs::pid_entry(&loc.host)
    } else {
        None
    };
    let own = |tgid: u64| tgid == proc::current_group();
    // /proc/self is a link to the own number (as the reader's pid namespace counts)
    let entry = if loc.host == "/proc/self" {
        Some((0, "self"))
    } else {
        entry
    };
    let t = match entry {
        Some((_, "self")) => alloc::format!("{}", with(|p| shown(p, p.tgid)).unwrap_or(0)),
        Some((tgid, "exe")) if own(tgid) => with(|p| p.g.exe.clone()).unwrap_or_default(),
        Some((tgid, "cwd")) if own(tgid) => with(|p| p.g.cwd.clone()).unwrap_or_default(),
        Some((tgid, "root")) if own(tgid) => String::from("/"),
        Some((tgid, e)) if own(tgid) && e.starts_with("fd/") => {
            let Some(n) = e[3..].parse::<u64>().ok() else {
                return -ENOENT;
            };
            match with(|p| {
                let v = View::of(&p.g.iso);
                p.fd(n).map(|d| crate::procfs::fd_link(d, &v))
            })
            .flatten()
            {
                Some(t) => t,
                None => return -ENOENT,
            }
        }
        Some((tgid, e @ ("ns/mnt" | "ns/pid" | "ns/user"))) => {
            match crate::procfs::ns_name(tgid, &e[3..]) {
                Some(name) => name,
                None => return -ENOENT,
            }
        }
        Some(_) => return -EINVAL,
        None => match link_at(&loc) {
            Some(target) => target,
            None => return -EINVAL,
        },
    };
    let b = &t.as_bytes()[..t.len().min(n as usize)];
    if put(buf, b) {
        b.len() as i64
    } else {
        -EFAULT
    }
}

fn sys_sendfile(out: u64, inp: u64, offp: u64, count: u64) -> Res {
    // the input file's buffer is shared, not copied
    let src = with(|p| match p.fd(inp) {
        // a file opened write-only is no source, as it cannot be read
        Some(d) if crate::ofile::write_only(d) => Err(-EBADF),
        // a file that is not held in memory is no source (`EINVAL`: the caller reads and writes)
        Some(Fd {
            kind: FdKind::File { of, .. },
            ..
        }) if !of.spooled() => Ok((of.data(), of.pos())),
        _ => Err(-EINVAL),
    })
    .unwrap_or(Err(-EINVAL));
    let (data, pos) = match src {
        Ok(s) => s,
        Err(e) => return Res::Val(e),
    };
    // with an offset pointer the input is read from `*offp` and `*offp` moves, the file position stays
    // (Linux); before 21.12.2026 the file position was taken and `*offp` never written (SEC-7)
    let start = if offp != 0 {
        match get(offp, 8) {
            Some(b) => u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
            None => return Res::Val(-EFAULT),
        }
    } else {
        pos
    };
    let s = (start.min(data.len() as u64)) as usize;
    let e = s
        .saturating_add(count.min(1 << 24) as usize)
        .min(data.len());
    if s == e {
        return Res::Val(0);
    }
    let r = write_bytes(out, &data[s..e]);
    // the position (or *offp) moves by what was really written
    if let Res::Val(n) = &r {
        if *n > 0 && offp != 0 {
            if !put(offp, &(s as u64 + *n as u64).to_le_bytes()) {
                return Res::Val(-EFAULT);
            }
        } else if *n > 0 {
            with(|p| {
                if let Some(FdKind::File { of, .. }) = p.fd(inp).map(|d| &d.kind) {
                    of.set_pos(s as u64 + *n as u64);
                }
            });
        }
    }
    r
}

/// Bytes aus dem Kern an einen Dateideskriptor schreiben. A full pipe takes what fits (short
/// count); if nothing fits the caller waits and repeats the call, or gets `EAGAIN`.
fn write_bytes(fd: u64, data: &[u8]) -> Res {
    // a file is written after the process lock is released, as in `sys_write`: the file system may wait
    // for a disk that a driver process serves, and that wait needs the process lock (proc::lend)
    let mut file = None;
    let mut xfsz = false;
    let r = with(|p| {
        let fsize = p.g.rlim.weich(crate::rlimit::FSIZE);
        let Some(d) = p.fd(fd) else {
            return Err(Res::Val(-EBADF));
        };
        let nonblock = d.flags & 0x800 != 0;
        match &mut d.kind {
            FdKind::Console => Ok(None),
            FdKind::Null => Ok(Some(data.len())),
            FdKind::File {
                of,
                write: true,
                append,
                ..
            } => {
                // RLIMIT_FSIZE as in `sys_write` (sendfile, sendmsg into a file): cut at the limit, at or
                // beyond it EFBIG and SIGXFSZ (rlimit::regel)
                let start = if *append { of.len() } else { of.pos() };
                let Some(n) = crate::rlimit::regel::schreiben_kuerzen(fsize, start, data.len())
                else {
                    xfsz = true;
                    return Err(Res::Val(-27));
                };
                file = Some((of.clone(), *append, n));
                Ok(Some(n))
            }
            FdKind::PipeW(pp) | FdKind::UnixConn(_, pp) | FdKind::Pty(_, pp, _) => {
                if pp.read_closed() {
                    p.pending |= 1 << (crate::signal::SIGPIPE - 1);
                    return Err(Res::Val(-EPIPE));
                }
                pipe_write(pp, data, nonblock).map(Some)
            }
            _ => Err(Res::Val(-EBADF)),
        }
    })
    .unwrap_or(Err(Res::Val(-EBADF)));
    if xfsz {
        with(|p| p.pending |= 1 << (25 - 1)); // SIGXFSZ
    }
    if let Some((of, append, n)) = file {
        return Res::Val(write_file(&of, append, &data[..n]).map_or_else(|e| e, |()| n as i64));
    }
    match r {
        Ok(None) => {
            crate::heap::kernel(|| echo(data));
            Res::Val(data.len() as i64)
        }
        Ok(Some(n)) => Res::Val(n as i64),
        Err(r) => r,
    }
}

/// `statfs(path, buf)` / `fstatfs(fd, buf)`: a path in a RAM tree (tmpfs, the host's RAM layer)
/// reports that tree's quota and use; what is on no file system the machine's memory. A descriptor stands
/// for its file: where that lies now, not where it was opened.
fn sys_statfs(by_fd: bool, what: u64, buf: u64) -> i64 {
    let host = if by_fd {
        match with(|p| {
            p.fd(what).map(|d| match &d.kind {
                FdKind::File { of, .. } => Some(of.node().last()),
                FdKind::Dir(d) => Some(d.node.last()),
                FdKind::Mem(_, d) => d.file.as_ref().map(|n| n.last()),
                _ => None,
            })
        })
        .flatten()
        {
            Some(host) => host,
            None => return -EBADF,
        }
    } else {
        let Some(p) = ustr(what) else { return -EFAULT };
        match locate(-100, &p, true) {
            Ok(l) if fs::stat(&l.host).is_none() => return -ENOENT,
            Ok(l) => Some(l.host),
            Err(e) => return e,
        }
    };
    let (total, free, kind) = (
        crate::mem::total_bytes(),
        crate::mem::free_bytes(),
        0xEF53u64,
    );
    // RAM trees: their quota; an ext4: its own counts (a program that checks for room before it
    // writes – an installer, ART – must not see the machine's memory instead); else the memory
    let (kind, bs, blocks, bfree, bavail, files, ffree) =
        if let Some((used, quota)) = host.as_deref().and_then(fs::ram_usage) {
            let free = quota.saturating_sub(used) / 4096;
            (
                0x0102_1994,
                4096,
                quota / 4096,
                free,
                free,
                1 << 20,
                1 << 19,
            )
        } else if let Some((bs, blocks, free, avail, inodes, ifree)) =
            host.as_deref().and_then(fs::ext4_space)
        {
            (kind, bs, blocks, free, avail, inodes, ifree)
        } else if let Some((bs, blocks, free, avail, inodes, ifree)) =
            host.as_deref().and_then(fs::mount_space)
        {
            // a FAT/exFAT/NTFS volume beside "/": its size, not the machine's memory
            (0x4d44, bs, blocks, free, avail, inodes, ifree)
        } else {
            (
                kind,
                4096,
                total / 4096,
                free / 4096,
                free / 4096,
                1 << 20,
                1 << 19,
            )
        };
    let mut b = vec![0u8; 120];
    let w = |b: &mut Vec<u8>, o: usize, v: u64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    w(&mut b, 0, kind);
    w(&mut b, 8, bs);
    w(&mut b, 16, blocks);
    w(&mut b, 24, bfree);
    w(&mut b, 32, bavail);
    w(&mut b, 40, files);
    w(&mut b, 48, ffree);
    w(&mut b, 64, 255);
    w(&mut b, 72, bs);
    if put(buf, &b) {
        0
    } else {
        -EFAULT
    }
}

fn sys_rename(od: i64, op: u64, nd: i64, np: u64) -> i64 {
    let (Some(o), Some(n)) = (ustr(op), ustr(np)) else {
        return -EFAULT;
    };
    let (ol, nl) = match (locate(od, &o, false), locate(nd, &n, false)) {
        (Ok(o), Ok(n)) => (o, n),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    // a mount point is no entry of its own: renaming it (or over it) would move or replace what it shows
    if ol.mount_point || nl.mount_point {
        return -EBUSY;
    }
    if ol.read_only || nl.read_only {
        return -EROFS;
    }
    // nothing can be renamed into /proc or /dev (a rename must not reach the kernel's control files)
    if kernel_tree(&nl.host) || ol.confined && kernel_tree(&ol.host) {
        return -EPERM;
    }
    if let Err(e) =
        crate::perm::may_remove(&ol.host).and_then(|_| crate::perm::may_remove(&nl.host))
    {
        return e;
    }
    if let Some(target) = link_at(&ol) {
        return rename_link(&ol, &nl, &target);
    }
    // a socket node moves as a node, with its listener: copying its (empty) bytes made a regular file
    // nobody could connect to, in the way of the next bind (the browser's engine socket, Beelink
    // 10.12.2026: "entity already exists" on its second start)
    if matches!(crate::perm::of(&ol.host), Some(a) if a.mode & crate::perm::S_IFMT == crate::perm::S_IFSOCK)
    {
        return rename_socket(&ol.host, &nl.host);
    }
    // a directory: an empty one moves (a new empty directory with its mode and owner, the old one
    // removed – how dpkg puts every new directory in place); one with entries is not moved by copying
    // one file's bytes: the caller copies the tree and removes the old one, as across file systems
    if matches!(fs::stat(&ol.host), Some((1, _))) {
        return rename_empty_dir(&ol.host, &nl.host);
    }
    let onto_link = link_at(&nl).is_some();
    rename_file(ol.host, nl.host, onto_link)
}

/// `rename` of the symbolic link at `ol` (to `target`): moved as a link, within tmpfs or on a disk where the caller
/// could make one (`isolation/links.rs`); it stays whose it was.
fn rename_link(ol: &Loc, nl: &Loc, target: &str) -> i64 {
    let tmp = crate::isolation::tmpfs::is_private(&nl.host);
    let disk = !tmp
        && !crate::isolation::tmpfs::is_private(&ol.host)
        && crate::isolation::links::maker(nl).is_some();
    if !tmp && !disk {
        return -EXDEV;
    }
    let owner = fs::disk_link(&ol.host).map_or((0, 0), |(_, uid, gid)| (uid, gid));
    if matches!(fs::stat(&nl.host), Some((1, _))) && link_at(&nl).is_none() {
        return -EISDIR;
    }
    // (a file that stood there is replaced, not written through the link later: ofile/node.rs)
    crate::ofile::still([&nl.host, &nl.host], || {
        crate::ofile::leaving(&nl.host);
        fs::unlink(&nl.host);
        crate::ofile::removed(&nl.host);
    });
    let made = if tmp {
        crate::isolation::tmpfs::symlink(&nl.host, target)
            .then_some(())
            .ok_or(-EEXIST)
    } else {
        fs::disk_symlink(&nl.host, target, owner)
    };
    if let Err(e) = made {
        return e;
    }
    if tmp {
        crate::perm::moved(&ol.host, &nl.host);
    } else {
        crate::perm::forget(&ol.host);
    }
    fs::unlink(&ol.host);
    0
}

/// The folder of the new name `n` must be there (in memory a file was put below a missing one, where
/// nobody lists it).
fn folder_of(n: &str) -> Result<(), i64> {
    match fs::stat(&fs::normalize(n, "..")) {
        Some((1, _)) => Ok(()),
        Some(_) => Err(-ENOTDIR),
        None => Err(-ENOENT),
    }
}

/// `rename` of a file at host path `o` to `n`; `replaced_link`: a symbolic link stands there.
fn rename_file(o: String, n: String, replaced_link: bool) -> i64 {
    // a link at the new name is replaced, not written through
    if fs::stat(&o).is_none() {
        return -ENOENT;
    }
    // onto itself: nothing to do (the copy below removed the file; open descriptions lost its name)
    if o == n {
        return 0;
    }
    if let Err(e) = folder_of(&n) {
        return e;
    }
    if matches!(fs::stat(&n), Some((1, _))) && !replaced_link {
        return -EISDIR;
    }
    // nothing is stored under either name meanwhile (ofile/node.rs)
    crate::ofile::still([&o, &n], || replace_file(&o, &n, replaced_link))
}

/// The renaming itself ([`rename_file`]).
fn replace_file(o: &str, n: &str, replaced_link: bool) -> i64 {
    crate::ofile::leaving(n);
    // on one disk only the name moves: a file of any size at once, and a power cut leaves the old or
    // the new state (3.9, 7.35 a)
    if let Some(done) = fs::rename_disk_file(o, n) {
        if let Err(e) = done {
            return e;
        }
        // two names of one file: both stay (POSIX)
        if fs::stat(o).is_some() {
            return 0;
        }
        crate::perm::moved(o, n);
        crate::ofile::renamed(o, n);
        return 0;
    }
    let Some(data) = fs::read_all(o) else {
        return -ENOENT;
    };
    if replaced_link {
        fs::unlink(n);
    }
    if let Err(e) = fs::store_file_res(n, data) {
        return e;
    }
    crate::ftime::entry(n);
    // mode, owner and times go with the entry (before the old name – and its record – is removed)
    crate::perm::moved(o, n);
    crate::ftime::moved(o, n);
    if !fs::unlink(o) {
        return -EROFS;
    }
    crate::ofile::renamed(o, n);
    0
}

/// `rename` of a socket node (checks done by the caller): the node goes to the RAM layer at `new`
/// with its type, mode and owner, a listener bound at `old` is reached at `new` from now on.
fn rename_socket(old: &str, new: &str) -> i64 {
    if old == new {
        return 0;
    }
    match fs::stat(new) {
        Some((1, _)) => return -EISDIR,
        Some(_) => {
            if !fs::unlink(new) {
                return -EROFS;
            }
            crate::perm::forget(new);
        }
        None => {}
    }
    if !crate::isolation::tmpfs::store(new, Arc::new(Vec::new())) {
        return -ENOSPC;
    }
    crate::perm::moved(old, new);
    crate::ftime::moved(old, new);
    crate::ftime::beside(new);
    fs::unlink(old);
    listeners_moved(old, new);
    0
}

/// The listeners bound at `old`, and those below it when it is a directory, are reached at `new` from now on.
fn listeners_moved(old: &str, new: &str) {
    // the list is locked before a socket (as everywhere)
    let mut list = UNIX_LISTEN.lock();
    for (path, sock, _) in list.iter_mut() {
        let Some(rest) = path
            .strip_prefix(old)
            .filter(|r| r.is_empty() || r.starts_with('/'))
        else {
            continue;
        };
        let now = alloc::format!("{new}{rest}");
        if let Some(sock) = sock.upgrade() {
            if let proc::UnixState::Listening(at, _) = &mut *sock.lock() {
                crate::heap::kernel(|| *at = now.clone());
            }
        }
        crate::heap::kernel(|| *path = now.clone());
    }
}

/// The entries of the directory at `host` (none for anything else).
fn dir_has_entries(host: &str) -> bool {
    matches!(fs::open(host), Some(fs::Node::Dir(e)) if e.iter().any(|d| d.name != "." && d.name != ".."))
}

/// `rename` of a directory (checks done by the caller): an empty one onto a free name or an empty
/// directory; one with entries see [`rename_full_dir`]. Else `ENOTEMPTY` or `ENOTDIR` (the target).
fn rename_empty_dir(old: &str, new: &str) -> i64 {
    if old == new {
        return 0;
    }
    if new.starts_with(&alloc::format!("{old}/")) {
        return -EINVAL;
    }
    if let Err(e) = folder_of(new) {
        return e;
    }
    if dir_has_entries(old) {
        return rename_full_dir(old, new);
    }
    match fs::stat(new) {
        Some((1, _)) if dir_has_entries(new) => return -ENOTEMPTY,
        Some((1, _)) => {
            if !fs::unlink(new) {
                return -EROFS;
            }
            crate::perm::forget(new);
        }
        Some(_) => return -ENOTDIR,
        None => {}
    }
    if !fs::mkdir(new) {
        return -EROFS;
    }
    crate::perm::moved(old, new);
    crate::ftime::moved(old, new);
    crate::ofile::renamed_tree(old, new);
    if !fs::unlink(old) {
        crate::ofile::renamed_tree(new, old);
        // put things back: the old directory stays, the new one goes (never refused memory itself)
        crate::heap::undo(|| {
            crate::perm::moved(new, old);
            fs::unlink(new);
        });
        return -EROFS;
    }
    0
}

/// `rename` of a directory with entries: moved in its tree in memory or on its file system, onto a free name or
/// an empty directory (removed first, made again if the move fails). Elsewhere `EXDEV`: the caller copies the
/// tree, as across file systems (the Linux component's new area could not take the old one's place).
fn rename_full_dir(old: &str, new: &str) -> i64 {
    if !fs::dir_movable(old, new) {
        return -EXDEV;
    }
    let emptied = match fs::stat(new) {
        Some((1, _)) if dir_has_entries(new) => return -ENOTEMPTY,
        Some((1, _)) => {
            if !fs::unlink(new) {
                return -EROFS;
            }
            true
        }
        Some(_) => return -ENOTDIR,
        None => false,
    };
    // (what is open below is not stored at its old place meanwhile, ofile/node.rs)
    let moved = crate::ofile::still([old, new], || {
        fs::rename_dir(old, new)?;
        if emptied {
            crate::perm::forget(new);
        }
        crate::perm::moved_tree(old, new);
        crate::ftime::renamed_tree(old, new);
        crate::ofile::renamed_tree(old, new);
        listeners_moved(old, new);
        Ok(())
    });
    match moved {
        Ok(()) => 0,
        Err(e) => {
            if emptied {
                crate::heap::undo(|| fs::mkdir(new));
            }
            e
        }
    }
}

/// `link(old, new)` / `linkat(…, flags)`: on one writable ext4 a real hard link (one inode, two names,
/// `st_nlink` 2); elsewhere (tmpfs, the memory layer, across file systems) a copy of the regular file
/// with its mode and owner – what dpkg needs for its backup of the status file. Directories, links and
/// device nodes are refused.
fn sys_link(od: i64, op: u64, nd: i64, np: u64, flags: u64) -> i64 {
    const AT_SYMLINK_FOLLOW: u64 = 0x400;
    const AT_EMPTY_PATH: u64 = 0x1000;
    if flags & !(AT_SYMLINK_FOLLOW | AT_EMPTY_PATH) != 0 || flags & AT_EMPTY_PATH != 0 {
        return -EINVAL;
    }
    let (Some(o), Some(n)) = (ustr(op), ustr(np)) else {
        return -EFAULT;
    };
    let (ol, nl) = match (
        locate(od, &o, flags & AT_SYMLINK_FOLLOW != 0),
        locate(nd, &n, false),
    ) {
        (Ok(o), Ok(n)) => (o, n),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    if nl.mount_point || fs::stat(&nl.host).is_some() || link_at(&nl).is_some() {
        return -EEXIST;
    }
    if nl.read_only {
        return -EROFS;
    }
    if kernel_tree(&nl.host) || kernel_tree(&ol.host) {
        return -EPERM;
    }
    if link_at(&ol).is_some() {
        return -EPERM;
    }
    match fs::stat(&ol.host) {
        Some((0, _)) => {}
        Some(_) => return -EPERM,
        None => return -ENOENT,
    }
    if let Err(e) =
        crate::perm::check(&ol.host, crate::perm::R).and_then(|_| crate::perm::may_create(&nl.host))
    {
        return e;
    }
    // on one ext4: a real link (one inode, two names); elsewhere a copy
    match fs::disk_hard_link(&ol.host, &nl.host) {
        Some(Ok(())) => return 0,
        Some(Err(e)) => return e,
        None => {}
    }
    let Some(data) = fs::read_all(&ol.host) else {
        return -ENOENT;
    };
    let attr = crate::perm::of(&ol.host);
    if let Err(e) = fs::store_file_res(&nl.host, data) {
        return e;
    }
    if let Some(a) = attr {
        crate::perm::store(&nl.host, a);
    }
    0
}

pub(crate) fn sys_ftruncate(fd: u64, len: u64) -> i64 {
    let obj = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Mem(m, _)) => Some(m.clone()),
        _ => None,
    })
    .flatten();
    if let Some(m) = obj {
        // RLIMIT_FSIZE: growing beyond the limit is EFBIG + SIGXFSZ (rlimit::regel)
        if let Err(e) = crate::rlimit::fsize_laenge(m.size(), len) {
            return e;
        }
        // the pages are charged to the caller's group (set for this call)
        return m.set_size(len).map_or_else(|e| e, |()| 0);
    }
    // the file is taken under the process lock and changed after it: `fs::grow` asks the mount table,
    // which a call that waits for a disk behind a driver process may hold (proc::lend needs the lock)
    let file = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::File {
            of, write: true, ..
        }) => Ok(of.clone()),
        _ => Err(-EINVAL),
    })
    .unwrap_or(Err(-EBADF));
    let of = match file {
        Ok(f) => f,
        Err(e) => return e,
    };
    if let Err(e) = crate::rlimit::fsize_laenge(of.len(), len) {
        return e;
    }
    let _one = of.node().hold_bytes();
    // a file not held in memory, or too large to be: on its disk (ofile/large.rs)
    if let Some(done) = of.resize(len, max_file_bytes()) {
        return match done {
            Ok(()) => {
                crate::filemap::truncated(of.node(), false, len);
                0
            }
            Err(e) => e,
        };
    }
    let path = of.node().last();
    let changed = of.change(|data| {
        if len as usize > data.len() && !fs::grow(&path, len) {
            return Err(-ENOSPC);
        }
        match file_room(data, len as usize) {
            Some(v) => v.resize(len as usize, 0),
            None => return Err(-ENOMEM),
        }
        crate::filemap::truncated(of.node(), true, len);
        Ok(())
    });
    if changed.is_ok() && crate::filemap::of_disk(of.node()) {
        crate::filemap::truncated(of.node(), false, len);
    }
    changed.err().unwrap_or(0)
}

fn sys_mkdir(dirfd: i64, path: u64, mode: u64) -> i64 {
    let Some(p) = ustr(path) else { return -EFAULT };
    let loc = match locate(dirfd, &p, false) {
        Ok(loc) => loc,
        Err(e) => return e,
    };
    // an existing entry first, as on Linux: `mkdir -p` of a directory on a read-only mount succeeds
    if fs::stat(&loc.host).is_some() {
        return -EEXIST;
    }
    if loc.read_only {
        return -EROFS;
    }
    if loc.confined && kernel_tree(&loc.host) {
        return -EPERM;
    }
    // (in memory a directory was made below a missing one, which was there only as long as it; 25.12.2026)
    if let Err(e) = folder_of(&loc.host) {
        return e;
    }
    if crate::perm::may_create(&loc.host).is_err() {
        return -EACCES;
    }
    match fs::mkdir_res(&loc.host) {
        Ok(()) => {
            crate::perm::created(&loc.host, crate::perm::S_IFDIR, mode as u32);
            0
        }
        Err(e) => e,
    }
}

/// `unlink` (`dir` = false) and `rmdir` (`dir` = true): each removes only its own kind – `unlink` of a
/// directory is `EISDIR`, `rmdir` of anything else (a file, a link) `ENOTDIR`. dpkg tells a file from a
/// directory exactly so (`rmdir` must answer `ENOTDIR`); a kernel that removed the file instead made dpkg
/// refuse every package ("package metadata contained directory").
fn sys_unlink(dirfd: i64, path: u64, dir: bool) -> i64 {
    let Some(p) = ustr(path) else { return -EFAULT };
    if dir && (p == "." || p.ends_with("/.")) {
        return -EINVAL;
    }
    let loc = match locate(dirfd, &p, false) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let is_dir = link_at(&loc).is_none() && matches!(fs::stat(&loc.host), Some((1, _)));
    match (
        dir,
        is_dir,
        fs::stat(&loc.host).is_some() || link_at(&loc).is_some(),
    ) {
        (_, _, false) => return -ENOENT,
        (true, false, true) => return -ENOTDIR,
        (false, true, true) => return -EISDIR,
        _ => {}
    }
    // removing a mount point would remove what it shows (the bound file or directory of the host)
    if loc.mount_point {
        return -EBUSY;
    }
    if loc.read_only {
        return -EROFS;
    }
    if loc.confined && kernel_tree(&loc.host) {
        return -EPERM;
    }
    let path = loc.host;
    if let Err(e) = crate::perm::may_remove(&path) {
        return e;
    }
    // a tmpfs would drop the directory's own entry and keep what is in it
    if dir && crate::isolation::tmpfs::is_private(&path) && dir_has_entries(&path) {
        return -ENOTEMPTY;
    }
    let gone = crate::ofile::still([&path, &path], || {
        crate::ofile::leaving(&path);
        let gone = fs::unlink(&path);
        if gone {
            crate::perm::forget(&path);
            crate::ofile::removed(&path);
        }
        gone
    });
    if gone {
        0
    } else if dir_has_entries(&path) {
        -ENOTEMPTY
    } else if fs::stat(&path).is_some() {
        -EROFS
    } else {
        -ENOENT
    }
}

fn sys_getcwd(buf: u64, size: u64) -> i64 {
    let cwd = with(|p| p.g.cwd.clone()).unwrap_or_default();
    if cwd.len() + 1 > size as usize {
        return -ERANGE;
    }
    let mut b = cwd.into_bytes();
    b.push(0);
    if put(buf, &b) {
        b.len() as i64
    } else {
        -EFAULT
    }
}

fn sys_chdir(path: u64) -> i64 {
    let Some(p) = ustr(path) else { return -EFAULT };
    let loc = match locate(-100, &p, true) {
        Ok(l) => l,
        Err(e) => return e,
    };
    match fs::stat(&loc.host) {
        Some((1, _)) if crate::perm::check(&loc.host, crate::perm::X).is_err() => -EACCES,
        Some((1, _)) => {
            with(|p| p.g.cwd = loc.view);
            0
        }
        Some(_) => -ENOTDIR,
        None => -ENOENT,
    }
}

/// `open` of `/dev/ptmx` (a new terminal, its master) or `/dev/pts/<n>` (that terminal's slave, for the
/// user that opened its master – or a holder of `FILE_ADMIN`).
fn open_pty(path: &str, rights: Rights) -> Result<FdKind, i64> {
    let uid = with(|p| p.g.iso.cred.uid[1]).unwrap_or(u32::MAX);
    let ends = match path
        .strip_prefix("/dev/pts/")
        .and_then(|n| n.parse::<u32>().ok())
    {
        Some(n) => crate::pty::open_slave(n, uid, rights.has(Rights::FILE_ADMIN))?,
        None => crate::pty::open_master(uid)?,
    };
    Ok(FdKind::Pty(ends.0, ends.1, ends.2))
}

/// Terminal requests on a pseudo-terminal end (`None`: the descriptor is not one).
fn pty_ioctl(fd: u64, req: u64, arg: u64) -> Option<i64> {
    let (end, pending, pgid) = with(|p| {
        let pgid = p.pgid;
        match p.fd(fd).map(|d| &d.kind) {
            Some(FdKind::Pty(rx, _, e)) => Some((e.clone(), rx.buf.lock().len(), pgid)),
            _ => None,
        }
    })
    .flatten()?;
    let input = match req {
        0x5402..=0x5404 => get(arg, 36),
        0x402c_542b..=0x402c_542d => get(arg, 44),
        0x5414 => get(arg, 8),
        0x4004_5431 | 0x5410 => get(arg, 4),
        _ => None,
    };
    Some(
        match crate::pty::ioctl(&end, req, input.as_deref(), pgid, pending) {
            crate::pty::Answer::Val(v) => v,
            crate::pty::Answer::Bytes(b) => {
                if put(arg, &b) {
                    0
                } else {
                    -EFAULT
                }
            }
            crate::pty::Answer::Resized(group) => {
                if group != 0 {
                    let _ = sys_kill(-(group as i64), 28);
                }
                0
            }
            // TIOCGPTPEER: the slave of this master as a new descriptor (`arg`: open flags)
            crate::pty::Answer::OpenPeer => {
                let rights = with(|p| p.g.iso.rights).unwrap_or(Rights::NONE);
                match open_pty(&alloc::format!("/dev/pts/{}", end.pty.num), rights) {
                    Ok(kind) => with(|p| {
                        p.add_fd(
                            Fd {
                                kind,
                                cloexec: arg & 0x80000 != 0,
                                flags: arg as u32,
                            },
                            0,
                        )
                    })
                    .unwrap_or(-EBADF),
                    Err(e) => e,
                }
            }
        },
    )
}

fn sys_dup(old: u64, new: Option<u64>, flags: u64) -> i64 {
    // the descriptor `dup2`/`dup3` closes leaves after the process table is released: its last
    // close may store a written file, and a disk behind a driver process needs that lock
    // (OFFEN-PLAN 3.9 (d); `proc::exit` and `sys_close` do the same)
    let mut replaced = None;
    let r = with(|p| {
        let Some(d) = p.fd(old) else { return -EBADF };
        let mut n = d.dup();
        n.cloexec = flags & 0x80000 != 0;
        match new {
            Some(nf) => {
                let (nf, old) = (nf as u32 as u64, old as u32 as u64);
                if nf == old {
                    return nf as i64;
                }
                let nf = nf as usize;
                if nf >= 65536 || nf as u64 >= p.g.rlim.weich(crate::rlimit::NOFILE) {
                    return -EBADF;
                }
                if nf >= p.g.fds.len() {
                    let more = nf + 1 - p.g.fds.len();
                    if !crate::mem::try_reserve(&mut p.g.fds, more) {
                        return -ENOMEM;
                    }
                    p.g.fds.resize_with(nf + 1, || None);
                }
                replaced = p.g.fds[nf].replace(n);
                // (a wait of this process that names `nf` looks again, as after `add_fd`)
                p.fd_table_key().changed(crate::kernspeed::Src::FdNew);
                nf as i64
            }
            None => p.add_fd(n, 0),
        }
    })
    .unwrap_or(-EBADF);
    replaced.iter().for_each(crate::reclock::closing);
    drop(replaced);
    r
}

fn sys_fcntl(fd: u64, cmd: u64, arg: u64) -> i64 {
    match cmd {
        // the lowest number asked for is bounded like dup2 (the table is a vector indexed by number)
        0 | 1030
            if arg >= 65536
                || arg >= with(|p| p.g.rlim.weich(crate::rlimit::NOFILE)).unwrap_or(65536) =>
        {
            -EINVAL
        }
        0 | 1030 => with(|p| {
            let Some(d) = p.fd(fd) else { return -EBADF };
            let mut n = d.dup();
            n.cloexec = cmd == 1030;
            p.add_fd(n, arg as usize)
        })
        .unwrap_or(-EBADF),
        1 => with(|p| p.fd(fd).map(|d| d.cloexec as i64).unwrap_or(-EBADF)).unwrap_or(-EBADF),
        2 => with(|p| {
            p.fd(fd)
                .map(|d| {
                    d.cloexec = arg & 1 != 0;
                    0
                })
                .unwrap_or(-EBADF)
        })
        .unwrap_or(-EBADF),
        3 => with(|p| p.fd(fd).map(|d| d.flags as i64).unwrap_or(-EBADF)).unwrap_or(-EBADF),
        4 => {
            if let Some(id) = sock_id(fd) {
                crate::socket::set_nonblock(id, arg & 0x800 != 0);
            }
            with(|p| {
                p.fd(fd)
                    .map(|d| {
                        d.flags = (d.flags & 3) | (arg as u32 & !3);
                        0
                    })
                    .unwrap_or(-EBADF)
            })
            .unwrap_or(-EBADF)
        }
        // F_ADD_SEALS / F_GET_SEALS of a memory object
        1033 | 1034 => {
            let obj = with(|p| match p.fd(fd).map(|d| &d.kind) {
                Some(FdKind::Mem(m, _)) => Ok(m.clone()),
                Some(_) => Err(-EINVAL),
                None => Err(-EBADF),
            })
            .unwrap_or(Err(-EBADF));
            match obj {
                Ok(m) if cmd == 1034 => m.seals() as i64,
                Ok(m) => m.add_seals(arg as u32).map_or_else(|e| e, |()| 0),
                Err(e) => e,
            }
        }
        // F_SETPIPE_SZ / F_GETPIPE_SZ
        1031 | 1032 => {
            let pipe = with(|p| match p.fd(fd).map(|d| &d.kind) {
                Some(FdKind::PipeR(pp)) | Some(FdKind::PipeW(pp)) => Some(pp.clone()),
                _ => None,
            })
            .flatten();
            let Some(pipe) = pipe else { return -EBADF };
            if cmd == 1032 {
                return pipe.capacity() as i64;
            }
            // above the configured maximum only with the right to manage resource groups
            if arg > crate::pipe::PIPE_MAX_CEILING
                || arg > crate::pipe::max_size() && !calls::holds(Rights::MANAGE_GROUPS)
            {
                return -EPERM;
            }
            match pipe.set_capacity(arg) {
                Some(cap) => cap as i64,
                None => -16,
            }
        }
        _ => 0,
    }
}

fn sys_pipe(fds: u64, flags: u64) -> i64 {
    if !ready_for(&[(fds, 8)], 8) {
        return -EFAULT;
    }
    // both ends count as open from the start: a descriptor that cannot be placed is dropped and
    // gives its count back
    let p = Pipe::new();
    p.readers.store(1, Ordering::SeqCst);
    p.writers.store(1, Ordering::SeqCst);
    let cl = flags & 0x80000 != 0;
    let (r, w) = with(|pr| {
        // O_NONBLOCK (0x800) aus pipe2 übernehmen
        let nb = (flags & 0x800) as u32;
        let r = pr.add_fd(
            Fd {
                kind: FdKind::PipeR(p.clone()),
                cloexec: cl,
                flags: nb,
            },
            0,
        );
        if r < 0 {
            return (r, r);
        }
        let w = pr.add_fd(
            Fd {
                kind: FdKind::PipeW(p.clone()),
                cloexec: cl,
                flags: 1 | nb,
            },
            0,
        );
        if w < 0 {
            pr.g.fds[r as usize] = None;
            return (w, w);
        }
        (r, w)
    })
    .unwrap_or((-EBADF, -EBADF));
    if r < 0 {
        return r;
    }
    let mut b = Vec::new();
    b.extend_from_slice(&(r as i32).to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    if put(fds, &b) {
        0
    } else {
        -EFAULT
    }
}

fn sys_ioctl(fd: u64, req: u64, arg: u64) -> i64 {
    if let Some(id) = sock_id(fd) {
        return match req {
            0x541B => {
                let n = match crate::socket::recv(id, 1 << 20, true) {
                    crate::socket::Recv::Data(d, _) => d.len() as u32,
                    _ => 0,
                };
                if put(arg, &n.to_le_bytes()) {
                    0
                } else {
                    -EFAULT
                }
            }
            0x5421 => {
                let v = get(arg, 4).map(|b| b != [0, 0, 0, 0]).unwrap_or(false);
                crate::socket::set_nonblock(id, v);
                0
            }
            // SIOCGIFTXQLEN: the usual queue length of a network interface (`ip link` shows it)
            0x8942 => {
                if put(arg + 16, &1000u32.to_le_bytes()) {
                    0
                } else {
                    -EFAULT
                }
            }
            _ => -ENOTTY,
        };
    }
    // für alle Deskriptoren: FIOCLEX/FIONCLEX (close-on-exec), FIONBIO (nicht blockierend)
    match req {
        0x5451 | 0x5450 => {
            return with(|p| {
                p.fd(fd)
                    .map(|d| d.cloexec = req == 0x5451)
                    .map(|_| 0)
                    .unwrap_or(-EBADF)
            })
            .unwrap_or(-EBADF)
        }
        0x5421 => {
            let v = get(arg, 4).map(|b| b != [0, 0, 0, 0]).unwrap_or(false);
            return with(|p| {
                p.fd(fd)
                    .map(|d| {
                        if v {
                            d.flags |= 0x800
                        } else {
                            d.flags &= !0x800
                        }
                    })
                    .map(|_| 0)
                    .unwrap_or(-EBADF)
            })
            .unwrap_or(-EBADF);
        }
        _ => {}
    }
    if let Some(r) = crate::svcdev::pcm::sys_ioctl(fd, req, arg) {
        return r;
    }
    if let Some(r) = crate::svcdev::tun::sys_ioctl(fd, req, arg) {
        return r;
    }
    if let Some(r) = crate::svcdev::uinput::sys_ioctl(fd, req, arg) {
        return r;
    }
    if let Some(r) = crate::svcdev::dri::sys_ioctl(fd, req, arg) {
        return r;
    }
    if let Some(r) = crate::svcdev::accel::sys_ioctl(fd, req, arg) {
        return r;
    }
    if let Some(r) =
        crate::svcdev::pci::sys_ioctl(fd, req, arg).or_else(|| crate::rawpart::ioctl(fd, req, arg))
    {
        return r;
    }
    if let Some(r) = crate::rawpart::platte::sys_ioctl(fd, req, arg) {
        return r;
    }
    let geraet = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Fb(f)) => Some(Err(f.1)),
        Some(FdKind::Eingabe(e)) => Some(Ok(e.0)),
        _ => None,
    })
    .flatten();
    if let Some(g) = geraet {
        let antwort = match g {
            Err(i) => crate::eingabe::fb_ioctl(i, req, arg),
            Ok(art) => crate::eingabe::ioctl(art, req),
        };
        return match antwort {
            Some(b) if b.is_empty() => 0,
            Some(b) => {
                // variable-length requests (EVIOCGNAME, EVIOCGBIT, …): at most the length in the request
                let var = crate::input::returns_len(req);
                let max = if var {
                    ((req >> 16) & 0x3fff) as usize
                } else {
                    b.len()
                };
                let b = &b[..b.len().min(max)];
                if put(arg, b) {
                    if var {
                        b.len() as i64
                    } else {
                        0
                    }
                } else {
                    -EFAULT
                }
            }
            None => -EINVAL,
        };
    }
    if let Some(r) = pty_ioctl(fd, req, arg) {
        return r;
    }
    let console =
        with(|p| matches!(p.fd(fd).map(|d| &d.kind), Some(FdKind::Console))).unwrap_or(false);
    if !console {
        return if with(|p| p.fd(fd).is_some()).unwrap_or(false) {
            -ENOTTY
        } else {
            -EBADF
        };
    }
    match req {
        // TCGETS, and TCGETS2 (`struct termios2`: the same plus input/output speed, 44 bytes) –
        // newer glibc (2.42, Ubuntu 26.04+) asks with the latter; without it the echo of a
        // password prompt could not be switched off
        0x5401 | 0x802c_542a => {
            let t = TTY.lock();
            let mut b = vec![0u8; if req == 0x5401 { 36 } else { 44 }];
            b[0..4].copy_from_slice(&0x500u32.to_le_bytes()); // ICRNL|IXON
            b[4..8].copy_from_slice(&0x5u32.to_le_bytes()); // OPOST|ONLCR
            b[8..12].copy_from_slice(&0xbfu32.to_le_bytes()); // B38400|CS8|CREAD
                                                              // ISIG|ICANON|ECHO|ECHOE|ECHOK|ECHOCTL|ECHOKE|IEXTEN as on Linux; ICANON and ECHO as set.
                                                              // (The value had lacked ICANON and ECHO, so a program restoring what it had read left the
                                                              // terminal raw and without echo.)
            let lflag = 0x8a3bu32 & !(if t.icanon { 0 } else { 2 }) & !(if t.echo { 0 } else { 8 });
            b[12..16].copy_from_slice(&lflag.to_le_bytes());
            let cc = [3u8, 28, 127, 21, 4, 0, 1, 0, 17, 19, 26, 0, 18, 15, 23, 22];
            b[17..17 + cc.len()].copy_from_slice(&cc);
            if b.len() == 44 {
                b[36..40].copy_from_slice(&38400u32.to_le_bytes()); // c_ispeed
                b[40..44].copy_from_slice(&38400u32.to_le_bytes()); // c_ospeed
            }
            drop(t);
            if put(arg, &b) {
                0
            } else {
                -EFAULT
            }
        }
        // TCSETS/TCSETSW/TCSETSF and their termios2 forms TCSETS2/W2/F2 (only the flags count)
        0x5402..=0x5404 | 0x402c_542b..=0x402c_542d => {
            let Some(b) = get(arg, if req <= 0x5404 { 36 } else { 44 }) else {
                return -EFAULT;
            };
            let Some(lflag) = crate::le::u32_at(&b, 12) else {
                return -EFAULT;
            };
            let mut t = TTY.lock();
            t.icanon = lflag & 2 != 0;
            t.echo = lflag & 8 != 0;
            if !t.icanon {
                let l = core::mem::take(&mut t.line);
                t.ready.extend(l);
            }
            0
        }
        0x5413 => {
            let (cols, rows) = crate::console::size();
            let mut b = vec![0u8; 8];
            b[0..2].copy_from_slice(&(rows as u16).to_le_bytes());
            b[2..4].copy_from_slice(&(cols as u16).to_le_bytes());
            if put(arg, &b) {
                0
            } else {
                -EFAULT
            }
        }
        0x540F => {
            let g = with(|p| p.pgid).unwrap_or(0) as u32;
            put(arg, &g.to_le_bytes());
            0
        }
        0x5410 | 0x5414 | 0x540E => 0,
        _ => -EINVAL,
    }
}

/// Signals pending for the calling process: its own thread's and, for a signal sent to the whole
/// process, those parked at any other thread (`signal::send_locked` puts a signal that every thread
/// blocks on one of them) – what a `signalfd` sees, in whichever thread it is read.
fn group_pending(ps: &[alloc::boxed::Box<Proc>], me: u64) -> u64 {
    let Some(tgid) = ps.iter().find(|p| p.pid == me).map(|p| p.tgid) else {
        return 0;
    };
    ps.iter()
        .filter(|p| {
            p.tgid == tgid && !matches!(p.state, proc::State::Zombie(_) | proc::State::Dead)
        })
        .fold(0, |a, p| a | p.pending)
}

/// Take the lowest signal of `mask` pending for the calling process (own thread first); 0: none.
fn take_signal(mask: u64) -> u64 {
    let mut ps = proc::PROCS.lock();
    let me = proc::current();
    let Some(tgid) = ps.iter().find(|p| p.pid == me).map(|p| p.tgid) else {
        return 0;
    };
    let live =
        |p: &Proc| p.tgid == tgid && !matches!(p.state, proc::State::Zombie(_) | proc::State::Dead);
    let Some(i) = ps
        .iter()
        .position(|p| p.pid == me && p.pending & mask != 0)
        .or_else(|| ps.iter().position(|p| live(p) && p.pending & mask != 0))
    else {
        return 0;
    };
    let sig = (ps[i].pending & mask).trailing_zeros() as u64 + 1;
    ps[i].pending &= !(1 << (sig - 1));
    sig
}

/// [`fd_events`] for the calling thread, with the signals of the whole process for a `signalfd`.
fn ready_of(fd: i64, ev: u32, inp: bool) -> u32 {
    let mut ps = proc::PROCS.lock();
    let me = proc::current();
    let pending = group_pending(&ps, me);
    ps.iter_mut()
        .find(|p| p.pid == me)
        .map(|p| fd_events(p, fd, ev, inp, pending))
        .unwrap_or(0x20)
}

/// Bereitschaft eines Deskriptors (POLLIN 1, POLLOUT 4, POLLHUP 0x10, POLLNVAL 0x20)
fn fd_events(p: &mut Proc, fd: i64, ev: u32, inp: bool, pending: u64) -> u32 {
    let Some(d) = p.fd(fd as u64) else {
        return 0x20;
    };
    let r = |b: bool| (ev & 1) * b as u32;
    let w = |b: bool| (ev & 4) * b as u32;
    match &d.kind {
        FdKind::Console => r(inp) | w(true),
        FdKind::PipeR(pp) => {
            r(!pp.buf.lock().is_empty() || pp.writers.load(Ordering::SeqCst) == 0)
                | if pp.writers.load(Ordering::SeqCst) == 0 {
                    0x10
                } else {
                    0
                }
        }
        FdKind::PipeW(pp) => w(pp.writable()) | if pp.read_closed() { 8 } else { 0 },
        // POLLERR and POLLHUP are reported whether asked for or not (socket::error_hangup)
        FdKind::Sock(h) => {
            let (rr, ww) = crate::socket::readiness(h.0);
            let (err, hup) = crate::socket::error_hangup(h.0);
            r(rr) | w(ww) | if err { 8 } else { 0 } | if hup { 0x10 } else { 0 }
        }
        FdKind::SigFd(m) => r(pending & *m != 0),
        // end of file: readable; POLLRDHUP when the peer stopped sending (or we shut reading down),
        // POLLHUP when both directions are closed
        FdKind::UnixConn(rx, tx) | FdKind::Pty(rx, tx, _) => {
            r(!rx.buf.lock().is_empty() || rx.write_closed())
                | w(!tx.read_closed() && tx.writable())
                | if rx.write_closed() { ev & 0x2000 } else { 0 }
                | if rx.write_closed() && tx.read_closed() {
                    0x10
                } else {
                    0
                }
        }
        FdKind::UnixSock(us) => {
            r(matches!(&*us.lock(), proc::UnixState::Listening(_, q) if !q.is_empty()))
        }
        FdKind::EventFd(c, _) => r(*c.lock() > 0) | w(true),
        FdKind::TimerFd(t) => {
            let (dl, _) = *t.lock();
            r(dl != 0 && crate::arch::uptime_ms() >= dl)
        }
        FdKind::Epoll(_) => 0,
        FdKind::Eingabe(e) => r(crate::eingabe::bereit(e.0, e.2)),
        FdKind::Hci(h) => r(crate::svcdev::hci::ready(h)) | w(true),
        FdKind::Tun(t) => r(t.ready()) | w(true),
        FdKind::Pci(h) => r(crate::svcdev::pci::ready(h)),
        FdKind::Uinput(_) => w(true),
        FdKind::Pcm(f) => {
            let (rd, wr) = crate::svcdev::pcm::ready(f);
            r(rd) | w(wr)
        }
        FdKind::Kamera(k) => r(crate::svcdev::kamera::ready(k)),
        FdKind::Fb(_) => w(true),
        // the kernel's log tells of new lines (POLLPRI; ofile/made.rs)
        FdKind::File { of, .. } => ev & 5 | (ev & 2) * of.log_grew() as u32,
        _ => ev & 5,
    }
}

/// früheste Frist eines timerfd unter den Deskriptoren (für Wartezeiten)
fn timer_deadline(p: &mut Proc, fds: &[i64]) -> u64 {
    let mut best = 0u64;
    for &fd in fds {
        if let Some(Fd {
            kind: FdKind::TimerFd(t),
            ..
        }) = p.fd(fd as u64)
        {
            let dl = t.lock().0;
            if dl != 0 && (best == 0 || dl < best) {
                best = dl;
            }
        }
        // A sound stream and a camera move with time (their blocking reads look every 4 to 5 ms). Input
        // devices need no look: core 0 asks them at every tick, idle or not (`eingabe::pumpen`,
        // `gen_xhci::pump_input`), and an event moves `waitkey::Key::INPUT_NODES`; the 8-ms look they had
        // until 24.12.2026 woke the compositor 120 times a second while idle (OFFEN-PLAN 3.10). Bluetooth
        // controllers need none either: the same pump, or the bridge of a driver process, moves
        // `waitkey::Key::BLUETOOTH` with every packet; the 8-ms look woke `ultar-btd` 135 times a second
        // while idle (G1 24.12.2026, OFFEN-PLAN 4.2b).
        if let Some(Fd {
            kind: FdKind::Pcm(_) | FdKind::Kamera(_),
            ..
        }) = p.fd(fd as u64)
        {
            let dl = crate::arch::uptime_ms() + 8;
            if best == 0 || dl < best {
                best = dl;
            }
        }
    }
    best
}

fn sys_epoll_create(flags: u64) -> i64 {
    with(|p| {
        p.add_fd(
            Fd {
                kind: FdKind::Epoll(Arc::new(spin::Mutex::new(Vec::new()))),
                cloexec: flags & 0x80000 != 0,
                flags: 2,
            },
            0,
        )
    })
    .unwrap_or(-EBADF)
}

fn sys_epoll_ctl(epfd: u64, op: u64, fd: i64, ev: u64) -> i64 {
    let e = with(|p| match p.fd(epfd).map(|d| &d.kind) {
        Some(FdKind::Epoll(e)) => Some(e.clone()),
        _ => None,
    })
    .flatten();
    let Some(e) = e else { return -EINVAL };
    let (events, data) = if ev != 0 {
        match get(ev, 12).and_then(|b| Some((crate::le::u32_at(&b, 0)?, crate::le::u64_at(&b, 4)?)))
        {
            Some(v) => v,
            None => return -EFAULT,
        }
    } else {
        (0, 0)
    };
    let mut l = e.lock();
    let pos = l.iter().position(|x| x.0 as i64 == fd);
    match (op, pos) {
        (1, None) => {
            if l.len() >= proc::MAX_FDS || !crate::mem::try_reserve(&mut l, 1) {
                return -ENOMEM;
            }
            l.push((fd as i32, events, data))
        }
        (1, Some(_)) => return -EEXIST,
        (2, Some(i)) => {
            l.remove(i);
        }
        (3, Some(i)) => l[i] = (fd as i32, events, data),
        (2 | 3, None) => return -ENOENT,
        _ => return -EINVAL,
    }
    // a thread waiting in epoll_wait on this list looks at the new list
    crate::waitkey::Key::of(&e).changed(crate::kernspeed::Src::EpollCtl);
    0
}

const EPOLLET: u32 = 1 << 31;
/// Kernel-only bits in an epoll entry's events (never set by a program: `epoll_ctl` replaces them):
/// with `EPOLLET`, writability and hang-up were reported and have not gone away since.
const ET_OUT_SEEN: u32 = 1 << 24;
const ET_HUP_SEEN: u32 = 1 << 25;
const ET_IN_SEEN: u32 = 1 << 26;
const ET_SEEN: u32 = ET_OUT_SEEN | ET_HUP_SEEN | ET_IN_SEEN;
/// The list entry (never a descriptor) that keeps the event counter of the last wait: readable
/// edge-triggered entries are reported again after something happened (new data, an eventfd write).
const EPOLL_GEN_ENTRY: i32 = i32::MIN;

/// Edge-triggered entries (`EPOLLET`, as tokio registers every descriptor): a state is reported once
/// until it goes away and comes back; readable is also reported again after a new event (`rearm`:
/// the event counter moved since the last wait), and so is writable. Reported level-triggered, tokio's wake-up eventfd
/// – never read empty on purpose – and every writable socket woke the program on each call:
/// `ultar-sshd` spun a whole core in `epoll_wait`. Returns the events to report and the new seen bits.
fn edge_filter(r: u32, events: u32, rearm: bool) -> (u32, u32) {
    const IN: u32 = 0x1 | 0x2 | 0x40;
    const OUT: u32 = 0x4;
    const HUP: u32 = 0x8 | 0x10 | 0x2000;
    let mut rep = r & !(IN | OUT | HUP);
    let mut seen = events & ET_SEEN;
    // Readiness is only sampled here: a send buffer that filled and drained between two waits never
    // looks "not writable". So any new event also re-arms writable (ultar-sshd downloads stalled
    // after one send buffer: tokio waited for an EPOLLOUT edge that never came).
    if rearm {
        seen &= !(ET_IN_SEEN | ET_OUT_SEEN);
    }
    for (bits, flag) in [(IN, ET_IN_SEEN), (OUT, ET_OUT_SEEN), (HUP, ET_HUP_SEEN)] {
        if r & bits == 0 {
            seen &= !flag;
        } else if seen & flag == 0 {
            rep |= r & bits;
            seen |= flag;
        }
    }
    (rep, seen)
}

/// Notes the first event an epoll_wait returns (diagnostics, `/proc/ultar/gruppen`).
fn epoll_note(list: &[(i32, u32, u64)], buf: &[u8], n: u64, timeout: i64) {
    if buf.len() < 12 {
        return;
    }
    let ev = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let data = u64::from_le_bytes(buf[4..12].try_into().unwrap_or([0; 8]));
    let first = list
        .iter()
        .find(|x| x.2 == data)
        .map(|x| (x.0, x.1))
        .unwrap_or((-1, 0));
    let kind = with(|p| fd_kind_name(p, first.0 as u64)).unwrap_or("?");
    // the sample stays until the next one, also when the caller has ended: the kernel's, not the caller's group's
    // (every 64th call left 128 bytes in a group that nobody could empty, GRENZTEST 25.12.2026)
    crate::heap::kernel(|| {
        crate::kernspeed::epoll_sample(alloc::format!(
            "pid {} n {n} timeout {timeout} fd {} {kind} registered {:#x} reported {ev:#x}",
            proc::current(),
            first.0,
            first.1
        ))
    });
}

/// What kind of descriptor `fd` is (diagnostics).
fn fd_kind_name(p: &mut proc::Proc, fd: u64) -> &'static str {
    match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::File { .. }) => "file",
        Some(FdKind::PipeR(_)) => "pipe-r",
        Some(FdKind::PipeW(_)) => "pipe-w",
        Some(FdKind::Sock(_)) => "inet",
        Some(FdKind::UnixSock(_)) => "unix",
        Some(FdKind::UnixConn(..)) => "unix-conn",
        Some(FdKind::EventFd(..)) => "eventfd",
        Some(FdKind::TimerFd(_)) => "timerfd",
        Some(FdKind::SigFd(_)) => "signalfd",
        Some(FdKind::Pty(..)) => "pty",
        Some(FdKind::Epoll(_)) => "epoll",
        Some(_) => "other",
        None => "closed",
    }
}

/// The events of one epoll entry to report now (edge-triggered entries through [`edge_filter`]; their
/// new seen bits are collected in `edges`).
fn epoll_ready(fd: i32, events: u32, inp: bool, rearm: bool, edges: &mut Vec<(i32, u32)>) -> u32 {
    let r = ready_of(fd as i64, events | 0x18, inp) & (events | 0x18);
    if events & EPOLLET == 0 {
        return r;
    }
    let (rep, seen) = edge_filter(r, events, rearm);
    if seen != events & ET_SEEN {
        edges.push((fd, seen));
    }
    rep
}

/// Whether something this epoll watches was reported since its last wait (`seen`: how what it
/// watches stands now, `waitkey::Seen::value`); keeps that in the list's own entry.
fn epoll_rearm(e: &spin::Mutex<Vec<(i32, u32, u64)>>, list: &[(i32, u32, u64)], seen: u64) -> bool {
    let last = list.iter().find(|x| x.0 == EPOLL_GEN_ENTRY).map(|x| x.2);
    if last == Some(seen) {
        return false;
    }
    let mut l = e.lock();
    match l.iter().position(|x| x.0 == EPOLL_GEN_ENTRY) {
        Some(i) => l[i].2 = seen,
        None => {
            if crate::mem::try_reserve(&mut l, 1) {
                l.push((EPOLL_GEN_ENTRY, 0, seen));
            }
        }
    }
    true
}

/// Keeps the seen bits of edge-triggered entries (see [`edge_filter`]).
fn store_edges(e: &spin::Mutex<Vec<(i32, u32, u64)>>, edges: &[(i32, u32)]) {
    if edges.is_empty() {
        return;
    }
    for x in e.lock().iter_mut() {
        if let Some(&(_, seen)) = edges.iter().find(|y| y.0 == x.0) {
            x.1 = (x.1 & !ET_SEEN) | seen;
        }
    }
}

type EpollList = Vec<(i32, u32, u64)>;

/// What one wait works with: a copy of the list `e` (up to 65536 entries), its descriptors, and room for what the
/// edge-triggered entries saw. `None`: no memory for them.
#[allow(clippy::type_complexity)]
fn epoll_copy(e: &spin::Mutex<EpollList>) -> Option<(EpollList, Vec<i64>, Vec<(i32, u32)>)> {
    loop {
        let n = e.lock().len();
        let mut list = crate::mem::try_with_capacity(n)?;
        let mut fds = crate::mem::try_with_capacity(n)?;
        let l = e.lock();
        // (another process that shares it may have added to it)
        if l.len() > n {
            continue;
        }
        list.extend_from_slice(&l);
        drop(l);
        fds.extend(
            list.iter()
                .filter(|x| x.0 != EPOLL_GEN_ENTRY)
                .map(|x| x.0 as i64),
        );
        let edges =
            crate::mem::try_with_capacity(list.iter().filter(|x| x.1 & EPOLLET != 0).count())?;
        return Some((list, fds, edges));
    }
}

fn sys_epoll_wait(epfd: u64, out: u64, max: u64, timeout: i64) -> Res {
    let e = with(|p| match p.fd(epfd).map(|d| &d.kind) {
        Some(FdKind::Epoll(e)) => Some(e.clone()),
        _ => None,
    })
    .flatten();
    let Some(e) = e else { return Res::Val(-EINVAL) };
    poll_input();
    crate::socket::poll();
    let inp = input_ready();
    // (the list's own generation from before the copy: an epoll_ctl right after it ends the wait)
    let own = crate::waitkey::Key::of(&e).seen();
    let Some((list, fds, mut edges)) = epoll_copy(&e) else {
        return Res::Val(-ENOMEM);
    };
    // what this wait watches, read before the descriptors are looked at: a change in between wakes the wait at once
    let seen = watch_fds(&fds, Some(own));
    let mut buf = Vec::new();
    let mut n = 0;
    let mut oneshot = Vec::new();
    let rearm = epoll_rearm(&e, &list, seen.value());
    for &(fd, events, data) in &list {
        if n >= max.min(1024) {
            break;
        }
        if fd == EPOLL_GEN_ENTRY {
            continue;
        }
        let r = epoll_ready(fd, events, inp, rearm, &mut edges);
        if r != 0 {
            buf.extend_from_slice(&r.to_le_bytes());
            buf.extend_from_slice(&data.to_le_bytes());
            n += 1;
            if events & (1 << 30) != 0 {
                oneshot.push(fd);
            }
        }
    }
    store_edges(&e, &edges);
    if n > 0 && crate::kernspeed::sample() {
        epoll_note(&list, &buf, n, timeout);
    }
    if !oneshot.is_empty() {
        let mut l = e.lock();
        for x in l.iter_mut().filter(|x| oneshot.contains(&x.0)) {
            x.1 = 0;
        }
    }
    if n > 0 || timeout == 0 {
        poll_done();
        return Res::Val(if n == 0 || put(out, &buf) {
            n as i64
        } else {
            -EFAULT
        });
    }
    let tdl = with(|p| timer_deadline(p, &fds)).unwrap_or(0);
    poll_wait(timeout, tdl, seen)
}

/// The calling thread is about to look at the descriptors `fds` and to wait if none is ready:
/// notes the keys that wait watches (`Proc::watch`, see `waitkey`) and returns how they stand
/// now. Call it before the look – a change in between then ends the wait at once. `first`: a key
/// the wait watches besides (an epoll list's own) and how the caller saw it even earlier.
fn watch_fds(fds: &[i64], first: Option<crate::waitkey::Seen>) -> crate::waitkey::Seen {
    use crate::waitkey::{Key, Seen, MAX_WATCH};
    with(|p| {
        let (mut watch, tgid) = (core::mem::take(&mut p.watch), p.tgid);
        watch.clear();
        // (a descriptor has two keys at most: no push below allocates)
        let whole =
            fds.len() <= MAX_WATCH / 2 && crate::mem::try_reserve(&mut watch, 2 * fds.len() + 1);
        if whole {
            watch.extend(first.map(|f| f.slot()));
            for &fd in fds {
                match p.fd(fd as u64) {
                    Some(d) => crate::waitkey::keys_of(&d.kind, tgid, |k| watch.push(k.slot())),
                    // not open (any more): the wait looks again when this process gets a descriptor
                    None => watch.push(p.fd_table_key().slot()),
                }
            }
        }
        // too many descriptors, or no memory for the list: this wait watches everything
        let seen = if whole {
            Seen::of_set(&watch, first)
        } else {
            Key::ANY.seen()
        };
        p.watch = watch;
        seen
    })
    .unwrap_or(Key::ANY.seen())
}

/// Warteentscheidung für poll/select/epoll_wait: bereit → None; sonst wiederholbares Warten bis Ereignis/Frist.
/// `timeout` < 0 = unbegrenzt. Die Frist gilt für den ganzen Aufruf (über Wiederholungen hinweg).
/// Wait for the next event after `seen` (the counter read before the caller looked at its descriptors – a
/// buffer drained or filled while it looked is not missed), the timeout or a timer.
fn poll_wait(timeout: i64, timer_dl: u64, seen: crate::waitkey::Seen) -> Res {
    let g = seen;
    let now = crate::arch::uptime_ms();
    let rip = crate::percpu::me().sys_rip;
    let dl = if timeout >= 0 {
        with(|p| match p.poll_dl {
            Some((r, d)) if r == rip => d,
            _ => {
                let d = now + timeout as u64;
                p.poll_dl = Some((rip, d));
                d
            }
        })
        .unwrap_or(now)
    } else {
        0
    };
    if dl != 0 && now >= dl {
        with(|p| p.poll_dl = None);
        return Res::Val(0);
    }
    let mut w = dl;
    if timer_dl != 0 && (w == 0 || timer_dl < w) {
        w = timer_dl;
    }
    Res::Block(Wait::Poll(g, w))
}

fn poll_done() {
    with(|p| p.poll_dl = None);
}

/// The limit of a wait from the program's `timespec` at `at` in milliseconds; -1: none (a null pointer).
fn limit_ms(at: u64) -> i64 {
    if at == 0 {
        return -1;
    }
    get(at, 16).map_or(-1, |b| timespec_ms_up(&b) as i64)
}

/// A wait that brings a signal mask (`ppoll`, `pselect6`, `epoll_pwait`; `signal::mask_for_wait`).
fn masked(mask: u64, size: u64, wait: impl FnOnce() -> Res) -> Res {
    if mask == 0 {
        return wait();
    }
    if let Err(e) = crate::signal::mask_for_wait(mask, size) {
        return Res::Val(e);
    }
    match wait() {
        // nothing there, and a signal this mask lets through: its handler runs before the old mask is back, also
        // with a limit of 0
        Res::Val(0) if with(|p| crate::signal::due(p).is_some()).unwrap_or(false) => {
            Res::BlockWith(Wait::Signal, -EINTR)
        }
        r => r,
    }
}

/// A wait time given as `timespec` in milliseconds, rounded up (1 ns waits 1 ms, not 0); huge values saturate.
fn timespec_ms_up(b: &[u8]) -> u64 {
    // a short buffer reads as 0 (the slices panicked on fewer than 16 bytes)
    let (sec, ns) = (
        crate::le::u64_at(b, 0).unwrap_or(0),
        crate::le::u64_at(b, 8).unwrap_or(0),
    );
    sec.saturating_mul(1000)
        .saturating_add(ns.min(999_999_999).div_ceil(1_000_000))
        .min(i64::MAX as u64)
}

/// A `timespec` (16 bytes read from the program) in milliseconds, rounded down; a time too large
/// for the count stays at its end instead of wrapping round to a short one.
fn timespec_ms(b: &[u8]) -> u64 {
    let (sec, ns) = (
        crate::le::u64_at(b, 0).unwrap_or(0),
        crate::le::u64_at(b, 8).unwrap_or(0),
    );
    sec.saturating_mul(1000).saturating_add(ns / 1_000_000)
}

fn sys_timerfd_settime(fd: u64, flags: u64, new: u64, old: u64) -> i64 {
    let t = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::TimerFd(t)) => Some(t.clone()),
        _ => None,
    })
    .flatten();
    let Some(t) = t else { return -EINVAL };
    let Some(b) = get(new, 32) else {
        return -EFAULT;
    };
    let (iv, val) = (timespec_ms(&b[0..16]), timespec_ms(&b[16..32]));
    let now = crate::arch::uptime_ms();
    if old != 0 {
        let (dl, oiv) = *t.lock();
        let rem = dl.saturating_sub(now);
        let mut o = vec![0u8; 32];
        o[0..8].copy_from_slice(&(oiv / 1000).to_le_bytes());
        o[8..16].copy_from_slice(&((oiv % 1000) * 1_000_000).to_le_bytes());
        o[16..24].copy_from_slice(&(rem / 1000).to_le_bytes());
        o[24..32].copy_from_slice(&((rem % 1000) * 1_000_000).to_le_bytes());
        put(old, &o);
    }
    let b0 = b[16..32].iter().all(|&x| x == 0);
    let dl = if b0 {
        0
    } else if flags & 1 != 0 {
        // absolute Zeit: Uhr des timerfd (MONOTONIC = Laufzeit)
        val.max(1).max(now.min(val))
    } else {
        now + val.max(1)
    };
    *t.lock() = (dl, iv);
    // a thread blocked in read or poll on this timer looks at the new deadline
    crate::waitkey::Key::of(&t).changed(crate::kernspeed::Src::TimerFd);
    0
}

// ------------------------------------------------------------------ Netz

fn sock_id(fd: u64) -> Option<usize> {
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Sock(h)) => Some(h.0),
        _ => None,
    })
    .flatten()
}

fn sys_reboot(cmd: u64, arg: u64) -> i64 {
    if !calls::holds(Rights::REBOOT) {
        return -EPERM;
    }
    // files of processes that ended are closed (and stored) before the machine goes
    proc::bury_all();
    // what is in the journals goes to its places, the file systems are marked clean (`ext4/journal.rs`)
    if !matches!(cmd, 0 | 0x89AB_CDEF) {
        fs::settle_all();
    }
    match cmd {
        0 | 0x89AB_CDEF => 0,
        0x0123_4567 => {
            crate::kprintln!(
                "[kern] {} ({} {})",
                crate::sprache::t("neustart"),
                crate::sprache::t("von_prozess"),
                proc::current()
            );
            crate::power::neustart()
        }
        // LINUX_REBOOT_CMD_RESTART2 with the argument "ultar": into the same boot entry again
        0xA1B2_C3D4 if ustr(arg).as_deref() == Some("ultar") => {
            crate::kprintln!(
                "[kern] {} ultar ({} {})",
                crate::sprache::t("neustart"),
                crate::sprache::t("von_prozess"),
                proc::current()
            );
            crate::power::neustart_ultar()
        }
        0x4321_FEDC | 0xCDEF_0123 => {
            crate::kprintln!(
                "[kern] {} ({} {})",
                crate::sprache::t("aus"),
                crate::sprache::t("von_prozess"),
                proc::current()
            );
            crate::power::aus()
        }
        _ => -EINVAL,
    }
}

fn sys_signalfd(fd: i64, mask: u64, flags: u64) -> i64 {
    let Some(m) = get(mask, 8).and_then(|b| crate::le::u64_at(&b, 0)) else {
        return -EFAULT;
    };
    if fd >= 0 {
        return with(|p| match p.fd(fd as u64) {
            Some(Fd {
                kind: FdKind::SigFd(x),
                ..
            }) => {
                *x = m;
                fd
            }
            _ => -EINVAL,
        })
        .unwrap_or(-EBADF);
    }
    with(|p| {
        p.add_fd(
            Fd {
                kind: FdKind::SigFd(m),
                cloexec: flags & 0x80000 != 0,
                flags: (flags as u32) & 0x800,
            },
            0,
        )
    })
    .unwrap_or(-EBADF)
}

fn sys_socket(domain: u64, typ: u64, proto: u64) -> i64 {
    if domain == 1 {
        let st = Arc::new(proc::UnixSocket::new());
        return with(|p| {
            p.add_fd(
                Fd {
                    kind: FdKind::UnixSock(st),
                    cloexec: typ & 0x80000 != 0,
                    flags: 2 | (typ as u32 & 0x800),
                },
                0,
            )
        })
        .unwrap_or(-EBADF);
    }
    if domain == crate::devices::events::AF_NETLINK {
        if proto == crate::rtnl::NETLINK_ROUTE || proto == crate::genl::NETLINK_GENERIC {
            return crate::rtnl::socket(typ, proto);
        }
        return crate::devices::events::socket(typ, proto);
    }
    let v6 = domain == 10 && crate::ip6::on();
    let packet = domain == crate::socket::eapol::AF_PACKET;
    if domain != 2 && !v6 && !packet {
        return -97;
    }
    if let Err(e) = crate::isolation::net::may_open() {
        return e;
    }
    // IPPROTO_ICMP: echo sockets for `ping` – datagram for everyone, raw only for root (`socket/icmp.rs`)
    let made = match (typ & 0xf, proto) {
        _ if packet => crate::socket::eapol::create(typ, proto),
        (2 | 3, 1) if !v6 => crate::socket::icmp_socket(typ & 0xf == 3, false),
        (2 | 3, 58) if v6 => crate::socket::icmp_socket(typ & 0xf == 3, true),
        (1, _) => crate::socket::create(false, v6).ok_or(-23),
        (2, _) => crate::socket::create(true, v6).ok_or(-23),
        _ => return -93,
    };
    // ENFILE: the socket table is full, or this group holds its share of it
    let id = match made {
        Ok(id) => id,
        Err(e) => return e,
    };
    crate::socket::set_nonblock(id, typ & 0x800 != 0);
    let h = Arc::new(crate::socket::Handle(id));
    with(|p| {
        p.add_fd(
            Fd {
                kind: FdKind::Sock(h),
                cloexec: typ & 0x80000 != 0,
                flags: 2 | (typ as u32 & 0x800),
            },
            0,
        )
    })
    .unwrap_or(-EBADF)
}

/// Name in a `sockaddr_un` and whether it is an abstract one (leading NUL: no node in the file tree).
fn unix_path(addr: u64, len: u64) -> Option<(String, bool)> {
    let b = get(addr, (len as usize).clamp(2, 110))?;
    if u16::from_le_bytes([b[0], b[1]]) != 1 {
        return None;
    }
    let raw = &b[2..];
    let abstract_name = raw.first() == Some(&0);
    let raw = if abstract_name { &raw[1..] } else { raw };
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    Some((
        String::from_utf8_lossy(&raw[..end]).into_owned(),
        abstract_name,
    ))
}

/// Key of a Unix socket name in the listener list. A path is its node; an abstract name is resolved in the
/// caller's file tree view and, inside a network namespace, belongs to that namespace alone (as on Linux) –
/// two cells sharing one root cannot meet through an abstract name.
fn unix_key(host: String, abstract_name: bool) -> String {
    let ns = crate::isolation::net::NetView::current().ns;
    if abstract_name && ns != crate::isolation::net::HOST {
        alloc::format!("@net{}:{}", ns, host)
    } else {
        host
    }
}

/// A listening Unix socket as the list sees it: weak, so the list never keeps a closed listener alive.
type Listener = alloc::sync::Weak<proc::UnixSocket>;

/// Listening Unix sockets: host path, the socket, and who bound it (what a connector sees as its peer).
static UNIX_LISTEN: spin::Mutex<Vec<(String, Listener, crate::uds::Peer)>> =
    spin::Mutex::new(Vec::new());

/// The listening socket `sock` closed (its path may meanwhile belong to a newer listener).
pub fn unix_unlisten(sock: &Arc<proc::UnixSocket>) {
    // the path is copied first: the list is always locked before a socket, never inside one
    let path = match &*sock.lock() {
        proc::UnixState::Listening(p, _) => p.clone(),
        _ => return,
    };
    UNIX_LISTEN.lock().retain(|(p, s, _)| {
        s.strong_count() > 0 && !(*p == path && core::ptr::eq(s.as_ptr(), Arc::as_ptr(sock)))
    });
}

fn unix_sock(fd: u64) -> Option<Arc<proc::UnixSocket>> {
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixSock(s)) => Some(s.clone()),
        _ => None,
    })
    .flatten()
}

fn sys_socketpair(domain: u64, _typ: u64, sv: u64) -> i64 {
    if domain != 1 {
        return -95;
    }
    if !ready_for(&[(sv, 8)], 8) {
        return -EFAULT;
    }
    // SOCK_DGRAM and SOCK_SEQPACKET keep message boundaries (WebKit's IPC: SEQPACKET pairs)
    let stype = _typ & 0xf;
    let (a, b) = match stype {
        2 | 5 => proc::unix_pair_packets(stype),
        _ => proc::unix_pair(),
    };
    // each end's peer is the creator
    if let FdKind::UnixConn(r, w) = &a {
        crate::uds::mark(r, w, crate::uds::me());
    }
    let cl = _typ & 0x80000 != 0;
    let (x, y) = with(|p| {
        (
            p.add_fd(
                Fd {
                    kind: a,
                    cloexec: cl,
                    flags: 2,
                },
                0,
            ),
            p.add_fd(
                Fd {
                    kind: b,
                    cloexec: cl,
                    flags: 2,
                },
                0,
            ),
        )
    })
    .unwrap_or((-1, -1));
    let mut out = Vec::new();
    out.extend_from_slice(&(x as i32).to_le_bytes());
    out.extend_from_slice(&(y as i32).to_le_bytes());
    if put(sv, &out) {
        0
    } else {
        -EFAULT
    }
}

fn sys_connect(fd: u64, addr: u64, len: u64) -> Res {
    if let Some(own) = unix_sock(fd) {
        let Some((path, abstract_name)) = unix_path(addr, len) else {
            return Res::Val(-22);
        };
        // socket paths live in the caller's view like every other path; the node decides who may connect
        let path = match locate(-100, &path, true)
            .and_then(|l| crate::uds::connect_node(&l, abstract_name).map(|_| l.host))
        {
            Ok(host) => unix_key(host, abstract_name),
            Err(e) => return Res::Val(e),
        };
        let l = UNIX_LISTEN
            .lock()
            .iter()
            .find(|(p, _, _)| *p == path)
            .and_then(|(_, s, who)| Some((s.upgrade()?, *who)));
        let Some((l, listener)) = l else {
            return Res::Val(-111);
        };
        let (mine, theirs) = proc::unix_pair();
        if let FdKind::UnixConn(from_them, to_them) = &mine {
            crate::uds::mark(to_them, from_them, listener);
            // what was set before the connection holds for it
            crate::uds::inherit(&own, &l, from_them, to_them);
        }
        // Die Zähler von `theirs` gehen auf den Eintrag in der Warteschlange über (FdKind hat kein Drop)
        if let (proc::UnixState::Listening(_, q), FdKind::UnixConn(r, w)) = (&mut *l.lock(), theirs)
        {
            q.push_back((r, w));
        }
        crate::waitkey::Key::of(&l).changed(crate::kernspeed::Src::Connect);
        with(|p| {
            if let Some(d) = p.fd(fd) {
                d.kind = mine;
            }
        });
        return Res::Val(0);
    }
    let Some(id) = sock_id(fd) else {
        return Res::Val(-88);
    };
    let Some(b) = get(addr, (len as usize).min(128)) else {
        return Res::Val(-EFAULT);
    };
    let Some((ip, port)) = crate::socket::parse_addr(&b) else {
        return Res::Val(-97);
    };
    // the generation before the attempt: an answer handled during it (a local RST or SYN-ACK comes
    // back inside the call) must wake the wait, not happen before it starts – the call blocked for good
    let gen = crate::socket::gen(id);
    match crate::socket::connect(id, ip, port) {
        Ok(true) => sock_done(id, true, Res::Val(0)),
        Ok(false) if crate::socket::is_nonblock(id) => Res::Val(-115),
        Ok(false) => sock_wait(id, true, gen, -115),
        Err(e) => sock_done(id, true, Res::Val(e)),
    }
}

/// `SO_RCVTIMEO`/`SO_SNDTIMEO` of an internet socket; `None`: another option or descriptor. (Until
/// 23.12.2026 the call succeeded without effect: a read with a timeout – Rust's `set_read_timeout`,
/// curl, every client that expects a silent server – waited for ever.)
fn sock_timeout(fd: u64, level: u64, opt: u64, val: u64, len: u64) -> Option<i64> {
    use crate::uds::{timeval_ms, SO_RCVTIMEO, SO_SNDTIMEO};
    if level != 1 || !matches!(opt, SO_RCVTIMEO | SO_SNDTIMEO) {
        return None;
    }
    let id = sock_id(fd)?;
    Some(timeval_ms(val, len).map_or_else(
        |e| e,
        |ms| {
            crate::socket::set_timeout(id, opt == SO_SNDTIMEO, ms);
            0
        },
    ))
}

/// `SO_KEEPALIVE`, `TCP_KEEPIDLE`, `TCP_KEEPINTVL`, `TCP_KEEPCNT` and `TCP_USER_TIMEOUT` of an
/// internet socket (`socket/alive.rs`); `None`: another option or descriptor.
fn sock_alive(fd: u64, level: u64, opt: u64, val: u64, len: u64) -> Option<i64> {
    let wish = crate::socket::alive::Wish::of(level, opt)?;
    let id = sock_id(fd).filter(|&id| level == 1 || crate::socket::kind(id).0)?;
    if len < 4 {
        return Some(-EINVAL);
    }
    let Some(v) = get(val, 4) else {
        return Some(-EFAULT);
    };
    let fits = crate::socket::alive::set(id, wish, i32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    Some(if fits { 0 } else { -EINVAL })
}

/// `setsockopt` with an option nothing acts on: taken when it is only a wish, else refused (sockopt.rs).
fn sock_ignored(fd: u64, level: u64, opt: u64) -> i64 {
    use crate::sockopt::Family;
    const ENOTSOCK: i64 = 88;
    let family = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Sock(h)) => Ok(Some(h.0)),
        Some(FdKind::UnixConn(..) | FdKind::UnixSock(_)) => Ok(None),
        // (the queue of a device event socket, see below)
        Some(_) => Err(-ENOTSOCK),
        None => Err(-EBADF),
    })
    .unwrap_or(Err(-EBADF));
    match family {
        Ok(Some(id)) => {
            let stream = crate::socket::kind(id).0;
            let family = if crate::socket::is_v6(id) {
                Family::Inet6 { stream }
            } else {
                Family::Inet { stream }
            };
            crate::sockopt::ignored(family, level, opt)
        }
        Ok(None) => crate::sockopt::ignored(Family::Unix, level, opt),
        Err(_) if crate::devices::events::is_event_fd(fd) => {
            crate::sockopt::ignored(Family::Kernel, level, opt)
        }
        Err(e) => Err(e),
    }
    .map_or_else(|e| e, |()| 0)
}

/// A blocking call that finds nothing to do waits for what comes after `seen`, at most `ms`
/// milliseconds over all its repeats; then it answers `EAGAIN`.
fn timed(ms: u64, seen: crate::waitkey::Seen) -> Res {
    match poll_wait(ms as i64, 0, seen) {
        Res::Val(_) => Res::Val(-11),
        wait => wait,
    }
}

/// A blocking call on socket `id` finds nothing to do and waits for what comes after `seen` – with a
/// timeout of the socket at most that long over all repeats of the call, then it answers `late`.
fn sock_wait(id: usize, send: bool, seen: crate::waitkey::Seen, late: i64) -> Res {
    match crate::socket::timeout(id, send) {
        0 => Res::Block(Wait::Net(seen)),
        ms => match poll_wait(ms as i64, 0, seen) {
            Res::Val(_) => Res::Val(late),
            wait => wait,
        },
    }
}

/// The call on a socket is over: the deadline its waits kept ends (`r` passed through).
fn sock_done(id: usize, send: bool, r: Res) -> Res {
    if crate::socket::timeout(id, send) != 0 {
        poll_done();
    }
    r
}

/// `shutdown`. Unix stream: `SHUT_RD` (0) ends our reading (end of file once the buffer is empty;
/// the peer's writes get `EPIPE`), `SHUT_WR` (1) ends our writing (`EPIPE`; the peer reads the rest, then
/// end of file), `SHUT_RDWR` (2) both; blocked readers and writers of any thread wake up. A listening
/// socket stops listening: a blocked `accept` ends with `EINVAL`, queued connections are refused.
fn sys_shutdown(fd: u64, how: u64) -> i64 {
    if how > 2 {
        return -EINVAL;
    }
    if let Some(id) = sock_id(fd) {
        if how != 1 {
            crate::socket::stop_listening(id);
        }
        if how >= 1 {
            crate::socket::shutdown_write(id);
        }
        return 0;
    }
    if let Some(us) = unix_sock(fd) {
        unix_unlisten(&us);
        // the queued connections were never accepted: their ends close when the old state drops
        // (the connector sees EOF/EPIPE, `impl Drop for UnixState`)
        let old = core::mem::replace(&mut *us.lock(), proc::UnixState::Unbound);
        let listening = matches!(old, proc::UnixState::Listening(..));
        drop(old);
        // a thread blocked in accept looks again (and gets EINVAL)
        crate::waitkey::Key::of(&us).changed(crate::kernspeed::Src::UnixListener);
        return if listening { 0 } else { -ENOTCONN_U };
    }
    let pipes = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixConn(rx, tx)) => Ok((rx.clone(), tx.clone())),
        Some(_) => Err(-88),
        None => Err(-EBADF),
    })
    .unwrap_or(Err(-EBADF));
    match pipes {
        Ok((rx, tx)) => {
            if how != 1 {
                rx.shut_down();
            }
            if how != 0 {
                tx.shut_down();
            }
            // (`shut_down` woke every thread blocked on that direction)
            0
        }
        Err(e) => e,
    }
}

fn sys_accept(fd: u64, addr: u64, lenp: u64, flags: u64) -> Res {
    if let Some(us) = unix_sock(fd) {
        // read before the look at the queue: a connection that arrives right after still ends the wait
        let seen = crate::waitkey::Key::of(&us).seen();
        let got = match &mut *us.lock() {
            proc::UnixState::Listening(_, q) => q.pop_front(),
            _ => return Res::Val(-22),
        };
        let limit = us.timeouts[0].load(Ordering::Relaxed);
        if limit != 0 && got.is_some() {
            poll_done();
        }
        return match got {
            Some((r, w)) => {
                // unbenannter Gegenüber: nur die Adressfamilie AF_UNIX
                if addr != 0 && lenp != 0 {
                    put(addr, &1u16.to_le_bytes());
                    put(lenp, &2u32.to_le_bytes());
                }
                Res::Val(
                    with(|p| {
                        p.add_fd(
                            Fd {
                                kind: FdKind::UnixConn(r, w),
                                cloexec: flags & 0x80000 != 0,
                                flags: 2 | (flags as u32 & 0x800),
                            },
                            0,
                        )
                    })
                    .unwrap_or(-EBADF),
                )
            }
            None => {
                let nb = with(|p| p.fd(fd).map(|d| d.flags & 0x800 != 0))
                    .flatten()
                    .unwrap_or(false);
                if nb {
                    Res::Val(-11)
                } else if limit != 0 {
                    timed(limit, seen)
                } else {
                    Res::Block(Wait::Poll(seen, 0))
                }
            }
        };
    }
    let Some(id) = sock_id(fd) else {
        return Res::Val(-88);
    };
    // read before the look at the queue: a connection that arrives right after still ends the wait
    let seen = crate::socket::gen(id);
    crate::socket::poll();
    match crate::socket::accept(id) {
        Some(nid) => {
            if addr != 0 {
                if let Some((_, (rip, rport))) = crate::socket::names(nid) {
                    put_addr(id, addr, lenp, rip, rport);
                }
            }
            let h = Arc::new(crate::socket::Handle(nid));
            crate::socket::set_nonblock(nid, flags & 0x800 != 0);
            sock_done(
                id,
                false,
                Res::Val(
                    with(|p| {
                        p.add_fd(
                            Fd {
                                kind: FdKind::Sock(h),
                                cloexec: flags & 0x80000 != 0,
                                flags: 2,
                            },
                            0,
                        )
                    })
                    .unwrap_or(-EBADF),
                ),
            )
        }
        // not (or no longer) listening: nothing will ever come
        None if !crate::socket::kind(id).1 => sock_done(id, false, Res::Val(-EINVAL)),
        None if crate::socket::is_nonblock(id) => Res::Val(-crate::socket::EAGAIN),
        None => sock_wait(id, false, seen, -crate::socket::EAGAIN),
    }
}

/// Writes the address `ip`:`port` as the family of socket `id` shows it to `addr`: at most as many
/// bytes as `lenp` says there is room for; its whole length then goes to `lenp`.
fn put_addr(id: usize, addr: u64, lenp: u64, ip: crate::socket::Ip, port: u16) {
    let a = crate::socket::make_addr(ip, port, crate::socket::is_v6(id));
    let room = if lenp == 0 {
        None
    } else {
        get(lenp, 4).and_then(|b| crate::le::arr::<4>(&b, 0))
    };
    let room = room.map_or(a.len(), |b| u32::from_le_bytes(b) as usize);
    put(addr, &a[..room.min(a.len())]);
    if lenp != 0 {
        put(lenp, &(a.len() as u32).to_le_bytes());
    }
}

/// `setsockopt(IPPROTO_IPV6, IPV6_V6ONLY)` on an internet socket; `None`: another option or descriptor.
fn sock_only_v6(fd: u64, level: u64, opt: u64, val: u64, len: u64) -> Option<i64> {
    if (level, opt) != (IPPROTO_IPV6, IPV6_V6ONLY) {
        return None;
    }
    let id = sock_id(fd)?;
    if len < 4 {
        return Some(-EINVAL);
    }
    Some(get(val, 4).map_or(-EFAULT, |b| crate::socket::set_only_v6(id, b != [0; 4])))
}

const IPPROTO_IPV6: u64 = 41;
const IPV6_V6ONLY: u64 = 26;

fn sock_recv(id: usize, buf: u64, n: u64, flags: u64, addr: u64, lenp: u64) -> Res {
    // read before the look at the socket: data or an end arriving right after still ends the wait
    let seen = crate::socket::gen(id);
    if !ready_for(&[(buf, n)], crate::socket::waiting(id)) {
        return Res::Val(-EFAULT);
    }
    match crate::socket::recv(id, n.min(1 << 20) as usize, flags & 2 != 0) {
        crate::socket::Recv::Data(d, from) => {
            if let (Some((ip, port)), true) = (from, addr != 0) {
                put_addr(id, addr, lenp, ip, port);
            }
            sock_done(
                id,
                false,
                Res::Val(if put(buf, &d) || d.is_empty() {
                    d.len() as i64
                } else {
                    -EFAULT
                }),
            )
        }
        crate::socket::Recv::Eof => sock_done(id, false, Res::Val(0)),
        crate::socket::Recv::Err(e) => sock_done(id, false, Res::Val(e)),
        crate::socket::Recv::Wait => {
            if flags & 0x40 != 0 || crate::socket::is_nonblock(id) {
                Res::Val(-crate::socket::EAGAIN)
            } else {
                sock_wait(id, false, seen, -crate::socket::EAGAIN)
            }
        }
    }
}

/// Whether the first `n` bytes of the caller's buffers `iov` can be written, with every page of them in place
/// and its own (paging/cow.rs): asked before bytes are taken out of a queue – what was taken and could not
/// be handed over (no memory for the page) was lost.
pub(crate) fn ready_for(iov: &[(u64, u64)], n: usize) -> bool {
    let mut left = n;
    with(|p| {
        iov.iter().all(|&(b, l)| {
            let k = left.min(l as usize);
            left -= k;
            p.space().ready_to_write(b, k)
        })
    })
    .unwrap_or(false)
}

fn sys_sendto(fd: u64, buf: u64, len: u64, flags: u64, addr: u64, alen: u64) -> Res {
    if let Some(p) = crate::rtnl::route_fd(fd) {
        let Some(data) = get(buf, len.min(1 << 16) as usize) else {
            return Res::Val(-EFAULT);
        };
        return Res::Val(crate::rtnl::request(&p, &data));
    }
    // (a blocking socket, but this call must not wait: `write_res` knows only the descriptor's flag)
    if flags & crate::scm::MSG_DONTWAIT != 0 && crate::scm::is_conn(fd) {
        let Some(data) = get(buf, len.min(1 << 20) as usize) else {
            return Res::Val(-EFAULT);
        };
        return scm_res(crate::scm::send(fd, &data, &[], flags));
    }
    let Some(id) = sock_id(fd) else {
        return write_res(fd, buf, len);
    };
    let Some(data) = get(buf, (len as usize).min(SOCK_PIECE)) else {
        return Res::Val(-EFAULT);
    };
    let to = if addr != 0 {
        get(addr, (alen as usize).min(128)).and_then(|b| crate::socket::parse_addr(&b))
    } else {
        None
    };
    sock_send(
        id,
        buf,
        data,
        len as usize,
        to,
        flags & crate::scm::MSG_DONTWAIT != 0,
    )
}

/// Most bytes one attempt to send on a socket copies from the caller at once; a datagram is
/// smaller (a larger one stays too large: EMSGSIZE).
const SOCK_PIECE: usize = 1 << 16;

/// `write`/`sendto` on a socket: `first` is the first piece copied from the caller's `buf` (at
/// most [`SOCK_PIECE`]) of the `want` bytes asked for; the next pieces follow while the send window
/// takes each one whole. A blocking socket delivers everything, like Linux: what does not fit into
/// the window yet is sent after the peer's acknowledgement makes room (the call is continued, see
/// [`Res::Partial`]; nothing fits: wait and repeat). A nonblocking socket returns what fit, or
/// EAGAIN. A continued call reports the sum, also when the rest fails.
fn sock_send(
    id: usize,
    buf: u64,
    first: Vec<u8>,
    want: usize,
    to: Option<(crate::socket::Ip, u16)>,
    dontwait: bool,
) -> Res {
    // read before the attempt: an acknowledgement that makes room right after still ends the wait
    let seen = crate::socket::gen(id);
    let (sent, r) = send_pieces(id, buf, first, want, to);
    let blocking = !dontwait && !crate::socket::is_nonblock(id);
    let done = || with(|p| core::mem::take(&mut p.io_done)).unwrap_or(0) as i64;
    match (sent, r) {
        // pieces went out whole or in part: the window is full now, the rest waits for room
        (n, _) if n > 0 && n < want && blocking => match sock_wait(id, true, seen, 0) {
            Res::Block(w) => Res::Partial(n as u64, w),
            _ => Res::Val(n as i64 + done()),
        },
        (n, _) if n > 0 => sock_done(id, true, Res::Val(n as i64 + done())),
        (_, e) => {
            if e == -crate::socket::EAGAIN && blocking {
                if let Res::Block(w) = sock_wait(id, true, seen, 0) {
                    return Res::Block(w);
                }
            } else {
                sock_done(id, true, Res::Val(0));
            }
            match done() {
                0 => Res::Val(e),
                d => Res::Val(d),
            }
        }
    }
}

/// Send `first`, then further pieces of the caller's `buf` as long as each one went out whole and
/// less than `want` is sent (a datagram is one piece: it is sent whole or not at all). Returns the
/// bytes sent and the result of the last attempt when it was an error (otherwise 0).
fn send_pieces(
    id: usize,
    buf: u64,
    first: Vec<u8>,
    want: usize,
    to: Option<(crate::socket::Ip, u16)>,
) -> (usize, i64) {
    let mut piece = first;
    let mut sent = 0usize;
    loop {
        let r = crate::socket::send(id, &piece, to);
        if r < 0 {
            return (sent, r);
        }
        sent += r as usize;
        if (r as usize) < piece.len() || sent >= want {
            return (sent, 0);
        }
        match get(buf + sent as u64, (want - sent).min(SOCK_PIECE)) {
            Some(next) => piece = next,
            None => return (sent, -EFAULT),
        }
    }
}

fn sys_recvfrom(fd: u64, buf: u64, len: u64, flags: u64, addr: u64, lenp: u64) -> Res {
    if crate::scm::is_conn(fd) {
        return match crate::scm::recv(fd, &[(buf, len)], 0, 0, flags) {
            Ok(r) => {
                recv_ends_wait(fd);
                Res::Val(r.len)
            }
            Err(s) => scm_recv_res(fd, s),
        };
    }
    let Some(id) = sock_id(fd) else {
        return sys_read(fd, buf, len, None);
    };
    sock_recv(id, buf, len, flags, addr, lenp)
}

/// msghdr lesen: (Name, Namenslänge, iovec-Liste)
fn msghdr(m: u64) -> Option<(u64, u64, Vec<(u64, u64)>)> {
    let b = get(m, 56)?;
    let r = |o: usize| crate::le::u64_at(&b, o);
    Some((r(0)?, r(8)? & 0xffff_ffff, iov(r(16)?, r(24)?)))
}

/// A receive on a Unix socket that would wait: with `SO_RCVTIMEO` at most that long (then `EAGAIN`).
fn scm_recv_res(fd: u64, s: crate::scm::Step) -> Res {
    match (s, unix_read_timeout(fd)) {
        (crate::scm::Step::Wait(seen), ms) if ms != 0 => timed(ms, seen),
        (s, _) => scm_res(s),
    }
}

/// `SO_RCVTIMEO` of a connected Unix socket in milliseconds (0: none or not such a socket).
fn unix_read_timeout(fd: u64) -> u64 {
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixConn(rx, _)) => rx.read_timeout_ms.load(Ordering::Relaxed),
        _ => 0,
    })
    .unwrap_or(0)
}

/// A receive that delivered: the deadline its waits kept (`SO_RCVTIMEO`) ends.
fn recv_ends_wait(fd: u64) {
    if unix_read_timeout(fd) != 0 {
        with(|p| p.poll_dl = None);
    }
}

/// The end of a `sendmsg` on a Unix socket, or its wait: with `SO_SNDTIMEO` at most that long.
fn scm_send_res(fd: u64, s: crate::scm::Step) -> Res {
    let ms = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixConn(_, tx)) => tx.write_timeout_ms.load(Ordering::Relaxed),
        _ => 0,
    })
    .unwrap_or(0);
    match s {
        crate::scm::Step::Wait(seen) if ms != 0 => timed(ms, seen),
        s => {
            if ms != 0 {
                poll_done();
            }
            scm_res(s)
        }
    }
}

fn scm_res(s: crate::scm::Step) -> Res {
    match s {
        crate::scm::Step::Val(v) => Res::Val(v),
        crate::scm::Step::Wait(seen) => Res::Block(Wait::Net(seen)),
    }
}

/// The control buffer of a msghdr (at most 4 KiB are read).
fn msg_control(m: u64) -> Option<Vec<u8>> {
    let b = get(m + 32, 16)?;
    let (at, len) = (
        u64::from_le_bytes(b[0..8].try_into().ok()?),
        u64::from_le_bytes(b[8..16].try_into().ok()?),
    );
    if at == 0 || len == 0 {
        return Some(Vec::new());
    }
    get(at, len.min(4096) as usize)
}

fn sys_sendmsg(fd: u64, m: u64, flags: u64) -> Res {
    let Some((name, nlen, v)) = msghdr(m) else {
        return Res::Val(-EFAULT);
    };
    // one message: at most 1 MiB in total
    let mut data = Vec::new();
    for (b, l) in v {
        let room = (1usize << 20) - data.len();
        if room == 0 {
            break;
        }
        match get(b, (l as usize).min(room)) {
            Some(d) if crate::mem::try_reserve(&mut data, d.len()) => data.extend_from_slice(&d),
            Some(_) => return Res::Val(-ENOMEM),
            None => {}
        }
    }
    if crate::scm::is_conn(fd) {
        let Some(ctl) = msg_control(m) else {
            return Res::Val(-EFAULT);
        };
        return scm_send_res(fd, crate::scm::send(fd, &data, &ctl, flags));
    }
    if let Some(p) = crate::rtnl::route_fd(fd) {
        return Res::Val(crate::rtnl::request(&p, &data));
    }
    let Some(id) = sock_id(fd) else {
        // pipe or other descriptor: write the bytes
        return write_bytes(fd, &data);
    };
    let to = if name != 0 {
        get(name, (nlen as usize).min(128)).and_then(|b| crate::socket::parse_addr(&b))
    } else {
        None
    };
    // read before the attempt: an acknowledgement that makes room right after still ends the wait
    let seen = crate::socket::gen(id);
    match crate::socket::send(id, &data, to) {
        // the message is gathered from several buffers, the call cannot be continued: a full send
        // window waits, what fit is a short send (the caller sends the rest)
        r if r == -crate::socket::EAGAIN
            && flags & crate::scm::MSG_DONTWAIT == 0
            && !crate::socket::is_nonblock(id) =>
        {
            sock_wait(id, true, seen, r)
        }
        r => sock_done(id, true, Res::Val(r)),
    }
}

fn sys_sendmmsg(fd: u64, vec: u64, n: u64) -> Res {
    let mut done = 0;
    for i in 0..n.min(64) {
        let m = vec + i * 64;
        match sys_sendmsg(fd, m, 0) {
            Res::Val(r) if r >= 0 => {
                put(m + 56, &(r as u32).to_le_bytes());
                done += 1;
            }
            Res::Val(e) => return Res::Val(if done > 0 { done } else { e }),
            other => return other,
        }
    }
    Res::Val(done)
}

fn sys_recvmsg(fd: u64, m: u64, flags: u64) -> Res {
    let Some((name, _, v)) = msghdr(m) else {
        return Res::Val(-EFAULT);
    };
    if crate::scm::is_conn(fd) {
        let Some(c) = get(m + 32, 16) else {
            return Res::Val(-EFAULT);
        };
        let (ctl, room) = (
            u64::from_le_bytes(c[0..8].try_into().unwrap_or([0; 8])),
            u64::from_le_bytes(c[8..16].try_into().unwrap_or([0; 8])),
        );
        return match crate::scm::recv(fd, &v, ctl, if ctl == 0 { 0 } else { room }, flags) {
            Ok(r) => {
                put(m + 40, &r.ctl_len.to_le_bytes());
                put(m + 48, &r.msg_flags.to_le_bytes());
                put(m + 8, &0u32.to_le_bytes());
                recv_ends_wait(fd);
                Res::Val(r.len)
            }
            Err(s) => scm_recv_res(fd, s),
        };
    }
    let Some(id) = sock_id(fd) else {
        // other descriptors: read into the first buffer
        let r = match v.first() {
            Some(&(b, l)) => sys_read(fd, b, l, None),
            None => Res::Val(0),
        };
        if matches!(r, Res::Val(n) if n >= 0) {
            crate::scm::received(fd, name, m);
        }
        return r;
    };
    let total = v.iter().fold(0u64, |a, x| a.saturating_add(x.1));
    // read before the look at the socket (as in `sock_recv`)
    let seen = crate::socket::gen(id);
    if !ready_for(&v, crate::socket::waiting(id)) {
        return Res::Val(-EFAULT);
    }
    match crate::socket::recv(id, total.min(1 << 20) as usize, flags & 2 != 0) {
        crate::socket::Recv::Data(d, from) => {
            with(|p| crate::scm::scatter(p, &v, &d));
            if let (Some((ip, port)), true) = (from, name != 0) {
                put_addr(id, name, m + 8, ip, port);
            }
            put(m + 40, &0u64.to_le_bytes());
            put(m + 48, &0u32.to_le_bytes());
            sock_done(id, false, Res::Val(d.len() as i64))
        }
        crate::socket::Recv::Eof => sock_done(id, false, Res::Val(0)),
        crate::socket::Recv::Err(e) => sock_done(id, false, Res::Val(e)),
        crate::socket::Recv::Wait => {
            if flags & 0x40 != 0 || crate::socket::is_nonblock(id) {
                Res::Val(-crate::socket::EAGAIN)
            } else {
                sock_wait(id, false, seen, -crate::socket::EAGAIN)
            }
        }
    }
}

fn sys_bind(fd: u64, addr: u64, len: u64) -> i64 {
    // a device event socket listens to everything from its creation on: the address is not needed
    if crate::devices::events::is_event_fd(fd) || crate::rtnl::route_fd(fd).is_some() {
        return 0;
    }
    if let Some(us) = unix_sock(fd) {
        let Some((path, abstract_name)) = unix_path(addr, len) else {
            return -22;
        };
        // a path gets a node in the file tree (EADDRINUSE if something is there); an abstract name
        // is taken while its listener lives
        let path = match locate(-100, &path, true)
            .and_then(|l| crate::uds::bind_node(&l, abstract_name).map(|_| l.host))
        {
            Ok(host) => unix_key(host, abstract_name),
            Err(e) => return e,
        };
        let mut list = UNIX_LISTEN.lock();
        if abstract_name
            && list
                .iter()
                .any(|(p, s, _)| *p == path && s.strong_count() > 0)
        {
            return -98;
        }
        // a listener whose node was removed is no longer reachable under this path
        list.retain(|(p, _, _)| *p != path);
        *us.lock() = proc::UnixState::Listening(path.clone(), alloc::collections::VecDeque::new());
        // the list is shared (its growth belongs to the kernel); the entry goes when the socket closes
        let who = crate::uds::me();
        crate::heap::kernel(|| list.push((path, Arc::downgrade(&us), who)));
        return 0;
    }
    let Some(id) = sock_id(fd) else { return -88 };
    let Some(b) = get(addr, (len as usize).min(128)) else {
        return -EFAULT;
    };
    if let Some(r) = crate::socket::eapol::bind(id, &b) {
        return r;
    }
    let Some((ip, port)) = crate::socket::parse_addr(&b) else {
        return -97;
    };
    crate::socket::bind(id, ip, port)
}

fn sys_sockname(fd: u64, addr: u64, lenp: u64, peer: bool) -> i64 {
    if !peer && crate::rtnl::route_fd(fd).is_some() {
        put(addr, &crate::rtnl::own_addr());
        put(lenp, &12u32.to_le_bytes());
        return 0;
    }
    // a Unix socket: its family and no name (GLib's GSocket asks before it adopts a descriptor;
    // ENOTSOCK made WebKit's processes fail to adopt their IPC socket)
    if with(|p| {
        matches!(
            p.fd(fd).map(|d| &d.kind),
            Some(FdKind::UnixConn(..) | FdKind::UnixSock(_))
        )
    })
    .unwrap_or(false)
    {
        if peer {
            return 0;
        }
        let Some(room) = with(|p| crate::proc::read_user(p.space(), lenp, 4)).flatten() else {
            return -EFAULT;
        };
        let room = u32::from_le_bytes([room[0], room[1], room[2], room[3]]) as usize;
        if room >= 2 {
            put(addr, &1u16.to_le_bytes());
        }
        put(lenp, &2u32.to_le_bytes());
        return 0;
    }
    let Some(id) = sock_id(fd) else { return -88 };
    let Some((l, r)) = crate::socket::names(id) else {
        return -EBADF;
    };
    let (ip, port) = if peer { r } else { l };
    if peer && port == 0 {
        return -107;
    }
    put_addr(id, addr, lenp, ip, port);
    0
}

fn sys_getsockopt(fd: u64, level: u64, opt: u64, val: u64, lenp: u64) -> i64 {
    let Some(id) = sock_id(fd) else {
        return crate::uds::getsockopt(fd, level, opt, val, lenp);
    };
    if level == 1 && matches!(opt, crate::uds::SO_RCVTIMEO | crate::uds::SO_SNDTIMEO) {
        return crate::uds::reply_timeval(
            val,
            lenp,
            crate::socket::timeout(id, opt == crate::uds::SO_SNDTIMEO),
        );
    }
    let (stream, listens) = crate::socket::kind(id);
    let v: i32 = match (level, opt) {
        (1, 4) => -(crate::socket::pending_error(id) as i32),
        // SO_TYPE, SO_DOMAIN (AF_INET, AF_INET6), SO_PROTOCOL (TCP / UDP)
        (1, 3) => {
            if stream {
                1
            } else {
                2
            }
        }
        (1, 39) => {
            if crate::socket::is_v6(id) {
                10
            } else {
                2
            }
        }
        (IPPROTO_IPV6, IPV6_V6ONLY) => crate::socket::only_v6(id) as i32,
        (1, 38) => {
            if stream {
                6
            } else {
                17
            }
        }
        // SO_ACCEPTCONN
        (1, 30) => listens as i32,
        _ => crate::socket::alive::Wish::of(level, opt)
            .map_or(0, |w| crate::socket::alive::get(id, w)),
    };
    put(val, &v.to_le_bytes());
    put(lenp, &4u32.to_le_bytes());
    0
}

// ------------------------------------------------------------------ Speicher

fn sys_brk(addr: u64) -> i64 {
    with(|p| {
        if addr <= p.g.brk.start || addr > p.g.brk.limit {
            return p.g.brk.end as i64;
        }
        let new = (addr + 4095) & !4095;
        // RLIMIT_DATA on the break (rlimit::regel::daten_erlaubt; private mappings are not counted)
        let daten = crate::rlimit::regel::daten_erlaubt(
            p.g.rlim.weich(crate::rlimit::DATA),
            p.g.brk.end - p.g.brk.start,
            new.saturating_sub(p.g.brk.end),
        );
        if !daten || !crate::rlimit::as_erlaubt(p, new.saturating_sub(p.g.brk.end)) {
            return p.g.brk.end as i64;
        }
        let mut a = p.g.brk.end;
        while a < new {
            if p.space_mut().map(a, true, false).is_none() {
                // no memory: like Linux the break stays where it was
                let old = p.g.brk.end;
                while a > old {
                    a -= 4096;
                    p.space_mut().unmap(a);
                }
                return old as i64;
            }
            a += 4096;
        }
        let mut a = new;
        while a < p.g.brk.end {
            p.space_mut().unmap(a);
            a += 4096;
        }
        p.g.brk.end = new;
        addr as i64
    })
    .unwrap_or(-ENOMEM)
}

/// Where a new mapping of `len` bytes goes (vmplace.rs).
pub(crate) fn place(p: &mut Proc, addr: u64, len: u64, flags: u64) -> Result<u64, i64> {
    crate::vmplace::place(p, addr, len, flags)
}

/// Largest mapping (a language model file is mapped as a whole: tens of gigabytes).
const MMAP_MAX: u64 = 1 << 36;

/// The content of the file `fd` names for `mmap`: `-EBADF` for no file, `-EPERM` for executable
/// pages of a file below a `noexec` mount (as Linux).
/// The data of the file `fd` for a private mapping, and whether it lies below a `noexec` mount;
/// `-EINVAL` for an `off` that is no page of it (as Linux, and as for `MAP_SHARED`).
fn mmap_file(fd: i64, prot: u64, off: u64) -> Result<(Arc<Vec<u8>>, bool), i64> {
    if off & 0xfff != 0 {
        return Err(-EINVAL);
    }
    match with(|p| match p.fd(fd as u64).map(|d| &d.kind) {
        Some(FdKind::File { of, no_exec, .. }) => Some((of.data(), *no_exec)),
        _ => None,
    })
    .flatten()
    {
        Some((_, true)) if prot & PROT_EXEC != 0 => Err(-EPERM),
        Some(d) => Ok(d),
        None => Err(-EBADF),
    }
}

/// `MAP_SHARED` of a file (filemap.rs): `None` when `fd` is no file.
fn mmap_file_shared(addr: u64, len: u64, prot: u64, flags: u64, fd: i64, off: u64) -> Option<i64> {
    let (of, writable, no_exec) = with(|p| match p.fd(fd as u64).map(|d| &d.kind) {
        Some(FdKind::File {
            of, write, no_exec, ..
        }) => Some((of.clone(), *write, *no_exec)),
        _ => None,
    })
    .flatten()?;
    let want_write = prot & 2 != 0;
    if off & 0xfff != 0 {
        return Some(-EINVAL);
    }
    if want_write && !writable {
        return Some(-EACCES);
    }
    if no_exec && prot & PROT_EXEC != 0 {
        return Some(-EPERM);
    }
    let Some(what) = crate::filemap::object(&of, (want_write, off)) else {
        return Some(-ENOMEM);
    };
    Some(crate::shm::map(addr, len, flags, what))
}

/// Why the file behind `fd` cannot be mapped at all: opened write-only, whatever the protection
/// (Linux: `EACCES`).
fn file_unmappable(fd: i64) -> Option<i64> {
    with(|p| p.fd(fd as u64).is_some_and(|d| crate::ofile::write_only(d)))
        .unwrap_or(false)
        .then_some(-EACCES)
}

/// `mmap` of a file that is not held in memory (`ofile/large.rs`; one opened for reading only is a
/// memory object, `bigfile.rs`): shared, the pages of its object; private, a copy of the range.
/// `None`: `fd` is no such file.
fn mmap_file_large(addr: u64, len: u64, prot: u64, flags: u64, fd: i64, off: u64) -> Option<i64> {
    let (of, writable, no_exec) = crate::ofile::spooled_of(fd as u64)?;
    if off & 0xfff != 0 {
        return Some(-EINVAL);
    }
    if no_exec && prot & PROT_EXEC != 0 {
        return Some(-EPERM);
    }
    let shared = matches!(flags & 0xf, 1 | 3);
    let want_write = shared && prot & 2 != 0;
    if want_write && !writable {
        return Some(-EACCES);
    }
    if !shared {
        let obj = crate::filemap::live(of.node())
            .or_else(|| crate::filemap::large_pages(&of).map(Arc::new));
        return Some(obj.map_or(-ENOMEM, |obj| {
            crate::shm::copy(addr, len, prot, flags, (&obj, no_exec), off)
        }));
    }
    let Some(what) = crate::filemap::object_large(&of, (want_write, off)) else {
        return Some(-ENOMEM);
    };
    Some(crate::shm::map(addr, len, flags, what))
}

fn sys_mmap(addr: u64, len: u64, prot: u64, flags: u64, fd: i64, off: u64) -> i64 {
    if len == 0 || len > MMAP_MAX {
        return -EINVAL;
    }
    let len = (len + 4095) & !4095;
    // RLIMIT_AS (rlimit.rs): der Adressraum wächst nicht über die Grenze
    if !with(|p| crate::rlimit::as_erlaubt(p, len)).unwrap_or(true) {
        return -ENOMEM;
    }
    if flags & 0x20 == 0 {
        if let Some(e) = file_unmappable(fd) {
            return e;
        }
        // a file not held in memory; a memory object or the framebuffer: shared pages or a copy
        if let Some(r) = mmap_file_large(addr, len, prot, flags, fd, off)
            .or_else(|| crate::shm::mmap(addr, len, prot, flags, fd, off))
        {
            return r;
        }
    }
    // MAP_SHARED | MAP_ANONYMOUS: shared with the children made after the call (sysfuzz, P4.7)
    if flags & 0x20 != 0 && matches!(flags & 0xf, 1 | 3) {
        return crate::shm::anon_shared(addr, len, prot, flags);
    }
    if flags & 0x20 == 0 && matches!(flags & 0xf, 1 | 3) {
        if let Some(r) = mmap_file_shared(addr, len, prot, flags, fd, off) {
            return r;
        }
    }
    if flags & 0x20 == 0 {
        // a private mapping: a copy of what shared ones hold now, or (libraries) one object's pages for all
        if let Some(r) = mmap_file_live(addr, len, prot, flags, fd, off)
            .or_else(|| mmap_file_private_ro(addr, len, prot, flags, fd, off))
        {
            return r;
        }
    }
    let data = if flags & 0x20 == 0 {
        match mmap_file(fd, prot, off) {
            Ok(d) => Some(d),
            Err(e) => return e,
        }
    } else {
        None
    };
    let file_noexec = data.as_ref().is_some_and(|d| d.1);
    let data = data.map(|d| d.0);
    with(|p| {
        let va = match place(p, addr, len, flags) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let (w, x) = (prot & 2 != 0 || data.is_some(), prot & 4 != 0);
        if data.is_none() {
            // anonym: nur reservieren – Seiten entstehen beim ersten Zugriff (glibc reserviert z. B. 64 MB je Arena);
            // beschreibbar nur, wenn es verlangt ist: Die Schutzseite unter einem Fadenstapel ist nie anderes als das hier
            if !p.space().unreserve(va, len) || !p.space().reserve(va, len, w, x) {
                return -ENOMEM;
            }
            return va as i64;
        }
        map_copy(
            p,
            va,
            len,
            (w, x),
            data.as_deref().map(|d| (&d[..], off)),
            file_noexec,
        )
    })
    .unwrap_or(-ENOMEM)
}

/// `MAP_PRIVATE` of a file that is mapped shared somewhere: a copy of its object, which holds the current
/// bytes (`filemap::live`). `None`: not such a file.
fn mmap_file_live(addr: u64, len: u64, prot: u64, flags: u64, fd: i64, off: u64) -> Option<i64> {
    let (obj, no_exec) = with(|p| match p.fd(fd as u64).map(|d| &d.kind) {
        Some(FdKind::File { of, no_exec, .. }) => {
            crate::filemap::live(of.node()).map(|o| (o, *no_exec))
        }
        _ => None,
    })
    .flatten()?;
    if off & 0xfff != 0 {
        return Some(-EINVAL);
    }
    if no_exec && prot & PROT_EXEC != 0 {
        return Some(-EPERM);
    }
    Some(crate::shm::copy(
        addr,
        len,
        prot,
        flags,
        (&obj, no_exec),
        off,
    ))
}

/// Private read-only file mappings from this size on share the file object's pages; smaller ones
/// stay a private copy (a page or two: not worth an object).
const PRIVATE_SHARE_MIN: u64 = 64 * 1024;

/// `MAP_PRIVATE` without `PROT_WRITE` of a file: its pages from the file's object (`filemap::object_same`),
/// shared with every other such mapping, never writable until `mprotect` copies them
/// (`copy_private_file`); what lies past the file's last page is zeros as before. `None`: not such a
/// case (no file, a `noexec` file, an object that differs from the file now, no memory) – the caller
/// makes a private copy.
fn mmap_file_private_ro(
    addr: u64,
    len: u64,
    prot: u64,
    flags: u64,
    fd: i64,
    off: u64,
) -> Option<i64> {
    if flags & 0xf != 2 || prot & 2 != 0 || len < PRIVATE_SHARE_MIN {
        return None;
    }
    let (data, node, no_exec) = with(|p| match p.fd(fd as u64).map(|d| &d.kind) {
        Some(FdKind::File { of, no_exec, .. }) if !of.spooled() => {
            Some((of.data(), of.node().clone(), *no_exec))
        }
        _ => None,
    })
    .flatten()?;
    if no_exec || off & 0xfff != 0 || data.is_empty() {
        return None;
    }
    if off >= (data.len() as u64).div_ceil(4096) * 4096 {
        return None;
    }
    let obj = crate::filemap::object_same(&node, &data)?;
    drop(data);
    crate::shm::lend(addr, len, (prot, flags), obj, off)
}

/// Pages for `[va, va + len)` at once, filled from `data` at `off` (a private copy of a file): `va`, or
/// `ENOMEM` with nothing of it left mapped.
fn map_copy(
    p: &mut Proc,
    va: u64,
    len: u64,
    (w, x): (bool, bool),
    data: Option<(&[u8], u64)>,
    noexec: bool,
) -> i64 {
    let mut a = va;
    while a < va + len {
        let Some(pa) = p.space_mut().map(a, w, x) else {
            // no memory: take back what this call mapped
            while a > va {
                a -= 4096;
                p.space_mut().unmap(a);
            }
            return -ENOMEM;
        };
        if noexec {
            p.space().mark_noexec_file(a);
        }
        if let Some((d, off)) = data {
            // `off` is the caller's: a sum past the end of the numbers is past the file (it wrapped
            // around to the file's start before)
            let s = off
                .checked_add(a - va)
                .and_then(|s| usize::try_from(s).ok())
                .unwrap_or(usize::MAX);
            if s < d.len() {
                let n = (d.len() - s).min(4096);
                // SAFETY: `pa` is the page just mapped for `a` (own, 4 KiB); `n` bytes fit in it and in `d`.
                unsafe { core::ptr::copy_nonoverlapping(d[s..].as_ptr(), pa as *mut u8, n) };
            }
        }
        a += 4096;
    }
    va as i64
}

/// The process whose own memory was last made executable (`sys_mprotect`).
static JIT_NOTED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// `mprotect(addr, len, prot)`: the rights of mapped pages and of the reserved range change at once.
/// Never executable for a copy of a `noexec` file and no new right for a shared page (`EACCES`, as
/// Linux) – but for a read-only mapping of the process's own memory object, which may become
/// executable (a JIT's code heap; logged once per process). `PROT_NONE` leaves a page readable (x86 has no user page without read access): writes
/// and execution fault.
pub(crate) fn mprotect(addr: u64, len: u64, prot: u64) -> i64 {
    sys_mprotect(addr, len, prot)
}

fn sys_mprotect(addr: u64, len: u64, prot: u64) -> i64 {
    if addr & 0xfff != 0
        || addr < crate::paging::USER_LOW
        || len > MMAP_MAX
        || addr >= USER_TOP
        || addr + len > USER_TOP
    {
        return -EINVAL;
    }
    // PROT_READ | PROT_WRITE | PROT_EXEC (PROT_GROWSDOWN/UP are not supported)
    if prot & !7 != 0 {
        return -EINVAL;
    }
    let len = (len + 4095) & !4095;
    let (w, x) = (prot & 2 != 0, prot & PROT_EXEC != 0);
    with(|p| {
        let sp = p.space();
        // the process's own memory object (memfd_create): a mapping of it may become executable
        // (a JIT's code heap) or writable (the view the code is written through) – never both at
        // once, never another process's object, a file or the framebuffer (paging.rs `may_protect`)
        let own = match (w, x) {
            (false, true) => sp.own_objects(addr, len, p.tgid),
            (true, false) => sp.own_objects_writable(addr, len, p.tgid),
            _ => false,
        };
        // a private read-only file mapping that becomes writable gets its own copy of those pages first
        if w && !sp.copy_private_file(addr, len) {
            return -ENOMEM;
        }
        if !sp.may_protect(addr, len, w, x, own) {
            return -EACCES;
        }
        // noted once per process in a row (never a line per call)
        if own && x && JIT_NOTED.swap(p.tgid, core::sync::atomic::Ordering::Relaxed) != p.tgid {
            crate::kprintln!("{}", crate::msg::own_code(&p.name, p.tgid));
        }
        if !sp.relabel(addr, len, w, x) {
            return -ENOMEM;
        }
        let mut a = addr;
        while a < addr + len {
            sp.protect(a, w, x);
            a += 4096;
        }
        // threads on other cores drop the old rights before this call returns (paging/mark.rs)
        0
    })
    .unwrap_or(-ENOMEM)
}

/// `madvise`: `MADV_DONTNEED` (4), `MADV_FREE` (8) and `MADV_DONTNEED_LOCKED` (24) give anonymous pages back (zeros on
/// the next access, `drop_anonymous`). The hints are accepted and change nothing. Whatever promises something the kernel
/// does not do is refused as unknown, as an older Linux does, and the caller takes its other way: `MADV_GUARD_INSTALL`
/// (102, glibc 2.42 for the guard page of every thread's stack – accepted until 25.12.2026, the page stayed writable),
/// `MADV_WIPEONFORK` (18, keys a child must not have), `MADV_REMOVE` (9), `MADV_POPULATE_*` (22, 23).
fn sys_madvise(addr: u64, len: u64, advice: u64) -> i64 {
    if addr & 0xfff != 0
        || addr < crate::paging::USER_LOW
        || len > MMAP_MAX
        || addr >= USER_TOP
        || addr + len > USER_TOP
    {
        return -EINVAL;
    }
    match advice {
        4 | 8 | 24 => {
            let end = addr + ((len + 4095) & !4095);
            with(|p| p.space().drop_anonymous(addr, end));
            0
        }
        0..=3 | 10..=17 | 19..=21 | 25 => 0,
        _ => -EINVAL,
    }
}

fn sys_munmap(addr: u64, len: u64) -> i64 {
    // same bound as mmap: without it one call walks up to 2^52 pages while holding the process lock
    if addr & 0xfff != 0
        || addr < crate::paging::USER_LOW
        || len > MMAP_MAX
        || addr >= USER_TOP
        || addr + len > USER_TOP
    {
        return -EINVAL;
    }
    // shared file mappings in the range are written to their files before the process lock is taken for
    // the unmapping (filemap.rs: the store may wait for a disk behind a driver process)
    crate::filemap::sync_range(addr, (len + 4095) & !4095);
    with(|p| {
        if !p.space().unreserve(addr, (len + 4095) & !4095) {
            return -ENOMEM;
        }
        p.space().unmap_shared(addr, (len + 4095) & !4095);
        p.space().unmap_range(addr, addr + ((len + 4095) & !4095));
        p.space()
            .prune(addr, addr + ((len + 4095) & !4095), p.g.vm.mmap_next);
        // the pages are freed once no other core can reach them any more (paging/mark.rs)
        0
    })
    .unwrap_or(-EINVAL)
}

// ------------------------------------------------------------------ Prozesse

fn sys_fork(f: &mut TrapFrame, flags: u64, stack: u64, ptid: u64, ctid: u64, tls: u64) -> i64 {
    const VM: u64 = 0x100;
    const FILES: u64 = 0x400;
    const VFORK: u64 = 0x4000;
    const THREAD: u64 = 0x10000;
    const SETTLS: u64 = 0x80000;
    const PARENT_SETTID: u64 = 0x10_0000;
    const CHILD_CLEARTID: u64 = 0x20_0000;
    const CHILD_SETTID: u64 = 0x100_0000;
    // as Linux: a thread shares the address space (CLONE_THREAD needs CLONE_VM) – without it the
    // "thread" was a separate process with the caller's thread-group expectations
    if flags & THREAD != 0 && flags & VM == 0 {
        return -EINVAL;
    }
    // as arch_prctl(ARCH_SET_FS) and Linux: a thread pointer outside the user half is refused – the
    // scheduler writes it into FS_BASE, and `wrmsr` with an address that is not canonical raises #GP
    // in the kernel (the core stopped, the thread on it could no longer be ended)
    if flags & SETTLS != 0 && tls >= USER_TOP {
        return -EPERM;
    }
    if let Some(e) = crate::rlimit::nproc_voll() {
        return e;
    }
    let pid = proc::new_pid();
    // SAFETY: reads the FS base MSR of this core (the caller's user FS); no memory is touched.
    let fs_now = unsafe { crate::paging::rdmsr(0xC000_0100) };
    let thread = flags & VM != 0 && flags & VFORK == 0;
    // namespaces: mount, pid and network exist; a thread cannot get its own
    let new_ns = flags & (calls::CLONE_NEWNS | calls::CLONE_NEWPID);
    let new_net = flags & calls::CLONE_NEWNET != 0;
    let new_user = flags & calls::CLONE_NEWUSER != 0;
    if flags & calls::CLONE_NEW_UNSUPPORTED != 0
        || (new_ns != 0 || new_net || new_user) && (thread || flags & THREAD != 0)
    {
        return -EINVAL;
    }
    let child = with(|p| {
        if (new_ns != 0 || new_net) && !p.g.iso.rights.has(Rights::MOUNT) {
            return Err(-EPERM);
        }
        let user_ns = if new_user {
            Some(crate::isolation::idmaps::make(&p.g.iso)?)
        } else {
            p.g.iso.userns.clone()
        };
        // pid namespace of the child: a new one, or the one set for children (unshare/setns)
        let child_ns = if thread {
            if !Arc::ptr_eq(p.link.ns(), &p.g.iso.pid_ns_children) {
                return Err(-EINVAL);
            }
            p.link.ns().clone()
        } else if flags & calls::CLONE_NEWPID != 0 {
            match crate::isolation::pid::PidNs::child(&p.g.iso.pid_ns_children) {
                Some(ns) => ns,
                None => return Err(-28),
            }
        } else {
            p.g.iso.pid_ns_children.clone()
        };
        if child_ns.is_dead() {
            return Err(-ENOMEM);
        }
        // resource group: a process started in new namespaces (a cell) gets its own group, every
        // other child stays in the parent's. The thread is counted first (`pids.max`), and all
        // that the child needs is charged to its group.
        let res = if new_ns != 0 {
            match crate::groups::create_cell(p.g.res, pid) {
                Ok(g) => g,
                Err(e) => return Err(e.errno()),
            }
        } else {
            p.g.res
        };
        let Some(pids) = crate::groups::PidCharge::new(res) else {
            if new_ns != 0 {
                let _ = crate::groups::remove(res);
            }
            return Err(-EAGAIN);
        };
        crate::heap::scope(res, || {
            if thread || flags & VM != 0 {
                // several tasks in one address space from now on: pages leave it with care (paging/mark.rs)
                p.space().set_multi();
            }
            let g = if thread {
                // Faden: Adressraum, Dateien, Signale gemeinsam
                p.g.clone()
            } else {
                let mut iso = p.g.iso.clone();
                iso.pid_ns_children = child_ns.clone();
                if flags & calls::CLONE_NEWNS != 0 {
                    iso.mnt = iso.mnt.copy();
                }
                if new_net {
                    iso.net.ns = crate::isolation::net::new_namespace();
                }
                iso.userns = user_ns;
                let mut fds: Vec<Option<Fd>> =
                    crate::mem::try_with_capacity(p.g.fds.len()).ok_or(-ENOMEM)?;
                for o in p.g.fds.iter() {
                    fds.push(o.as_ref().map(|d| {
                        let mut n = d.dup();
                        // CLONE_FILES is not modelled as sharing: the child gets its own table either way
                        n.cloexec = if flags & FILES != 0 { false } else { d.cloexec };
                        n
                    }));
                }
                proc::Shared::new(proc::Group {
                    // vfork with CLONE_VM: the child runs in the parent's memory until execve/_exit
                    // (glibc's posix_spawn reports a failed execve through it); else a copy
                    space: Some(if flags & VM != 0 {
                        p.g.space.clone().ok_or(-ENOMEM)?
                    } else {
                        Arc::new(p.space().fork().ok_or(-ENOMEM)?)
                    }),
                    fds,
                    cwd: p.g.cwd.clone(),
                    brk: p.g.brk,
                    vm: p.g.vm,
                    umask: p.g.umask,
                    exe: p.g.exe.clone(),
                    acct: Default::default(),
                    cmdline: p.g.cmdline.clone(),
                    sigact: p.g.sigact,
                    auxv: p.g.auxv.clone(),
                    iso,
                    exe_host: p.g.exe_host.clone(),
                    res,
                    rlim: p.g.rlim.fuer_kind(),
                })
            };
            let kstack = crate::kstack::KStack::new(proc::KSTACK).ok_or(-ENOMEM)?;
            // numbers of the child: as the parent sees it (return value) and as it sees itself
            // (the tables of the namespaces are shared: they belong to the kernel)
            let link = crate::heap::kernel(|| crate::isolation::pid::PidLink::new(child_ns, pid));
            let seen_by_parent = shown(p, pid);
            let seen_by_child = link.ns().local(pid).unwrap_or(0);
            let mut fr = f.clone();
            fr.rax = 0;
            if stack != 0 {
                fr.rsp = stack;
            }
            if flags & PARENT_SETTID != 0 && ptid != 0 {
                proc::write_user(p.space(), ptid, &(seen_by_parent as u32).to_le_bytes());
            }
            if flags & CHILD_SETTID != 0 && ctid != 0 {
                // the child's space was set just above (`Some` in both arms)
                if let Some(sp) = g.space.as_ref() {
                    proc::write_user(sp, ctid, &(seen_by_child as u32).to_le_bytes());
                }
            }
            let tgid = if thread || flags & THREAD != 0 {
                p.tgid
            } else {
                pid
            };
            Ok((
                seen_by_parent,
                Proc {
                    pid,
                    tgid,
                    ppid: if tgid == pid { p.tgid } else { p.ppid },
                    pgid: p.pgid,
                    name: p.name.clone(),
                    state: State::Ready,
                    frame: alloc::boxed::Box::new(fr),
                    kstack,
                    fs_base: if flags & SETTLS != 0 { tls } else { fs_now },
                    // TLS entries and segment selectors as the parent's (a new TLS base clears %fs, as Linux)
                    tls: p.tls,
                    segs: {
                        let mut s = crate::arch::user_segs();
                        if flags & SETTLS != 0 {
                            s[2] = 0;
                        }
                        s
                    },
                    // SAFETY: reads the user GS base waiting in KERNEL_GS_BASE on this core; no memory is touched.
                    gs_base: unsafe { crate::paging::rdmsr(0xC000_0102) },
                    // a new thread starts without an alternate signal stack; a forked child keeps it (as Linux)
                    altstack: if thread {
                        proc::AltStack::default()
                    } else {
                        p.altstack
                    },
                    fault: None,
                    clear_tid: if flags & CHILD_CLEARTID != 0 { ctid } else { 0 },
                    robust: 0,
                    sigmask: p.sigmask,
                    pending: 0,
                    sus_mask: None,
                    killed: None,
                    quit: false,
                    tune: p.tune.inherit(),
                    on_cpu: false,
                    closing: false,
                    poll_dl: None,
                    g,
                    link,
                    pids,
                    io_done: 0,
                    watch: Vec::new(),
                    blocked_at: 0,
                    looks: (0, false),
                    again: false,
                    ready_at: crate::arch::rdtsc(),
                    pdeathsig: 0,
                    // the filter goes to every child, thread or process (ultar_sysfilter::erben)
                    sysfilter: p.sysfilter.clone(),
                    sysfilter_args: p.sysfilter_args,
                    // allocation failure injection (tests only, zuteilfehler.rs) goes to the children as well
                    zuteilfehler: p.zuteilfehler,
                    // PR_SET_SPECULATION_CTRL goes to every child (as Linux)
                    spek: p.spek,
                    prctl: p.prctl,
                },
            ))
        })
        .and_then(|(seen, child)| {
            // the box is the child's (charged to its group); the process table is the kernel's
            let boxed = crate::heap::scope(res, || alloc::boxed::Box::new(child));
            Ok((seen, boxed))
        })
    });
    let (seen, child) = match child {
        Some(Ok(c)) => c,
        Some(Err(e)) => return e,
        None => return -ENOMEM,
    };
    {
        // the namespace's pid 1 may have ended meanwhile: checked under the same lock that ends it
        let mut ps = PROCS.lock();
        if child.link.ns().is_dead() || !crate::heap::kernel(|| crate::mem::try_reserve(&mut ps, 1))
        {
            return -ENOMEM;
        }
        ps.push(child);
    }
    if flags & VFORK != 0 {
        proc::vfork_started(pid, with(|p| p.tgid).unwrap_or(0));
        block(f, Wait::Vfork(pid), false, seen);
    }
    seen
}

fn sys_execve(f: &mut TrapFrame, path: u64, argv: u64, envp: u64) -> i64 {
    let args = with(|p| {
        let sp = p.space();
        Some((
            proc::read_cstr(sp, path)?,
            proc::read_strv(sp, argv)?,
            proc::read_strv(sp, envp)?,
        ))
    })
    .flatten();
    let Some((path, argv, envp)) = args else {
        return -EFAULT;
    };
    crate::kernspeed::mark(&alloc::format!("exec {path}"));
    match program(path, argv) {
        Ok((loc, data, argv)) => exec_image(f, &data, argv, envp, &loc),
        Err(e) => e,
    }
}

/// The program `execve(path, argv)` runs, with its arguments: the file itself or, for a script, its interpreter
/// (script.rs – which hears the script's name as the caller gave it, not the resolved one).
fn program(
    mut path: String,
    mut argv: Vec<String>,
) -> Result<(Loc, Arc<Vec<u8>>, Vec<String>), i64> {
    for _ in 0..=crate::script::DEEPEST {
        // looked up in the caller's view; `host` is its place in the kernel's tree
        let loc = locate(-100, &path, true)?;
        if loc.no_exec {
            return Err(-EACCES);
        }
        crate::perm::may_exec(&loc.host)?;
        let data = match fs::open(&loc.host) {
            Some(fs::Node::File(d)) => d,
            Some(_) => return Err(-EACCES),
            None => return Err(-ENOENT),
        };
        if !crate::script::is(&data) {
            return Ok((loc, data, argv));
        }
        let line = crate::script::Line::read(&data).ok_or(-ENOEXEC)?;
        argv = line.argv(path, argv);
        path = line.interpreter;
    }
    Err(-ELOOP)
}

fn exec_image(
    f: &mut TrapFrame,
    data: &[u8],
    argv: Vec<String>,
    envp: Vec<String>,
    loc: &Loc,
) -> i64 {
    let path = loc.view.as_str();
    // the dynamic loader named by the program is read through the caller's view as well
    // (never from below a `noexec` mount, as Linux refuses such an interpreter)
    let read = |p: &str| {
        locate(-100, p, true)
            .ok()
            .filter(|l| !l.no_exec)
            .and_then(|l| fs::read_all(&l.host))
    };
    let img = match proc::load_elf(data, &argv, &envp, path, &read) {
        Ok(i) => i,
        Err(e) => {
            crate::kprintln!("[exec] {path}: {e}");
            return -ENOEXEC;
        }
    };
    // resolved before the process table is taken (the lookup reads it)
    let exe_behind = if loc.host.starts_with("/proc/") {
        crate::procfs::exe_file(&loc.host)
    } else {
        None
    };
    proc::end_siblings();
    // SAFETY: the kernel's own tables map everything the kernel needs while the old space goes away.
    unsafe { core::arch::asm!("mov cr3, {}", in(reg) crate::paging::kernel_pml4()) };
    // descriptors closed on exec leave after the process table is released (as in `sys_dup`)
    let closed: Vec<Fd> = with(|p| {
        p.g.auxv = img.auxv.clone();
        // RLIMIT_STACK as it stands now sets the stack's room for this program (OFFEN-PLAN 7.15)
        let stack_room = crate::rlimit::regel::stapel_raum(p.g.rlim.weich(crate::rlimit::STACK));
        p.g.space = Some(Arc::new(img.space.with_stack(img.stack_top, stack_room)));
        p.g.brk = proc::Brk {
            start: img.brk,
            end: img.brk,
            limit: img.brk_limit,
        };
        p.g.vm = crate::proc::Places {
            mmap_next: img.mmap_base,
            mmap_base: img.mmap_base,
            stack_top: img.stack_top,
            stack_room,
        };
        p.fs_base = 0;
        p.gs_base = 0;
        p.tls = [0; crate::arch::TLS_COUNT];
        p.segs = [0; 3];
        p.altstack = proc::AltStack::default();
        p.name = argv.first().cloned().unwrap_or_default();
        record_program(p, loc, exe_behind.clone());
        p.g.cmdline = argv.clone();
        let closed: Vec<Fd> =
            p.g.fds
                .iter_mut()
                .filter(|d| d.as_ref().is_some_and(|x| x.cloexec))
                .filter_map(Option::take)
                .collect();
        reset_at_exec(p);
        p.space().activate();
        closed
    })
    .unwrap_or_default();
    closed.iter().for_each(crate::reclock::closing);
    drop(closed);
    // this core works in the new address space from here on; the old one goes when no core uses it
    if let Some(sp) = with(|p| p.g.space.clone()).flatten() {
        crate::paging::mark::exec(sp);
    }
    crate::arch::set_tls(&[0; crate::arch::TLS_COUNT]);
    // SAFETY: a fresh program starts with null data segments and FS and GS base 0 (the selectors
    // first: loading %fs sets its base); writing these MSRs touches no memory.
    unsafe {
        crate::arch::load_user_segs(&[0; 3], &[0; crate::arch::TLS_COUNT]);
        crate::paging::wrmsr(0xC000_0100, 0);
        crate::paging::wrmsr(0xC000_0102, 0);
    }
    *f = proc::fresh_frame(img.entry, img.sp);
    // a parent waiting in vfork goes on now (the child no longer uses its memory)
    proc::vfork_exec(proc::current());
    0
}

/// The program a process runs after `execve`: the absolute path the process sees (readlink
/// /proc/self/exe – also inside a cell) and the file on the host. Started through `/proc/<pid>/exe`
/// (busybox and others start themselves as /proc/self/exe) it is the file behind that entry – for
/// the own process the one it ran so far, whose path stays; never the /proc path itself.
fn record_program(p: &mut Proc, loc: &Loc, behind: Option<String>) {
    if !loc.host.starts_with("/proc/") {
        p.g.exe = loc.view.clone();
        p.g.exe_host = loc.host.clone();
    } else if let Some(file) = behind.filter(|f| *f != p.g.exe_host) {
        p.g.exe = file.clone();
        p.g.exe_host = file;
    }
}

/// What `execve` resets, as Linux does: a caught signal goes back to its default action (its handler
/// lies in the old program – a new image jumping there ran into data or the middle of an instruction:
/// dpkg-deb and perl started by dpkg died with SIGILL/SIGSEGV at dpkg's handler address); an ignored
/// signal stays ignored, mask and pending signals stay. The address the kernel clears at the thread's end
/// (`set_tid_address`/`CLONE_CHILD_CLEARTID`) belonged to the old image as well.
fn reset_at_exec(p: &mut Proc) {
    for act in p.g.sigact.iter_mut() {
        if act.handler > 1 {
            *act = proc::SigAct::default();
        } else {
            act.flags = 0;
            act.restorer = 0;
            act.mask = 0;
        }
    }
    p.clear_tid = 0;
    // PR_SPEC_DISABLE_NOEXEC ends with the old program (ultar_cpu_schutz::spek)
    p.spek = p.spek.nach_exec();
    p.prctl = p.prctl.nach_exec();
}

fn sys_wait4(pid: i64, status: u64, opts: u64, usage: u64) -> Res {
    let Some((me, ns)) = with(|p| (p.tgid, p.link.ns().clone())) else {
        return Res::Val(-ECHILD);
    };
    // the caller names a child by the number of its own pid namespace
    let pid = if pid > 0 {
        match ns.global(pid as u64) {
            Some(g) => g as i64,
            None => return Res::Val(-ECHILD),
        }
    } else {
        pid
    };
    // (a child taken whose status could not be handed over would have ended for nobody)
    if status != 0 && !ready_for(&[(status, 4)], 4) {
        return Res::Val(-EFAULT);
    }
    let mut ps = proc::PROCS.lock();
    let mine = |c: &&alloc::boxed::Box<Proc>| {
        c.pid == c.tgid && c.ppid == me && (pid <= 0 || c.pid == pid as u64)
    };
    if !ps.iter().any(|c| mine(&c)) {
        return Res::Val(-ECHILD);
    }
    let ended = ps
        .iter()
        .enumerate()
        .filter(|(_, c)| mine(c))
        .find_map(|(i, c)| Some((i, c.ended()?)));
    if let Some((i, st)) = ended {
        let c = ps.remove(i);
        proc::took_child(&mut ps, &c);
        drop(ps);
        proc::trim_table();
        if status != 0 {
            put(status, &st.to_le_bytes());
        }
        if usage != 0 {
            // the child's own counters and what it took over from its waited-for children
            let mut all = c.g.acct.0;
            all.add(&c.g.acct.1);
            put(usage, &crate::prio::usage(&all, 0));
        }
        return Res::Val(ns.local(c.pid).unwrap_or(0) as i64);
    }
    drop(ps);
    if opts & 1 != 0 {
        return Res::Val(0);
    }
    Res::Block(Wait::Child(pid))
}

/// `setpgid(pid, pgid)`: the rules are in isolation::signals::set_group.
fn sys_setpgid(pid: i64, pgid: i64) -> i64 {
    let mut ps = proc::PROCS.lock();
    let me = proc::current();
    let Some(caller) = ps.iter().position(|p| p.pid == me) else {
        return -ESRCH;
    };
    signals::set_group(&mut ps, caller, pid, pgid)
}

/// `getpgid(pid)`: the group of a process the caller sees.
fn sys_getpgid(pid: i64) -> i64 {
    let ps = PROCS.lock();
    let me = proc::current();
    let Some(caller) = ps.iter().position(|p| p.pid == me) else {
        return -ESRCH;
    };
    signals::group_of(&ps, caller, pid)
}

/// `kill`: the targets are named in the caller's pid namespace; visibility, the pid 1 rule and the
/// `KILL_ANY` right are decided in isolation::signals.
fn sys_kill(pid: i64, sig: u64) -> i64 {
    let mut ps = proc::PROCS.lock();
    let me = proc::current();
    let Some(sender) = ps.iter().position(|p| p.pid == me) else {
        return -ESRCH;
    };
    let targets = match signals::kill_targets(&ps, sender, pid) {
        Ok(t) => t,
        Err(e) => return e,
    };
    let live = match signals::permitted(&ps, sender, &targets, sig, pid > 0) {
        Ok(t) => t,
        Err(e) => return e,
    };
    if sig == 0 {
        return 0;
    }
    for t in &live {
        crate::signal::send_locked(&mut ps, *t, 0, sig);
    }
    let me_dead = ps
        .iter()
        .find(|p| p.pid == me)
        .map(|p| matches!(p.state, State::Zombie(_) | State::Dead))
        .unwrap_or(false);
    drop(ps);
    // nothing on this stack is dropped once the process is gone
    drop((targets, live));
    if me_dead {
        proc::exit_thread(sig as i32, true);
    }
    0
}

/// `tkill(tid, sig)` (`tgid` = None) and `tgkill(tgid, tid, sig)`: signal one thread, same rules as `kill`.
fn sys_tgkill(tgid: Option<u64>, tid: u64, sig: u64) -> i64 {
    let mut ps = proc::PROCS.lock();
    let me = proc::current();
    let Some(sender) = ps.iter().position(|p| p.pid == me) else {
        return -ESRCH;
    };
    let ns = ps[sender].link.ns().clone();
    let Some(thread) = ns.global(tid) else {
        return -ESRCH;
    };
    let Some(group) = ps.iter().find(|p| p.pid == thread).map(|p| p.tgid) else {
        return -ESRCH;
    };
    if let Some(want) = tgid {
        if ns.global(want) != Some(group) {
            return -ESRCH;
        }
    }
    match signals::permitted(&ps, sender, &[group], sig, true) {
        Err(e) => e,
        Ok(t) if t.is_empty() || sig == 0 => 0,
        Ok(_) => {
            // tgkill reports a thread that cannot take the signal; tkill never did
            if !crate::signal::send_locked(&mut ps, group, thread, sig) && tgid.is_some() {
                return -ESRCH;
            }
            0
        }
    }
}

fn sys_sigaction(sig: u64, act: u64, old: u64) -> i64 {
    if sig == 0 || sig > 64 {
        return -EINVAL;
    }
    let cur = with(|p| p.g.sigact[sig as usize]).unwrap_or_default();
    if old != 0 {
        let mut b = vec![0u8; 32];
        b[0..8].copy_from_slice(&cur.handler.to_le_bytes());
        b[8..16].copy_from_slice(&cur.flags.to_le_bytes());
        b[16..24].copy_from_slice(&cur.restorer.to_le_bytes());
        b[24..32].copy_from_slice(&cur.mask.to_le_bytes());
        if !put(old, &b) {
            return -EFAULT;
        }
    }
    if act != 0 {
        if sig == 9 || sig == 19 {
            return -EINVAL;
        }
        let Some(b) = get(act, 32) else {
            return -EFAULT;
        };
        let r = |o: usize| crate::le::u64_at(&b, o);
        let (Some(handler), Some(flags), Some(restorer), Some(mask)) = (r(0), r(8), r(16), r(24))
        else {
            return -EFAULT;
        };
        let n = proc::SigAct {
            handler,
            flags,
            restorer,
            mask,
        };
        with(|p| p.g.sigact[sig as usize] = n);
    }
    0
}

fn sys_sigprocmask(how: u64, set: u64, old: u64) -> i64 {
    let cur = with(|p| p.sigmask).unwrap_or(0);
    if old != 0 && !put(old, &cur.to_le_bytes()) {
        return -EFAULT;
    }
    if set != 0 {
        let Some(b) = get(set, 8) else { return -EFAULT };
        let Some(m) = crate::le::u64_at(&b, 0) else {
            return -EFAULT;
        };
        let n = match how {
            0 => cur | m,
            1 => cur & !m,
            2 => m,
            _ => return -EINVAL,
        };
        with(|p| p.sigmask = n & !((1 << 8) | (1 << 18)));
    }
    0
}

fn sys_uname(buf: u64) -> i64 {
    let mut b = vec![0u8; 65 * 6];
    for (i, s) in [
        "Linux",
        "ultar",
        "6.8.0-ultar-kern",
        concat!("#1 Ultar-Kern ", ultar_brand::vendor!()),
        "x86_64",
        "(none)",
    ]
    .iter()
    .enumerate()
    {
        b[i * 65..i * 65 + s.len()].copy_from_slice(s.as_bytes());
    }
    if put(buf, &b) {
        0
    } else {
        -EFAULT
    }
}

fn sys_arch_prctl(code: u64, addr: u64) -> i64 {
    const SET_GS: u64 = 0x1001;
    const SET_FS: u64 = 0x1002;
    const GET_FS: u64 = 0x1003;
    const GET_GS: u64 = 0x1004;
    // FS base: the live MSR; GS base: KERNEL_GS_BASE holds the user's value while the kernel runs
    let msr = match code {
        SET_FS | GET_FS => 0xC000_0100,
        SET_GS | GET_GS => 0xC000_0102,
        _ => return -EINVAL,
    };
    if code == SET_FS || code == SET_GS {
        // a base outside the user half would let the program address the kernel
        if addr >= USER_TOP {
            return -EPERM;
        }
        // SAFETY: `addr` was checked to lie in the user half; the MSR only sets this thread's FS/GS base.
        unsafe { crate::paging::wrmsr(msr, addr) };
        with(|p| {
            if code == SET_FS {
                p.fs_base = addr
            } else {
                p.gs_base = addr
            }
        });
        return 0;
    }
    // SAFETY: reads this thread's FS/GS base MSR; no memory is touched.
    let v = unsafe { crate::paging::rdmsr(msr) };
    if put(addr, &v.to_le_bytes()) {
        0
    } else {
        -EFAULT
    }
}

/// `int 0x80` of a program: the 32-bit system call (i386 numbers: eax, then ebx …). Only what
/// Wine needs for 32-bit Windows code (kern-wine.md): `set_thread_area` (243) and
/// `get_thread_area` (244); every other number is `ENOSYS`. Pointers are 32 bit (ebx).
pub fn int80(f: &mut TrapFrame) {
    let r = match f.rax as u32 {
        243 => thread_area(f.rbx as u32 as u64, true),
        244 => thread_area(f.rbx as u32 as u64, false),
        _ => -ENOSYS,
    };
    f.rax = r as u64;
}

/// `set_thread_area` / `get_thread_area` on `struct user_desc` (16 bytes: entry_number, base_addr,
/// limit, flags) at `desc`. Entry -1 picks the first free TLS entry and writes its number back.
fn thread_area(desc: u64, set: bool) -> i64 {
    let Some(b) = get(desc, 16) else {
        return -EFAULT;
    };
    let word = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let (entry, base, limit, flags) = (word(0) as i32, word(4), word(8), word(12));
    let range = crate::arch::TLS_FIRST..crate::arch::TLS_FIRST + crate::arch::TLS_COUNT;
    let tls = with(|p| p.tls).unwrap_or_default();
    if !set {
        if entry < 0 || !range.contains(&(entry as usize)) {
            return -EINVAL;
        }
        let d = tls[entry as usize - crate::arch::TLS_FIRST];
        let base = ((d >> 16) & 0xff_ffff) | (((d >> 56) & 0xff) << 24);
        let limit = (d & 0xffff) | (((d >> 48) & 0xf) << 16);
        let typ = (d >> 40) & 0xf;
        let flags = ((d >> 54) & 1)
            | (((typ >> 2) & 3) << 1)
            | ((((typ >> 1) & 1) ^ 1) << 3)
            | (((d >> 55) & 1) << 4)
            | ((((d >> 47) & 1) ^ 1) << 5)
            | (((d >> 52) & 1) << 6);
        let mut out = [0u8; 16];
        out[0..4].copy_from_slice(&(entry as u32).to_le_bytes());
        out[4..8].copy_from_slice(&(base as u32).to_le_bytes());
        out[8..12].copy_from_slice(&(limit as u32).to_le_bytes());
        out[12..16].copy_from_slice(&(if d == 0 { 0x28 } else { flags as u32 }).to_le_bytes());
        return if put(desc, &out) { 0 } else { -EFAULT };
    }
    let index = if entry == -1 {
        match tls.iter().position(|d| *d == 0) {
            Some(i) => crate::arch::TLS_FIRST + i,
            None => return -ESRCH,
        }
    } else if entry >= 0 && range.contains(&(entry as usize)) {
        entry as usize
    } else {
        return -EINVAL;
    };
    let Some(d) = crate::arch::tls_descriptor(base, limit, flags) else {
        return -EINVAL;
    };
    if entry == -1 && !put(desc, &(index as u32).to_le_bytes()) {
        return -EFAULT;
    }
    let tls = with(|p| {
        p.tls[index - crate::arch::TLS_FIRST] = d;
        p.tls
    })
    .unwrap_or_default();
    // the entry takes effect at once on this core (the thread runs here); a selector of it loads only now
    crate::arch::set_tls(&tls);
    0
}

fn sys_sysinfo(buf: u64) -> i64 {
    let (total, _, _, _) = crate::mem::stats();
    let free = crate::mem::free_bytes();
    let mut b = vec![0u8; 112];
    b[0..8].copy_from_slice(&(crate::arch::uptime_ms() / 1000).to_le_bytes());
    b[32..40].copy_from_slice(&total.to_le_bytes());
    b[40..48].copy_from_slice(&free.to_le_bytes());
    b[80..82].copy_from_slice(&(PROCS.lock().len() as u16).to_le_bytes());
    b[104..108].copy_from_slice(&1u32.to_le_bytes());
    if put(buf, &b) {
        0
    } else {
        -EFAULT
    }
}

fn sys_sleep(req: u64, abs: bool) -> Res {
    let Some(b) = get(req, 16) else {
        return Res::Val(-EFAULT);
    };
    let ms = timespec_ms(&b);
    let until = crate::arch::uptime_ms().saturating_add(if abs {
        ms.saturating_sub(now_ns(1) / 1_000_000)
    } else {
        ms
    });
    Res::BlockWith(Wait::Sleep(until), 0)
}
