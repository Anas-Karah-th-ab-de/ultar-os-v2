//! Record locks: `fcntl` with `F_SETLK`, `F_SETLKW`, `F_GETLK` and their `F_OFD_` forms – advisory locks on a range of
//! a file, as on Linux. SQLite keeps two writers of one database apart with them, `dpkg` and `apt` two installations,
//! and `wineserver -w` waits on one for the end of Wine's server.
//!
//! A lock of `F_SETLK` belongs to the process: it ends with `F_UNLCK`, when the process closes *any* descriptor of the
//! file, and with the process; a child of `fork` has none of them, `execve` keeps them. A lock of `F_OFD_SETLK` belongs
//! to the open file description and goes with its last descriptor. Both lie on the file behind the descriptor, not on
//! a path (as in `flock.rs`), and stand in each other's way; with the locks of `flock` they have nothing to do.
//! Two processes that wait for each other are not looked for (no `EDEADLK`): a signal ends the wait.
//!
//! Before 25.12.2026 every request succeeded and nothing was kept: two processes could write one database at once,
//! and `wineserver -w` returned immediately – the wrapper of a Windows program took it for ended, and its cell went.

use crate::flock::{self, Answer, On};
use crate::kernspeed::Src;
use crate::proc::{Fd, FdKind};
use crate::syscall::{get, put, shown, with};
use crate::waitkey::Key;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;
use table::Same;

pub mod table;

const EBADF: i64 = 9;
const EAGAIN: i64 = 11;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;
const ENOLCK: i64 = 37;

const F_GETLK: u64 = 5;
const F_SETLKW: u64 = 7;
const F_OFD_GETLK: u64 = 36;
const F_OFD_SETLKW: u64 = 38;
const F_UNLCK: u16 = 2;
/// Size of `struct flock`: kind, whence, start (8), length (16), process (24).
const SIZE: usize = 32;

/// Upper bounds: all record locks, and those of one user – no app takes the table away from the rest.
const MAX_LOCKS: usize = 8192;
const MAX_USER: usize = 1024;

/// Who has a lock.
#[derive(Clone)]
enum By {
    /// A process, by its kernel-wide number.
    Process(u64),
    Description(flock::By),
}

impl Same for By {
    fn same(&self, other: &By) -> bool {
        match (self, other) {
            (By::Process(a), By::Process(b)) => a == b,
            (By::Description(a), By::Description(b)) => a.is(b),
            _ => false,
        }
    }
}

impl Same for On {
    fn same(&self, other: &On) -> bool {
        self.is(other)
    }
}

type Lock = table::Lock<On, By>;

static LOCKS: Mutex<Vec<Lock>> = Mutex::new(Vec::new());
/// Whether there may be a lock at all (a close asks for nothing else then).
static ANY: AtomicBool = AtomicBool::new(false);

/// The file behind a descriptor, and who asks.
struct Behind {
    on: On,
    description: flock::By,
    pos: u64,
    size: u64,
    /// `O_RDONLY` 0, `O_WRONLY` 1, `O_RDWR` 2
    access: u32,
    tgid: u64,
    user: u32,
}

/// `Ok(None)`: the descriptor is no file.
fn behind(fd: u64) -> Result<Option<Behind>, i64> {
    with(|p| {
        let (tgid, user) = (p.tgid, p.g.iso.cred.euid());
        let Some(d) = p.fd(fd) else { return Err(-EBADF) };
        let Some((on, description)) = flock::target_of(&d.kind) else { return Ok(None) };
        let (pos, size) = match &d.kind {
            FdKind::File { of, .. } => (of.pos(), of.len()),
            FdKind::Mem(m, at) => (at.pos.load(Ordering::SeqCst), m.size()),
            _ => (0, 0),
        };
        Ok(Some(Behind { on, description, pos, size, access: d.flags & 3, tgid, user }))
    })
    .unwrap_or(Err(-EBADF))
}

/// `fcntl(fd, cmd, arg)` with one of the six lock commands.
pub fn sys_lock(fd: u64, cmd: u64, arg: u64) -> Answer {
    ask(fd, cmd, arg).unwrap_or_else(Answer::Val)
}

fn ask(fd: u64, cmd: u64, arg: u64) -> Result<Answer, i64> {
    let file = behind(fd)?;
    let mut raw = get(arg, SIZE).filter(|r| r.len() == SIZE).ok_or(-EFAULT)?;
    let looks = matches!(cmd, F_GETLK | F_OFD_GETLK);
    let Some(file) = file else {
        // a pipe, a socket, a device: nothing is locked there, and nobody is in the way
        return if looks { answer(arg, &F_UNLCK.to_le_bytes()) } else { Ok(Answer::Val(0)) };
    };
    let word = |at: usize| u16::from_le_bytes([raw[at], raw[at + 1]]);
    let long = |at: usize| raw[at..at + 8].iter().rev().fold(0u64, |v, b| v << 8 | u64::from(*b)) as i64;
    let (kind, own) = (word(0), cmd >= F_OFD_GETLK);
    let (from, to) = table::range(word(2), long(8), long(16), file.pos, file.size)?;
    if kind > F_UNLCK || own && raw[24..28] != [0; 4] {
        return Err(-EINVAL);
    }
    let by = if own { By::Description(file.description) } else { By::Process(file.tgid) };
    let lock = Lock { on: file.on, by, user: file.user, shared: kind == 0, from, to };
    if looks {
        if kind == F_UNLCK {
            return Err(-EINVAL);
        }
        return match in_the_way(&lock) {
            None => answer(arg, &F_UNLCK.to_le_bytes()),
            Some((shared, from, to, pid)) => {
                raw[..4].copy_from_slice(&[u8::from(!shared), 0, 0, 0]);
                raw[8..16].copy_from_slice(&from.to_le_bytes());
                raw[16..24].copy_from_slice(&if to == table::END { 0 } else { to - from + 1 }.to_le_bytes());
                raw[24..28].copy_from_slice(&pid.to_le_bytes());
                answer(arg, &raw)
            }
        };
    }
    // to read together the file must be open for reading, to be alone for writing
    if kind == 0 && file.access == 1 || kind == 1 && file.access == 0 {
        return Err(-EBADF);
    }
    set(fd, lock, kind != F_UNLCK, matches!(cmd, F_SETLKW | F_OFD_SETLKW))
}

fn answer(arg: u64, bytes: &[u8]) -> Result<Answer, i64> {
    if put(arg, bytes) { Ok(Answer::Val(0)) } else { Err(-EFAULT) }
}

/// What stands in the way of `lock`: its kind, its bytes, and the number under which the caller sees its process (0:
/// not visible, -1: a description has it).
fn in_the_way(lock: &Lock) -> Option<(bool, u64, u64, i32)> {
    let (shared, from, to, by) = {
        let locks = LOCKS.lock();
        table::blocker(&locks, lock).map(|l| (l.shared, l.from, l.to, l.by.clone()))?
    };
    let pid = match by {
        By::Process(tgid) => with(|p| shown(p, tgid)).unwrap_or(0) as i32,
        By::Description(_) => -1,
    };
    Some((shared, from, to, pid))
}

/// Sets the lock, or takes these bytes back (`locks` false); `waits`: until nobody is in the way.
fn set(fd: u64, lock: Lock, locks: bool, waits: bool) -> Result<Answer, i64> {
    let (on, by) = (lock.on.clone(), lock.by.clone());
    // read before the look at the locks: one that goes right after it still ends the wait
    let seen = Key::FLOCK.seen();
    let mut all = LOCKS.lock();
    if locks {
        if table::blocker(&all, &lock).is_some() {
            return Ok(if waits { Answer::Wait(seen) } else { Answer::Val(-EAGAIN) });
        }
        let mine = all.iter().filter(|l| l.user == lock.user).count();
        if all.len() + 2 > MAX_LOCKS || lock.user != 0 && mine + 2 > MAX_USER {
            return Err(-ENOLCK);
        }
    }
    // (the table is shared by all processes: its room belongs to the kernel)
    if !crate::heap::kernel(|| crate::mem::try_reserve(&mut all, 2)) {
        return Err(-ENOLCK);
    }
    let opens = if locks { table::put(&mut all, lock) } else { table::cut(&mut all, &lock) };
    ANY.store(!all.is_empty(), Ordering::Release);
    drop(all);
    if opens {
        Key::FLOCK.changed(Src::Close);
    }
    // another thread closed the descriptor in between: its close did not find the lock
    if locks && matches!(by, By::Process(_)) && !behind(fd).is_ok_and(|b| b.is_some_and(|b| b.on.is(&on))) {
        release(|l| l.by.same(&by) && l.on.is(&on));
        return Err(-EBADF);
    }
    Ok(Answer::Val(0))
}

/// Takes every lock for which `goes` says so. No memory is asked for (a process may end for lack of it), and no file
/// goes with its lock while the table is held.
fn release(goes: impl Fn(&Lock) -> bool) {
    let mut any = false;
    loop {
        let gone = {
            let mut locks = LOCKS.lock();
            let gone = locks.iter().position(&goes).map(|i| locks.swap_remove(i));
            ANY.store(!locks.is_empty(), Ordering::Release);
            gone
        };
        if gone.is_none() {
            break;
        }
        any = true;
    }
    if any {
        Key::FLOCK.changed(Src::Close);
    }
}

/// The calling process closes the descriptor `fd`: its locks on that file go, also those set through another one.
pub fn closing(fd: &Fd) {
    if !ANY.load(Ordering::Acquire) {
        return;
    }
    let Some((on, _)) = flock::target_of(&fd.kind) else { return };
    let Some(me) = with(|p| p.tgid) else { return };
    release(|l| matches!(l.by, By::Process(t) if t == me) && l.on.is(&on));
}

/// The process `tgid` ended. (Called with the process table held: nothing here asks for it.)
pub fn process_gone(tgid: u64) {
    if ANY.load(Ordering::Acquire) {
        release(|l| matches!(l.by, By::Process(t) if t == tgid));
    }
}

/// The last descriptor of a description closed.
pub fn description_gone() {
    if ANY.load(Ordering::Acquire) {
        release(|l| matches!(&l.by, By::Description(d) if !d.there()));
    }
}
