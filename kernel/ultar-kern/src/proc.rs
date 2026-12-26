//! Prozesse des Ultar-Kerns: eigener Adressraum, ELF-Lader, Planer (zeitgesteuert, reihum),
//! Warten (Eingabe, Kindprozesse, Rohre, Schlaf) – Systemaufrufe in syscall.rs.
//!
//! Programme laufen in Ring 3. Systemaufrufe folgen den Linux-Nummern (x86_64), damit unveränderte statische
//! Linux-Programme – etwa `busybox` aus Ubuntu – auf dem Ultar-Kern laufen.

use crate::fs;
use crate::isolation::rights::Rights;
use crate::paging::{AddrSpace, USER_LOW, USER_LOW_END};
use crate::trap::{ultar_back, ultar_resume, TrapFrame};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

pub mod alarms;
pub mod between;
pub mod carried;
mod grave;
pub mod lend;
pub mod list;
pub mod load;
mod loader;
pub mod nap;
pub mod robust;

pub const KSTACK: usize = 128 * 1024;
/// Depth of the kernel stack (bytes from its top) beyond which [`run_one`] reports the thread: the
/// size the stack had before. A thread that got deeper wrote, with the old size, into the memory in
/// front of its stack – the top of another thread's stack, where that thread's saved registers lie.
const KSTACK_DEEP: usize = 32 * 1024;
/// How many deep kernel stacks were reported (the first few are named in the log).
static KSTACK_REPORTS: AtomicU64 = AtomicU64::new(0);
/// Highest possible top of a main stack; the real top of a program lies up to 16 GiB lower (ASLR).
pub const STACK_TOP: u64 = 0x7fff_ffff_f000;
pub const STACK_MAX: u64 = 8 << 20;
/// Lowest start of the mmap area; the real start lies up to 1 TiB higher (ASLR).
pub const MMAP_BASE: u64 = 0x7e00_0000_0000;
/// Lowest load address of a position-independent program; the real one lies up to 1 TiB higher (ASLR).
pub const PIE_BASE: u64 = 0x5555_5555_4000;

pub use crate::pipe::Pipe;
pub use grave::{bury, bury_all};
use grave::tell_parent;

/// Highest descriptor number + 1 of one process (the table is a vector indexed by number).
pub const MAX_FDS: usize = 65536;

pub enum FdKind {
    Console,
    Null,
    Zero,
    Random,
    /// `opts`: what the mount forbids through which it was opened – below a `noexec` one it may not be mapped executable
    /// `of`: the open file description (content and position), shared by `dup` and `fork` (ofile.rs). It knows
    /// where the file is now; the path of the `open` is not kept (after a rename it names something else)
    File { of: Arc<crate::ofile::OpenFile>, append: bool, write: bool, opts: crate::isolation::mount::Opts },
    /// A directory: its description (listing, position, base for *at calls), shared like a file's (ofile/dir.rs)
    Dir(Arc<crate::ofile::OpenDir>),
    PipeR(Arc<Pipe>),
    PipeW(Arc<Pipe>),
    /// Named pipe (fifo.rs)
    Fifo(Arc<crate::fifo::End>),
    Sock(Arc<crate::socket::Handle>),
    /// signalfd: Maske der gelesenen Signale
    SigFd(u64),
    /// verbundener Unix-Socket: liest aus rx, schreibt in tx
    UnixConn(Arc<Pipe>, Arc<Pipe>),
    /// Pseudo-terminal end (pty.rs): reads from rx, writes into tx through the line discipline
    Pty(Arc<Pipe>, Arc<Pipe>, Arc<crate::pty::End>),
    /// Unix-Socket ohne Verbindung (ungebunden oder lauschend)
    UnixSock(Arc<UnixSocket>),
    /// epoll: beobachtete (fd, Ereignisse, Daten)
    Epoll(Arc<Mutex<Vec<(i32, u32, u64)>>>),
    /// inotify: what it watches and what it has to tell (notify.rs)
    Inotify(Arc<crate::notify::Inotify>),
    /// eventfd: Zähler, Semaphor-Modus
    EventFd(Arc<Mutex<u64>>, bool),
    /// timerfd: (nächster Ablauf in ms seit Start, Intervall in ms; 0 = aus)
    TimerFd(Arc<Mutex<(u64, u64)>>),
    /// Bildspeicher /dev/fb0
    Fb(Arc<crate::eingabe::FbFd>),
    /// Eingabegerät /dev/input/eventN (Maus/Tastatur)
    Eingabe(Arc<crate::eingabe::EingabeFd>),
    /// Namespace handle (`/proc/<pid>/ns/*`), argument of `setns`
    Ns(crate::isolation::NsRef),
    /// Raw A/B partition `/dev/ultar/part/*` (rawpart.rs)
    RawPart(Arc<crate::rawpart::RawFd>),
    /// Anonymous memory object (`memfd_create`) or large file of a disk (bigfile.rs), and the position, shared by
    /// `dup` and `fork` like a file's (until 23.12.2026 every copy had its own: `(head -c 5; cat) < file` read from 0)
    Mem(Arc<crate::memfd::MemObj>, Arc<crate::ofile::MemFile>),
    /// Raw HCI node of a Bluetooth controller `/dev/ultar/hciN` (svcdev/hci.rs)
    Hci(Arc<crate::svcdev::hci::HciFd>),
    /// Tunnel interface `/dev/net/tun` (svcdev/tun.rs)
    Tun(Arc<crate::svcdev::tun::TunFd>),
    /// Virtual input devices `/dev/ultar/uinput` (svcdev/uinput.rs)
    Uinput(Arc<crate::svcdev::uinput::UinputFd>),
    /// GPU render node `/dev/dri/renderD128` (svcdev/dri.rs)
    Dri(Arc<crate::svcdev::dri::DriFd>),
    /// NPU node `/dev/accel/accel0` (svcdev/accel.rs)
    Accel(Arc<crate::svcdev::accel::AccelFd>),
    /// Sound streams `/dev/ultar/pcm` (svcdev/pcm.rs)
    Pcm(Arc<crate::svcdev::pcm::PcmFd>),
    /// Camera pictures `/dev/ultar/kamera` (svcdev/kamera.rs)
    Kamera(Arc<crate::svcdev::kamera::KameraFd>),
    /// Device handle `/dev/ultar/pci` of a driver process (svcdev/pci.rs)
    Pci(Arc<crate::svcdev::pci::PciFd>),
}

/// A Unix socket that is not connected (yet): its state, and the timeouts set on it – a connection it
/// makes takes them over, `accept` waits at most the first one.
pub struct UnixSocket {
    state: Mutex<UnixState>,
    /// `SO_RCVTIMEO` and `SO_SNDTIMEO` in milliseconds (0 = none).
    pub timeouts: [AtomicU64; 2],
    /// `SO_PASSCRED`: the connections made or accepted here have it too.
    pub pass_cred: core::sync::atomic::AtomicBool,
    /// Whoever connects comes in: `listen` was called, or it is one for datagrams, which is reached once it is bound.
    pub open: core::sync::atomic::AtomicBool,
    /// The address `bind` was given (`getsockname`); empty: none.
    pub name: Mutex<Vec<u8>>,
}

impl UnixSocket {
    /// A new one; `datagrams`: made with `SOCK_DGRAM`.
    pub fn new(datagrams: bool) -> UnixSocket {
        let no = core::sync::atomic::AtomicBool::new;
        UnixSocket { state: Mutex::new(UnixState::Unbound), timeouts: [AtomicU64::new(0), AtomicU64::new(0)], pass_cred: no(false), open: no(datagrams), name: Mutex::new(Vec::new()) }
    }
}

impl core::ops::Deref for UnixSocket {
    type Target = Mutex<UnixState>;
    fn deref(&self) -> &Mutex<UnixState> {
        &self.state
    }
}

pub enum UnixState {
    Unbound,
    /// Bound: the path of its node, and who connected and was not accepted yet (nobody can before it is `open`).
    Listening(String, alloc::collections::VecDeque<(Arc<Pipe>, Arc<Pipe>)>),
}

/// Connections still in the queue of a listener that goes away (closed, its process ended, or
/// `shutdown`) were never accepted: their ends close, so the connector reads end of file and its
/// writes fail with `EPIPE` instead of waiting for an answer that never comes.
impl Drop for UnixState {
    fn drop(&mut self) {
        if let UnixState::Listening(_, q) = self {
            for (r, w) in q.drain(..) {
                r.reader_gone();
                w.writers.fetch_sub(1, Ordering::SeqCst);
                r.changed(crate::kernspeed::Src::UnixListener);
                w.changed(crate::kernspeed::Src::UnixListener);
            }
        }
    }
}

/// Unix-Verbindung als Paar von Rohren; Zähler wie bei offenen Enden
pub fn unix_pair() -> (FdKind, FdKind) {
    let (a, b) = (Pipe::with_capacity(crate::pipe::UNIX_DEFAULT), Pipe::with_capacity(crate::pipe::UNIX_DEFAULT));
    for p in [&a, &b] {
        p.readers.store(1, Ordering::SeqCst);
        p.writers.store(1, Ordering::SeqCst);
    }
    (FdKind::UnixConn(a.clone(), b.clone()), FdKind::UnixConn(b, a))
}

/// A Unix socket pair that keeps message boundaries (`SOCK_DGRAM` 2 / `SOCK_SEQPACKET` 5): both
/// directions in packet mode, each write one message, each read one message.
pub fn unix_pair_packets(stype: u64) -> (FdKind, FdKind) {
    let (a, b) = (Pipe::packets(crate::pipe::UNIX_DEFAULT), Pipe::packets(crate::pipe::UNIX_DEFAULT));
    for p in [&a, &b] {
        p.readers.store(1, Ordering::SeqCst);
        p.writers.store(1, Ordering::SeqCst);
        p.sock_type.store(stype, Ordering::SeqCst);
    }
    (FdKind::UnixConn(a.clone(), b.clone()), FdKind::UnixConn(b, a))
}

impl FdKind {
    /// The pipe a `read` takes from.
    pub fn inflow(&self) -> Option<&Arc<Pipe>> {
        match self {
            FdKind::PipeR(p) | FdKind::UnixConn(p, _) | FdKind::Pty(p, _, _) => Some(p),
            FdKind::Fifo(e) => e.reads(),
            _ => None,
        }
    }

    /// The pipe a `write` fills.
    pub fn outflow(&self) -> Option<&Arc<Pipe>> {
        match self {
            FdKind::PipeW(p) | FdKind::UnixConn(_, p) | FdKind::Pty(_, p, _) => Some(p),
            FdKind::Fifo(e) => e.writes(),
            _ => None,
        }
    }
}

pub struct Fd {
    pub kind: FdKind,
    pub cloexec: bool,
    pub flags: u32,
}

impl Fd {
    pub fn dup(&self) -> Fd {
        let kind = match &self.kind {
            FdKind::Console => FdKind::Console,
            FdKind::Null => FdKind::Null,
            FdKind::Zero => FdKind::Zero,
            FdKind::Random => FdKind::Random,
            FdKind::File { of, append, write, opts } => FdKind::File { of: of.clone(), append: *append, write: *write, opts: *opts },
            FdKind::Dir(d) => FdKind::Dir(d.clone()),
            FdKind::PipeR(p) => {
                p.readers.fetch_add(1, Ordering::SeqCst);
                FdKind::PipeR(p.clone())
            }
            FdKind::PipeW(p) => {
                p.writers.fetch_add(1, Ordering::SeqCst);
                FdKind::PipeW(p.clone())
            }
            FdKind::Fifo(e) => FdKind::Fifo(e.clone()),
            FdKind::Sock(h) => FdKind::Sock(h.clone()),
            FdKind::SigFd(m) => FdKind::SigFd(*m),
            FdKind::UnixConn(r, w) => {
                r.readers.fetch_add(1, Ordering::SeqCst);
                w.writers.fetch_add(1, Ordering::SeqCst);
                FdKind::UnixConn(r.clone(), w.clone())
            }
            FdKind::Pty(r, w, e) => {
                r.readers.fetch_add(1, Ordering::SeqCst);
                w.writers.fetch_add(1, Ordering::SeqCst);
                FdKind::Pty(r.clone(), w.clone(), e.clone())
            }
            FdKind::UnixSock(s) => FdKind::UnixSock(s.clone()),
            FdKind::Epoll(e) => FdKind::Epoll(e.clone()),
            FdKind::Inotify(i) => FdKind::Inotify(i.clone()),
            FdKind::RawPart(r) => FdKind::RawPart(r.clone()),
            FdKind::EventFd(c, sem) => FdKind::EventFd(c.clone(), *sem),
            FdKind::TimerFd(t) => FdKind::TimerFd(t.clone()),
            FdKind::Fb(f) => FdKind::Fb(f.clone()),
            FdKind::Eingabe(e) => FdKind::Eingabe(e.clone()),
            FdKind::Ns(n) => FdKind::Ns(n.clone()),
            FdKind::Mem(m, d) => FdKind::Mem(m.clone(), d.clone()),
            FdKind::Hci(h) => FdKind::Hci(h.clone()),
            FdKind::Tun(t) => FdKind::Tun(t.clone()),
            FdKind::Pci(h) => FdKind::Pci(h.clone()),
            FdKind::Uinput(u) => FdKind::Uinput(u.clone()),
            FdKind::Dri(d) => FdKind::Dri(d.clone()),
            FdKind::Accel(d) => FdKind::Accel(d.clone()),
            FdKind::Pcm(p) => FdKind::Pcm(p.clone()),
            FdKind::Kamera(k) => FdKind::Kamera(k.clone()),
        };
        Fd { kind, cloexec: false, flags: self.flags }
    }
}

impl Drop for Fd {
    fn drop(&mut self) {
        match &self.kind {
            FdKind::PipeR(p) => {
                p.reader_gone();
                p.changed(crate::kernspeed::Src::Close);
            }
            FdKind::PipeW(p) => {
                p.writers.fetch_sub(1, Ordering::SeqCst);
                p.changed(crate::kernspeed::Src::Close);
            }
            FdKind::UnixConn(r, w) | FdKind::Pty(r, w, _) => {
                r.reader_gone();
                w.writers.fetch_sub(1, Ordering::SeqCst);
                r.changed(crate::kernspeed::Src::Close);
                w.changed(crate::kernspeed::Src::Close);
            }
            FdKind::UnixSock(s) => {
                if Arc::strong_count(s) == 1 {
                    crate::syscall::unix_unlisten(s);
                }
                crate::waitkey::Key::of(s).changed(crate::kernspeed::Src::Close);
            }
            // a thread of the same process may wait for the descriptor that closes: it looks again
            // (and finds the number closed), as with the pipes and sockets above
            FdKind::EventFd(..) | FdKind::TimerFd(_) | FdKind::Epoll(_) | FdKind::Inotify(_) => crate::waitkey::keys_of(&self.kind, 0, |k| k.changed(crate::kernspeed::Src::Close)),
            // a writer closes, or the last description of the path: what was written is stored
            // (the content is shared, so no older copy can be put back)
            FdKind::File { of, write, .. } if *write || of.last() => {
                if of.last() && !of.finish_spool() {
                    crate::kprintln!("[fs] a large file could not be finished on its disk (no room, or the file system refused)");
                }
                let _ = of.store();
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wait {
    Input,
    /// A child (its kernel-wide number; minus that of a group: one of the group; 0: any), and what of it
    /// (`signal::stop::WSTOPPED` …)
    Child(i64, u8),
    #[allow(dead_code)] // nothing uses it yet; kept, see docs/referenz/WARNUNGEN.md
    Pipe,
    Sleep(u64),
    Vfork(u64),
    /// Futex: worauf gewartet wird (`paging/cow.rs`), Frist in ms (0 = keine), Stand von [`futex_wakes`]
    /// vor dem Blick auf das Wort, und die Bits, von denen ein Weckruf eines nennen muss
    Futex(crate::paging::FutexKey, u64, u64, u32),
    /// A blocking read, write, accept or connect: until what it saw before it looked moves (`waitkey`)
    Net(crate::waitkey::Seen),
    /// sigsuspend/pause: bis ein Signal kommt
    Signal,
    /// poll/select/epoll_wait: what it saw before it looked (`waitkey`) and the deadline (0 = none)
    Poll(crate::waitkey::Seen, u64),
    /// Warten auf die Grafik: bis zur nächsten Zeitgeber-Unterbrechung (Stand von `apic::epoch`)
    Tick(u64),
    /// Above its group's `memory.high`: until this time (ms since start); its call is done (`brake`)
    Brake(u64),
}

impl Wait {
    /// Whether the thread makes its system call again when it goes on (else the call is done and has its result).
    pub fn again(self) -> bool {
        matches!(self, Wait::Input | Wait::Child(..) | Wait::Pipe | Wait::Net(_) | Wait::Poll(..) | Wait::Tick(_))
    }
}

/// Gemeinsam genutzter Zustand (Fäden einer Gruppe teilen ihn). Zugriff nur unter der Sperre `PROCS`.
pub struct Shared<T>(Arc<core::cell::UnsafeCell<T>>);
// SAFETY: a `Shared` lives only in a `Proc`, and every `Proc` lives in `PROCS`: whoever reaches the
// value holds that lock, so moving or sharing the handle between cores never gives two cores access.
unsafe impl<T> Send for Shared<T> {}
// SAFETY: as for `Send` – access goes through `PROCS` (one core at a time).
unsafe impl<T> Sync for Shared<T> {}
impl<T> Shared<T> {
    pub fn new(t: T) -> Shared<T> {
        Shared(Arc::new(core::cell::UnsafeCell::new(t)))
    }
    pub fn same(&self, o: &Shared<T>) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}
impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}
impl<T> core::ops::Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: the cell lives as long as the `Arc`; the caller holds `PROCS` (see `Shared`), so no
        // `&mut` from `deref_mut` of a sibling thread's handle exists at the same time.
        unsafe { &*self.0.get() }
    }
}
impl<T> core::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as for `deref`: under `PROCS` only one handle of the group is worked with at a
        // time, and `&mut self` of the `Proc` keeps this one from being borrowed twice.
        unsafe { &mut *self.0.get() }
    }
}

/// Alternate signal stack of a thread (`sigaltstack`): start, size, flags (`SS_AUTODISARM`); size 0 = none.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct AltStack {
    pub sp: u64,
    pub size: u64,
    pub flags: u32,
}

#[derive(Clone, Copy, Default)]
pub struct SigAct {
    pub handler: u64,
    pub flags: u64,
    pub restorer: u64,
    pub mask: u64,
}

/// The program break: where the heap of `brk` starts, where it ends now, how far it may grow.
#[derive(Clone, Copy)]
pub struct Brk {
    pub start: u64,
    pub end: u64,
    pub limit: u64,
}

/// Placement state of an address space: next free `mmap` address and top of the main stack.
#[derive(Clone, Copy)]
pub struct Places {
    pub mmap_next: u64,
    /// lowest address of the mmap area: where the search starts again once its upper end is reached
    pub mmap_base: u64,
    pub stack_top: u64,
    /// room the main stack may grow into below `stack_top`, set from `RLIMIT_STACK` at `execve`
    /// (`rlimit::regel::stapel_raum`; the first program: [`STACK_MAX`])
    pub stack_room: u64,
}

/// The program a process runs, as it was started.
#[derive(Clone)]
pub struct Program {
    /// Its path as the process itself sees it
    pub exe: String,
    /// Its path on the host
    pub exe_host: String,
    pub cmdline: Vec<String>,
    /// Hilfsvektor (auxv) wie beim Start auf den Stapel gelegt – für /proc/<pid>/auxv
    pub auxv: Vec<u8>,
}

/// Zustand einer Fadengruppe (= ein Linux-„Prozess“)
pub struct Group {
    /// Address space; shared (`Arc`) with a `vfork` child (`CLONE_VM|CLONE_VFORK`) until that child
    /// calls `execve` or ends.
    pub space: Option<Arc<AddrSpace>>,
    pub fds: Vec<Option<Fd>>,
    pub cwd: String,
    /// the program break (`brk`)
    pub brk: Brk,
    /// where the next `mmap` goes and where the main stack ends (drawn anew at every start, [`Layout`])
    pub vm: Places,
    pub umask: u32,
    pub prog: Program,
    pub sigact: [SigAct; 65],
    /// Isolation: mount namespace, root, pid namespace of children, rights (shared by the threads)
    pub iso: crate::isolation::Isolation,
    /// Resource group (see groups.rs) the threads of this process belong to
    pub res: u16,
    /// processor time and wake-ups of this group, and of its children that ended and were waited for
    pub acct: (crate::acct::Acct, crate::acct::Acct),
    /// Grenzen (`getrlimit`/`setrlimit`/`prlimit64`, rlimit.rs): vererbt über `fork`, bleiben über `execve`
    pub rlim: crate::rlimit::Grenzen,
    /// Session: the kernel-wide number of the process that called `setsid`
    pub sid: u64,
    /// Stopped by a signal (`signal/stop.rs`)
    pub stop: crate::signal::stop::Stop,
    /// What the `SIGCHLD` that waits for this process tells
    pub kid: Option<crate::signal::stop::Kid>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ready,
    Blocked(Wait),
    /// beendet, wartet auf wait4 des Elternprozesses
    Zombie(i32),
    /// Gruppenführer beendet, andere Fäden laufen noch
    Exiting,
    /// Faden beendet, wird entfernt
    Dead,
    /// läuft gerade auf Kern n
    Running(usize),
}

pub struct Proc {
    /// Faden-Kennung (tid)
    pub pid: u64,
    /// Gruppe (getpid)
    pub tgid: u64,
    pub ppid: u64,
    pub pgid: u64,
    pub name: String,
    pub state: State,
    pub frame: Box<TrapFrame>,
    pub kstack: crate::kstack::KStack,
    pub fs_base: u64,
    /// The thread's TLS entries (`set_thread_area` via `int 0x80`, GDT 12–14 while it runs; Wine's
    /// %fs for 32-bit Windows code)
    pub tls: [u64; crate::arch::TLS_COUNT],
    /// Its %ds, %es, %fs selectors (saved when it stops, loaded when it runs; 32-bit code needs them)
    pub segs: [u16; 3],
    /// GS base of the thread (`arch_prctl(ARCH_SET_GS)`; Wine keeps its thread block there)
    pub gs_base: u64,
    /// alternate signal stack (`sigaltstack`)
    pub altstack: AltStack,
    /// the processor exception the next fault signal reports: address (`si_addr`, `cr2`) and `si_code`
    pub fault: Option<(u64, i32)>,
    pub clear_tid: u64,
    /// where its list of held locks begins (`set_robust_list`, `proc/robust.rs`); 0: none
    pub robust: u64,
    pub sigmask: u64,
    pub pending: u64,
    /// Maske vor sigsuspend (wird nach dem Handler wiederhergestellt)
    pub sus_mask: Option<u64>,
    /// von einem anderen Kern beendet, während der Faden lief (Status)
    pub killed: Option<i32>,
    /// this thread alone ends at its next entry into the kernel (a sibling's `execve`)
    pub quit: bool,
    /// processor time, scheduling class and niceness of this thread
    pub tune: crate::prio::Tune,
    /// Kernstapel noch in Benutzung (erst danach freigeben)
    pub on_cpu: bool,
    /// the process ended and its files are still being closed ([`bury`]): not yet for its parent ([`Proc::ended`])
    pub closing: bool,
    /// Frist eines wiederholten poll/select/epoll_wait: (Aufrufstelle, Frist in ms)
    pub poll_dl: Option<(u64, u64)>,
    pub g: Shared<Group>,
    /// Membership in the pid namespace (numbers of this thread in its namespace and all ancestors)
    pub link: crate::isolation::pid::PidLink,
    /// This thread's count in its resource group (released when the thread is reaped)
    pub pids: crate::groups::PidCharge,
    /// Bytes a blocking `write` to a full pipe has delivered so far (the call continues later)
    pub io_done: u64,
    /// An `open` of a named pipe that waits for the other side, and what it saw (fifo.rs)
    pub opening: Option<(Arc<crate::fifo::End>, crate::waitkey::Seen)>,
    /// The keys a wait of this thread for several descriptors watches (`waitkey`): written by the
    /// thread before it blocks, read by the wake pass
    pub watch: Vec<u16>,
    /// When this thread blocked last (ms since start): a long wait is looked at again (`RECHECK_MS`)
    pub blocked_at: u64,
    /// The looks in a row of this one system call that found nothing (`recheck`), and whether the last
    /// thing that woke it was such a look; both end with the system call (`syscall_done`)
    pub looks: (u8, bool),
    /// It stands before the system call it waited in and makes it again: first that look, then a signal
    /// that came meanwhile (`signal::came_meanwhile`)
    pub again: bool,
    /// It stands before an entry into the kernel, for which it waits until its address space is its own ([`step_aside`])
    pub aside: bool,
    /// When this thread became ready to run (time stamp ticks; 0: it is not waiting for a
    /// processor): the time until a processor takes it is booked as its delay (`acct`,
    /// `/proc/<pid>/schedstat` field 2)
    pub ready_at: u64,
    /// `PR_SET_PDEATHSIG`: signal for this thread when its parent process ends (0 = none; a child
    /// starts without one)
    pub pdeathsig: u8,
    /// System call filter of this thread (`None`: unfiltered). Inherited by every child, kept by
    /// `execve`, only ever narrowed (`isolation/sysfilter.rs`); checked in [`on_syscall`].
    pub sysfilter: Option<alloc::sync::Arc<ultar_sysfilter::Filter>>,
    /// The argument rules of the profile `app` (`ultar_sysfilter::argumente`): switched on by a cell
    /// (`PR_ULTAR_SYSCALLS_ARGS`), inherited by every child, never cleared (`isolation/sysfilter.rs`).
    pub sysfilter_args: bool,
    /// Allocation failure injection for this thread's system calls (`zuteilfehler.rs`): set only by
    /// the kernel console command `zuteilfehler`, inherited by every child, never by a system call.
    pub zuteilfehler: bool,
    /// `PR_SET_SPECULATION_CTRL`: SSBD/STIBP für diesen Faden (`cpuschutz::spek_anwenden`); ein Kind
    /// erbt sie, `execve` nimmt nur `PR_SPEC_DISABLE_NOEXEC` zurück.
    pub spek: ultar_cpu_schutz::spek::Wahl,
    /// What the thread set with the `prctl` options of Linux (name, no_new_privs …); a child inherits it.
    pub prctl: ultar_sysfilter::prctl::Gemerkt,
}

impl Proc {
    /// The status of a process its parent can take: it ended, has left its kernel stack, and its files are closed.
    /// As on Linux a parent finds a lock its child held free, and a pipe it wrote to ended, once `wait` gave it the
    /// child (until 25.12.2026 only after some core had passed its scheduler).
    pub fn ended(&self) -> Option<i32> {
        match self.state {
            State::Zombie(status) if !self.on_cpu && !self.closing => Some(status),
            _ => None,
        }
    }

    // Infallible (K-07, kept on purpose): only `end_group` takes the space, and only once no thread of
    // the group runs or stands on its kernel stack any more; the callers act for the calling thread
    // (`with`, a trap of the thread itself), whose group is therefore alive.
    #[track_caller]
    pub fn space(&self) -> &AddrSpace {
        self.g.space.as_ref().unwrap()
    }
    #[track_caller]
    pub fn space_mut(&mut self) -> &AddrSpace {
        self.g.space.as_ref().unwrap()
    }
    /// Processor time this thread had: counted for the thread, its process, its owner and its group, whose
    /// place in line and whose `cpu.max` follow from it (`groups/share.rs`). The one place that books it.
    fn booked(&mut self, ran: u64, in_kernel: u64) {
        self.tune.run += ran;
        crate::acct::book(&mut self.g, ran, in_kernel);
        crate::groups::share::ran(self.g.res, self.tune.class(), ran);
    }
    pub fn fd(&mut self, n: u64) -> Option<&mut Fd> {
        // Deskriptoren sind `int`: obere Bits des Registers zählen nicht (glibc lässt sie stehen)
        self.g.fds.get_mut(n as u32 as usize)?.as_mut()
    }
    /// Whether the thread needs its address space for itself when it goes on (`paging/mark.rs`): it ends, gets a signal, or
    /// goes straight into the kernel. Else it was taken off its processor in user code and only goes on there.
    pub fn needs_turn(&self) -> bool {
        self.aside || self.again || self.quit || self.killed.is_some() || self.pending & !self.sigmask != 0
    }

    /// Whether the thread gets no processor now, though it may be ready: its process is stopped (`signal/stop.rs`), or its
    /// group is put to sleep or out of time (`groups/share.rs`).
    pub fn held(&self) -> bool {
        self.g.stop.on() || crate::groups::share::stands_still(self.g.res)
    }

    /// The thread may run again: ready, waiting for a processor from now on (`ready_at`).
    pub fn make_ready(&mut self) {
        self.state = State::Ready;
        self.ready_at = crate::arch::rdtsc();
    }

    /// The key of this process's table of descriptors (`waitkey`), shared by its threads: moved
    /// when a number gets a descriptor (`add_fd`, `dup2`/`dup3`). A poll-like wait that names a
    /// number nothing is open under watches it – a new descriptor in another process does not
    /// wake that wait.
    pub fn fd_table_key(&self) -> crate::waitkey::Key {
        crate::waitkey::Key::at::<Group>(&self.g)
    }

    /// Put `fd` at the lowest free number from `min` on. Errors: `-EMFILE` (24) beyond
    /// [`MAX_FDS`], `-ENOMEM` (12) if the table cannot grow.
    pub fn add_fd(&mut self, fd: Fd, min: usize) -> i64 {
        let grenze = (self.g.rlim.weich(crate::rlimit::NOFILE) as usize).min(MAX_FDS);
        let ns = self.g.iso.mnt.id();
        let fds = &mut self.g.fds;
        let mut i = min;
        loop {
            if i >= grenze {
                return -24;
            }
            if i >= fds.len() {
                if !crate::mem::try_reserve(fds, i + 1 - fds.len()) {
                    return -12;
                }
                fds.resize_with(i + 1, || None);
            }
            if fds[i].is_none() {
                crate::notify::given(&fd, ns);
                fds[i] = Some(fd);
                // (a wait of this process that names this number while nothing was open under it
                // looks again)
                self.fd_table_key().changed(crate::kernspeed::Src::FdNew);
                return i as i64;
            }
            i += 1;
        }
    }
}

/// The process table. Boxed on purpose: it grows and shrinks by thousands of entries ([`trim_table`]) and moves pointers
/// then, not processes; one run of memory for all of them would be megabytes long.
pub type Procs = Vec<Box<Proc>>;
pub static PROCS: Mutex<Procs> = Mutex::new(Vec::new());
/// Arbeitsverzeichnis der Kern-Konsole (`cd`); neue Programme starten dort. Leer = "/".
pub static SHELL_CWD: Mutex<String> = Mutex::new(String::new());
static NEXT_PID: AtomicU64 = AtomicU64::new(1);
static WINDOW_OK: AtomicBool = AtomicBool::new(true);
pub static INTERRUPT: AtomicBool = AtomicBool::new(false);
static LAST_INT: AtomicU64 = AtomicU64::new(0);

pub fn current() -> u64 {
    crate::percpu::me().current
}

/// Position of the calling thread in the process table `ps` (`PROCS` held). Every system call looks
/// itself up there, and a search through hundreds of entries cost microseconds per call (a page of
/// YouTube calls `clock_gettime` thousands of times a second; 3.8 µs each on G1, 16.12.2026): the
/// core remembers the last position, which is checked against the id and searched again only when
/// the table changed or another thread ran here.
pub fn my_index(ps: &[Box<Proc>]) -> Option<usize> {
    let me = current();
    let slot = &PROC_HINT[crate::percpu::id() % crate::arch::MAXCPU];
    let hint = slot.load(core::sync::atomic::Ordering::Relaxed);
    if ps.get(hint).is_some_and(|p| p.pid == me) {
        return Some(hint);
    }
    let i = ps.iter().position(|p| p.pid == me)?;
    slot.store(i, core::sync::atomic::Ordering::Relaxed);
    Some(i)
}

/// The per-core hints of [`my_index`].
static PROC_HINT: [core::sync::atomic::AtomicUsize; crate::arch::MAXCPU] =
    [const { core::sync::atomic::AtomicUsize::new(0) }; crate::arch::MAXCPU];

fn sched_ctx() -> *mut u64 {
    core::ptr::addr_of_mut!(crate::percpu::me().sched_ctx)
}

/// Prüfen, ob der Kern selbst im Fenster für fest gebundene Programme liegt (dann nur PIE-Programme)
pub fn check_window() {
    let rsp = crate::arch::stack_pointer();
    let code = check_window as *const () as usize as u64;
    let bad = |a: u64| (USER_LOW..USER_LOW_END).contains(&a);
    if bad(rsp) || bad(code) {
        WINDOW_OK.store(false, Ordering::Relaxed);
        crate::kprintln!("[proc] Kern liegt bei {code:#x} – fest gebundene Programme (ET_EXEC) abgeschaltet");
    }
}

// ------------------------------------------------------------------ Benutzerspeicher

pub fn read_user(sp: &AddrSpace, va: u64, len: usize) -> Option<Vec<u8>> {
    let mut out = crate::mem::try_with_capacity(len)?;
    let mut a = va;
    while out.len() < len {
        let pa = sp.translate(a)?;
        let n = (4096 - (a & 0xfff) as usize).min(len - out.len());
        // SAFETY: `translate` gave a present user page (U) of this address space; `n` stays inside that
        // page and RAM is identity-mapped. Only the core holding the space's mark changes it (mark.rs).
        out.extend_from_slice(unsafe { core::slice::from_raw_parts(pa as *const u8, n) });
        a += n as u64;
    }
    Some(out)
}

pub fn write_user(sp: &AddrSpace, va: u64, data: &[u8]) -> bool {
    let mut off = 0;
    while off < data.len() {
        let a = va + off as u64;
        // (a page shared since a `fork` is copied first, paging/cow.rs)
        let Some(pa) = sp.writable_page(a) else { return false };
        let n = (4096 - (a & 0xfff) as usize).min(data.len() - off);
        // SAFETY: as in `read_user`, and the page is writable for the program and mapped by nobody else;
        // a user page is never kernel data, so `data` (kernel memory) cannot overlap it.
        unsafe { core::ptr::copy_nonoverlapping(data[off..].as_ptr(), pa as *mut u8, n) };
        off += n;
    }
    true
}

pub fn read_cstr(sp: &AddrSpace, va: u64) -> Option<String> {
    read_cstr_max(sp, va, 4096).ok()
}

/// Why a string could not be read from user memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrError {
    /// A byte before the terminating NUL is not in a present user page (`EFAULT`).
    Fault,
    /// More than the allowed bytes before the NUL.
    TooLong,
}

/// The NUL-terminated string at `va`, at most `max` bytes before the NUL; one page at a time
/// (`translate` once per page, not per byte).
pub fn read_cstr_max(sp: &AddrSpace, va: u64, max: usize) -> Result<String, StrError> {
    let mut v = Vec::new();
    let mut a = va;
    loop {
        let pa = sp.translate(a).ok_or(StrError::Fault)?;
        let in_page = (0x1000 - (a & 0xfff)) as usize;
        // SAFETY: `in_page` bytes from `pa` lie in the one present user page `translate` gave
        // (identity-mapped, see `read_user`).
        let bytes = unsafe { core::slice::from_raw_parts(pa as *const u8, in_page) };
        match bytes.iter().position(|&b| b == 0) {
            Some(n) => {
                if v.len() + n > max {
                    return Err(StrError::TooLong);
                }
                v.extend_from_slice(&bytes[..n]);
                return Ok(String::from_utf8_lossy(&v).into_owned());
            }
            None => {
                if v.len() + in_page > max {
                    return Err(StrError::TooLong);
                }
                v.extend_from_slice(bytes);
                a += in_page as u64;
            }
        }
    }
}

pub fn read_u64(sp: &AddrSpace, va: u64) -> Option<u64> {
    read_user(sp, va, 8).and_then(|b| crate::le::u64_at(&b, 0))
}

/// Most bytes of an argument or environment vector (the start-up stack holds 200 KiB in all).
pub const MAX_ARG_BYTES: usize = 192 * 1024;
/// Most bytes of one argument or environment string (Linux `MAX_ARG_STRLEN`, 32 pages). Before HW-13
/// (21.12.2026) one string over 4096 bytes failed with `EFAULT`: `sh -c "<script of 5 KiB>"` did not run.
pub const MAX_ARG_STRLEN: usize = 128 * 1024;

pub fn read_strv(sp: &AddrSpace, mut va: u64) -> Option<Vec<String>> {
    let mut v = Vec::new();
    if va == 0 {
        return Some(v);
    }
    let mut bytes = 0;
    loop {
        let p = read_u64(sp, va)?;
        if p == 0 {
            return Some(v);
        }
        let s = match read_cstr_max(sp, p, MAX_ARG_STRLEN) {
            Ok(s) => s,
            Err(StrError::TooLong) => {
                crate::percpu::me().errno = 7; // E2BIG
                return None;
            }
            Err(StrError::Fault) => return None,
        };
        bytes += s.len() + 9;
        v.push(s);
        va += 8;
        // too long for the stack anyway: stop before the copy grows without need
        if v.len() > 4096 || bytes > MAX_ARG_BYTES {
            crate::percpu::me().errno = 7; // E2BIG
            return None;
        }
    }
}

/// Text of the error when a program cannot be loaded for lack of memory.
pub const NO_MEMORY: &str = "kein Speicher";

fn copy_to(sp: &mut AddrSpace, va: u64, data: &[u8], writable: bool, exec: bool) -> Result<(), &'static str> {
    let mut off = 0usize;
    let mut a = va;
    let end = va + data.len() as u64;
    while a < end || (off == 0 && data.is_empty()) {
        let page = a & !0xfff;
        let pa = sp.map(page, writable, exec).ok_or(NO_MEMORY)?;
        let n = ((page + 4096).min(end) - a) as usize;
        // SAFETY: `va` lies in a user window (checked by the callers); `map` gave the frame for `page`
        // (identity-mapped); `a - page
        // + n <= 4096` keeps the copy inside it, and `data` is kernel memory, never this user page.
        unsafe { core::ptr::copy_nonoverlapping(data[off..].as_ptr(), (pa + (a - page)) as *mut u8, n) };
        off += n;
        a += n as u64;
        if data.is_empty() {
            break;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ ELF

pub struct Image {
    pub auxv: Vec<u8>,
    pub space: AddrSpace,
    pub entry: u64,
    pub sp: u64,
    pub brk: u64,
    pub brk_limit: u64,
    /// top of the main stack and start of the mmap area of this program ([`Layout`])
    pub stack_top: u64,
    pub mmap_base: u64,
}

/// Address-space layout randomisation (ASLR, SECURITY-AUDIT V-01): every program start draws new
/// places for the program (PIE), the dynamic loader, the main stack, the mmap area and the break.
/// An attacker who finds a memory bug can no longer jump to known addresses; each process differs.
/// Entropy as Linux x86-64 (`mmap_rnd_bits` 28, stack 22 bits of pages, break 13 bits of pages); the
/// loader gets 24 bits in its own band. The bands do not overlap, so no draw can make two meet:
///
/// | what | band |
/// |---|---|
/// | program (PIE) | `0x5555_5555_4000` + up to 1 TiB |
/// | mmap area (grows upwards, skips what is taken) | `0x7e00_0000_0000` + up to 1 TiB |
/// | dynamic loader | `0x7fe0_0000_0000` + up to 64 GiB |
/// | main stack (top) | `0x7fff_ffff_f000` − up to 16 GiB |
///
/// Programs bound to fixed addresses (`ET_EXEC`, the low windows of Wine) keep their addresses, as on Linux.
pub struct Layout {
    pub pie: u64,
    pub interp: u64,
    pub stack_top: u64,
    pub mmap: u64,
    pub brk_off: u64,
}

/// Lowest load address of the dynamic loader.
pub const INTERP_LOW: u64 = 0x7fe0_0000_0000;

impl Layout {
    /// A random page offset below `1 << (bits + 12)`.
    fn pages(bits: u32) -> u64 {
        (crate::syscall::random_u64() & ((1u64 << bits) - 1)) << 12
    }

    pub fn draw() -> Layout {
        Layout {
            pie: PIE_BASE + Self::pages(28),
            interp: INTERP_LOW + Self::pages(24),
            stack_top: STACK_TOP - Self::pages(22),
            mmap: MMAP_BASE + Self::pages(28),
            brk_off: Self::pages(13),
        }
    }
}

// Fields of an ELF header or program header: every caller checked the record's length first (64 bytes
// of header, `phent` >= 56 per program header); a field past the end would read as 0 (no panic, K-07).
fn u16le(b: &[u8], o: usize) -> u64 {
    crate::le::u16_at(b, o).map_or(0, u64::from)
}
fn u32le(b: &[u8], o: usize) -> u64 {
    crate::le::u32_at(b, o).map_or(0, u64::from)
}
fn u64le(b: &[u8], o: usize) -> u64 {
    crate::le::u64_at(b, o).unwrap_or(0)
}

/// Where the program header table of `data` lies: (offset, entry size, number of entries), if it
/// lies whole inside the file. The numbers come from the file: their sum must not wrap.
fn ph_table(data: &[u8]) -> Option<(usize, usize, usize)> {
    let phoff = usize::try_from(u64le(data, 32)).ok()?;
    let phent = u16le(data, 54) as usize;
    let phnum = u16le(data, 56) as usize;
    let end = phoff.checked_add(phent.checked_mul(phnum)?)?;
    (data.len() >= 64 && phent >= 56 && end <= data.len()).then_some((phoff, phent, phnum))
}

/// The bytes `off..off + len` of `data`, if the file holds them (the numbers come from the file).
fn file_part(data: &[u8], off: u64, len: u64) -> Option<&[u8]> {
    let off = usize::try_from(off).ok()?;
    data.get(off..off.checked_add(usize::try_from(len).ok()?)?)
}

/// Segmente eines ELF an `base` laden; liefert (Ende, Programmkopf-Adresse)
fn load_segments(sp: &mut AddrSpace, data: &[u8], base: u64) -> Result<(u64, u64), &'static str> {
    let (phoff, phent, phnum) = ph_table(data).ok_or(ELF_BAD)?;
    let mut top = 0u64;
    let mut phdr = 0u64;
    for p in data[phoff..].chunks_exact(phent).take(phnum) {
        let pt = u32le(p, 0);
        if pt == 6 {
            phdr = base.wrapping_add(u64le(p, 16));
        }
        if pt != 1 {
            continue;
        }
        let flags = u32le(p, 4);
        let va = base.wrapping_add(u64le(p, 16));
        let memsz = u64le(p, 40);
        // the file's part of the segment (offset and size from the file: lies whole inside it)
        let file = file_part(data, u64le(p, 8), u64le(p, 32)).ok_or(ELF_BAD)?;
        let (off, filesz) = (u64le(p, 8), file.len());
        if base == 0 && sp.low_window(va, va.saturating_add(memsz)).is_none() {
            return Err(OUTSIDE_USER);
        }
        // addresses and sizes come from the file: a relocatable program must stay in the upper user
        // area (below it lies the kernel's identity map, which a user page would replace in this
        // address space), and a segment the user half cannot hold is refused
        let wrapped = base.checked_add(u64le(p, 16)) != Some(va);
        let outside = wrapped || memsz > 1 << 34 || va.checked_add(memsz).is_none_or(|e| e > STACK_TOP) || base != 0 && va < 0x1000_0000_0000;
        // more file bytes than the segment holds would be copied past its end (Linux: ENOEXEC)
        if outside || filesz as u64 > memsz {
            return Err(ELF_BAD);
        }
        let (w, x) = (flags & 2 != 0, flags & 1 != 0);
        copy_to(sp, va, file, w, x)?;
        let mut a = (va + filesz as u64 + 4095) & !4095;
        while a < va + memsz {
            sp.map(a, w, x).ok_or(NO_MEMORY)?;
            a += 4096;
        }
        if phdr == 0 && off == 0 {
            phdr = va + phoff as u64;
        }
        top = top.max(va + memsz);
    }
    if top == 0 {
        return Err("keine ladbaren Abschnitte");
    }
    Ok((top, phdr))
}

/// Das Programm ist kein gültiges ELF (Tabelle oder Abschnitt außerhalb der Datei, Größen passen nicht).
const ELF_BAD: &str = "ELF beschädigt";

/// Ein Programmteil oder sein Eintrittspunkt liegt außerhalb des Benutzerfensters.
const OUTSIDE_USER: &str = "Programmadresse außerhalb des Benutzerfensters";

/// How far the break of a program bound to fixed addresses may grow from `brk`: inside the window its segments
/// lie in, and inside the first one alone – what lies above it stays free for `MAP_32BIT`.
fn fixed_brk_limit(sp: &AddrSpace, brk: u64) -> u64 {
    match sp.low_window(brk, brk) {
        Some(w) if brk > USER_LOW_END => w.1.min(brk + (256 << 20)),
        _ => USER_LOW_END,
    }
}

/// ELF64-Programm laden (statisch: ET_EXEC im Fenster 4 MB–256 MB oder PIE; dynamisch: mit ld.so aus dem
/// Dateibaum) und Stapel mit argv, envp, auxv anlegen
///
/// `read`: reads a file by the path the program names (the dynamic loader); the caller resolves it in the
/// view of the process that will run the program.
pub fn load_elf(data: &[u8], argv: &[String], envp: &[String], path: &str, read: &dyn Fn(&str) -> Option<Arc<Vec<u8>>>) -> Result<Image, &'static str> {
    if data.len() < 64 || &data[0..4] != b"\x7fELF" || data[4] != 2 || data[5] != 1 || u16le(data, 18) != 62 {
        return Err("kein x86_64-ELF-Programm");
    }
    let typ = u16le(data, 16);
    let lay = Layout::draw();
    let stack_top = lay.stack_top;
    let (phoff, phent, phnum) = ph_table(data).ok_or(ELF_BAD)?;
    let interp = data[phoff..].chunks_exact(phent).take(phnum).find(|p| u32le(p, 0) == 3);
    let interp = interp.map(|p| loader::name(data, u64le(p, 8), u64le(p, 32)));
    let base = match typ {
        2 => {
            if !WINDOW_OK.load(Ordering::Relaxed) {
                return Err("fest gebundenes Programm nicht möglich (Kern im Fenster)");
            }
            0
        }
        3 => lay.pie,
        _ => return Err("ELF-Typ nicht unterstützt"),
    };
    // bound to an address that only a view of its own has (`paging/sicht.rs`): it gets one
    let mut parts = data[phoff..].chunks_exact(phent).take(phnum).filter(|p| u32le(p, 0) == 1);
    let own_view = typ == 2 && parts.any(|p| crate::paging::only_own_view(u64le(p, 16), u64le(p, 16).saturating_add(u64le(p, 40))));
    let mut sp = AddrSpace::new(own_view).ok_or(NO_MEMORY)?;
    let (top, phdr) = load_segments(&mut sp, data, base)?;
    let mut auxv: Vec<u8> = Vec::new();
    let prog_entry = base.checked_add(u64le(data, 24)).ok_or(OUTSIDE_USER)?;
    let (entry, interp_base) = match interp {
        Some(ip) => {
            let idata = read(&ip).ok_or("Programmlader (ld.so) nicht gefunden")?;
            if idata.len() < 64 || &idata[0..4] != b"\x7fELF" || u16le(&idata, 16) != 3 {
                return Err("Programmlader ist kein ELF");
            }
            load_segments(&mut sp, &idata, lay.interp)?;
            (lay.interp.checked_add(u64le(&idata, 24)).ok_or(OUTSIDE_USER)?, lay.interp)
        }
        None => (prog_entry, 0),
    };
    // an entry point outside the user half: the first return to the program would raise #GP in the kernel
    if entry >= crate::syscall::USER_TOP {
        return Err(OUTSIDE_USER);
    }
    // the break of a relocated program starts at a random distance above it (as Linux' `arch_randomize_brk`)
    let brk = ((top + 4095) & !4095) + if base == 0 { 0 } else { lay.brk_off };
    let brk_limit = if base == 0 { fixed_brk_limit(&sp, brk) } else { brk + (1 << 30) };

    // Stapel: 256 KB sofort, Rest wächst bei Bedarf
    let mut a = stack_top - 256 * 1024;
    while a < stack_top {
        sp.map(a, true, false).ok_or(NO_MEMORY)?;
        a += 4096;
    }
    let total: usize = argv.iter().chain(envp.iter()).map(|s| s.len() + 1).sum::<usize>() + path.len() + 64;
    let mut strs: Vec<u8> = crate::mem::try_with_capacity(total).ok_or(NO_MEMORY)?;
    let mut put = |s: &[u8]| -> u64 {
        let o = strs.len() as u64;
        strs.extend_from_slice(s);
        strs.push(0);
        o
    };
    let argo: Vec<u64> = argv.iter().map(|s| put(s.as_bytes())).collect();
    let envo: Vec<u64> = envp.iter().map(|s| put(s.as_bytes())).collect();
    let execfn = put(path.as_bytes());
    let plat = put(b"x86_64");
    let rnd = strs.len() as u64;
    let r = crate::syscall::random_u64().to_le_bytes();
    let r2 = crate::syscall::random_u64().to_le_bytes();
    strs.extend_from_slice(&r);
    strs.extend_from_slice(&r2);
    let sbase = (stack_top - 16 - strs.len() as u64) & !15;
    let mut words: Vec<u64> = vec![argv.len() as u64];
    words.extend(argo.iter().map(|o| sbase + o));
    words.push(0);
    words.extend(envo.iter().map(|o| sbase + o));
    words.push(0);
    for (k, v) in [
        (3u64, phdr),
        (4, phent as u64),
        (5, phnum as u64),
        (6, 4096),
        (7, interp_base),
        (8, 0),
        (9, prog_entry),
        (11, 0),
        (12, 0),
        (13, 0),
        (14, 0),
        (16, 0x178bfbff),
        (17, 100),
        (23, 0),
        (25, sbase + rnd),
        (31, sbase + execfn),
        (15, sbase + plat),
        (51, 4096),
        (0, 0),
    ] {
        words.push(k);
        words.push(v);
        auxv.extend_from_slice(&k.to_le_bytes());
        auxv.extend_from_slice(&v.to_le_bytes());
    }
    let start = (sbase - words.len() as u64 * 8) & !15;
    let mut wb = Vec::with_capacity(words.len() * 8);
    for w in &words {
        wb.extend_from_slice(&w.to_le_bytes());
    }
    if stack_top - start > 200 * 1024 {
        return Err("Argumente zu groß");
    }
    copy_to(&mut sp, start, &wb, true, false)?;
    copy_to(&mut sp, sbase, &strs, true, false)?;
    Ok(Image { auxv, space: sp, entry, sp: start, brk, brk_limit, stack_top, mmap_base: lay.mmap })
}

pub fn fresh_frame(entry: u64, sp: u64) -> TrapFrame {
    let mut f = TrapFrame::zeroed();
    f.fx[0] = 0x7f;
    f.fx[1] = 0x03;
    f.fx[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
    f.rip = entry;
    f.rsp = sp;
    f.cs = crate::arch::UCODE;
    f.ss = crate::arch::UDATA;
    f.rflags = 0x202;
    f
}

fn console_fds() -> Vec<Option<Fd>> {
    (0..3).map(|_| Some(Fd { kind: FdKind::Console, cloexec: false, flags: 2 })).collect()
}

/// Programm aus dem Dateibaum starten (Vordergrund der Kern-Konsole)
pub fn spawn(path: &str, argv: Vec<String>, envp: Vec<String>) -> Result<u64, String> {
    spawn_as(path, argv, envp, None, crate::groups::SESSION, Rights::ALL)
}

/// Dienst im Hintergrund starten (z. B. Entwickler-Zugang ultar-sshd): läuft neben Konsole und Oberfläche weiter;
/// `run_all` wartet nicht auf ihn und seine Nachkommen. `rights`: what it may do (the developer access
/// gets `Rights::DEVELOPER`, not every right).
///
/// `ids`: the id window of the rights over other users (`cred::IdWindow`); `None`: all ids.
#[cfg(feature = "ferntest")]
pub fn spawn_hintergrund(path: &str, argv: Vec<String>, envp: Vec<String>, rights: Rights, ids: Option<(u32, u32)>) -> Result<u64, String> {
    spawn_hintergrund_als(path, argv, envp, rights, ids, 0)
}

/// [`spawn_hintergrund`] as user and group `uid` (no supplementary groups) instead of root: the
/// developer access's listener runs as the owner of its folder (850, SECURITY-AUDIT V-15, SA-5).
pub fn spawn_hintergrund_als(path: &str, argv: Vec<String>, envp: Vec<String>, rights: Rights, ids: Option<(u32, u32)>, uid: u32) -> Result<u64, String> {
    let made = crate::heap::scope(crate::groups::SYSTEM, || spawn_in(path, argv, envp, Some(new_pid()), crate::groups::SYSTEM, rights));
    let mut p = made?;
    if uid != 0 {
        p.g.iso.cred.uid = [uid; 3];
        p.g.iso.cred.gid = [uid; 3];
    }
    if let Some((lo, hi)) = ids {
        p.g.iso.ids = Some(crate::cred::IdWindow::new(lo, hi, p.g.iso.cred));
    }
    let pid = p.pid;
    PROCS.lock().push(p);
    crate::heap::kernel(|| HINTERGRUND.lock().push(pid));
    Ok(pid)
}

/// A driver process in the background, started by the kernel console (`treiberprozess`, for kernels
/// that run without init): the one right `DEVICE_HANDLE` and the device window `window`, as init
/// gives a service with `geraete` (docs/archiv/integration/pci-griff.md).
///
/// `input`: also `INPUT_INJECT`, for a driver whose devices are keyboards and mice (the USB
/// controller's driver hands them over through `/dev/ultar/uinput`, docs/archiv/integration/usb-treiber.md).
pub fn spawn_treiber(path: &str, argv: Vec<String>, envp: Vec<String>, window: crate::svcdev::pci::DeviceWindow, input: bool) -> Result<u64, String> {
    let rights = if input { Rights::INPUT_DRIVER } else { Rights::DEVICE_HANDLE };
    let made = crate::heap::scope(crate::groups::SYSTEM, || spawn_in(path, argv, envp, Some(new_pid()), crate::groups::SYSTEM, rights));
    let mut p = made?;
    p.g.iso.devices = Some(window);
    p.g.iso.netz_aus = true; // as `netz = "aus"` in the service files of the drivers
    let pid = p.pid;
    PROCS.lock().push(p);
    crate::heap::kernel(|| HINTERGRUND.lock().push(pid));
    Ok(pid)
}

/// [`spawn_treiber`] for a driver program the kernel carries in its own image (`data`, a static
/// program: nothing is read from a disk - it is the driver of one, `proc/carried.rs`).
pub fn spawn_treiber_image(data: &[u8], name: &str, argv: Vec<String>, window: crate::svcdev::pci::DeviceWindow) -> Result<u64, String> {
    let made = crate::heap::scope(crate::groups::SYSTEM, || spawn_data(data, name, argv, Vec::new(), Some(new_pid()), crate::groups::SYSTEM, Rights::DEVICE_HANDLE));
    let mut p = made?;
    p.g.iso.devices = Some(window);
    p.g.iso.netz_aus = true; // as `netz = "aus"` in the service files of the drivers
    let pid = p.pid;
    PROCS.lock().push(p);
    crate::heap::kernel(|| HINTERGRUND.lock().push(pid));
    Ok(pid)
}

/// Gruppen-Kennungen der Hintergrund-Dienste (Wurzeln; Nachkommen zählen mit)
static HINTERGRUND: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn ist_hintergrund(ps: &[Box<Proc>], p: &Proc, bg: &[u64]) -> bool {
    if bg.is_empty() {
        return false;
    }
    let (mut t, mut pp) = (p.tgid, p.ppid);
    for _ in 0..64 {
        if bg.contains(&t) {
            return true;
        }
        if pp == 0 {
            return false;
        }
        match ps.iter().find(|q| q.pid == pp) {
            Some(q) => {
                t = q.tgid;
                pp = q.ppid;
            }
            None => return false,
        }
    }
    false
}

/// läuft noch etwas im Vordergrund (nicht Hintergrund-Dienst, nicht beendet)?
fn vordergrund_aktiv() -> bool {
    let ps = PROCS.lock();
    let bg = HINTERGRUND.lock();
    ps.iter().any(|p| !matches!(p.state, State::Dead | State::Zombie(_)) && !ist_hintergrund(&ps, p, &bg))
}

/// Whether process `pid` (a thread group) still runs.
pub fn laeuft(pid: u64) -> bool {
    PROCS.lock().iter().any(|p| p.pid == pid && !matches!(p.state, State::Dead | State::Zombie(_)))
}

fn hat_hintergrund() -> bool {
    !HINTERGRUND.lock().is_empty()
}

/// Watches over the devices once per turn of core 0's scheduler, whether the core has other work or not (a
/// program that computes on core 0 kept a device in a fault storm running until the core was idle again): the
/// IOMMU's faults, driver processes that hang. Cheap when there is nothing; never under a lock.
fn waechter() {
    if crate::percpu::id() == 0 {
        crate::iommu::idle();
        crate::svcdev::pci::watch();
    }
}

/// Hintergrund-Dienste ein Stück weiterlaufen lassen (Leerlauf ohne Vordergrund, `start::leerlauf`)
pub fn hintergrund_schritt() {
    if !hat_hintergrund() || PROCS.lock().is_empty() {
        return;
    }
    list::reap_orphans();
    waechter();
    for _ in 0..8 {
        if run_one() != Some(true) {
            break;
        }
    }
    crate::arch::kernel_cr3();
}

/// nur den Vordergrund beenden (Strg+C doppelt): Hintergrund-Dienste laufen weiter
fn kill_vordergrund() {
    crate::arch::kernel_cr3();
    let mut ps = PROCS.lock();
    let bg = HINTERGRUND.lock().clone();
    let groups: Vec<u64> = ps.iter().filter(|p| p.pid == p.tgid && !ist_hintergrund(&ps, p, &bg)).map(|p| p.tgid).collect();
    for g in groups {
        end_group(&mut ps, g, 9);
    }
}

/// When the service manager was started (ms since the start of the kernel; 0: not yet).
static INIT_SINCE: AtomicU64 = AtomicU64::new(0);

/// See [`INIT_SINCE`].
pub fn init_since() -> u64 {
    INIT_SINCE.load(Ordering::Relaxed)
}

/// Programm als PID 1 starten (ultar-init), wenn sonst nichts läuft (Hintergrund-Dienste ausgenommen)
pub fn spawn_init(path: &str, argv: Vec<String>, envp: Vec<String>) -> Result<u64, String> {
    if vordergrund_aktiv() || PROCS.lock().iter().any(|p| p.pid == 1) {
        return Err(String::from("es laufen noch Prozesse"));
    }
    // not every right: what its services keep and what it needs itself (SECURITY-AUDIT K-11)
    let pid = spawn_as(path, argv, envp, Some(1), crate::groups::SYSTEM, Rights::INIT)?;
    INIT_SINCE.store(crate::arch::uptime_ms().max(1), Ordering::Relaxed);
    Ok(pid)
}

/// Start a program from the kernel itself in resource group `res`: programs of the kernel console
/// and the self test belong to `session`, `ultar-init` and background services to `system`.
/// Everything the new process needs is charged to that group. `rights`: what it may do.
fn spawn_as(path: &str, argv: Vec<String>, envp: Vec<String>, want: Option<u64>, res: u16, rights: Rights) -> Result<u64, String> {
    let made = crate::heap::scope(res, || spawn_in(path, argv, envp, want, res, rights));
    let p = made?;
    let pid = p.pid;
    PROCS.lock().push(p);
    Ok(pid)
}

fn spawn_in(path: &str, argv: Vec<String>, envp: Vec<String>, want: Option<u64>, res: u16, rights: Rights) -> Result<Box<Proc>, String> {
    let data = fs::read_all(path).ok_or_else(|| alloc::format!("{path}: nicht gefunden"))?;
    spawn_data(&data, path, argv, envp, want, res, rights)
}

/// [`spawn_in`] for a program whose file content is `data` (`path` is only its name).
fn spawn_data(data: &[u8], path: &str, argv: Vec<String>, envp: Vec<String>, want: Option<u64>, res: u16, rights: Rights) -> Result<Box<Proc>, String> {
    let img = load_elf(data, &argv, &envp, path, &|p| fs::read_all(p)).map_err(|e| alloc::format!("{path}: {e}"))?;
    let kstack = crate::kstack::KStack::new(KSTACK).ok_or_else(|| alloc::format!("{path}: {NO_MEMORY}"))?;
    let pids = crate::groups::PidCharge::new(res).ok_or_else(|| alloc::format!("{path}: zu viele Prozesse"))?;
    let pid = want.unwrap_or_else(|| NEXT_PID.fetch_add(1, Ordering::Relaxed));
    let g = Group {
        space: Some(Arc::new(img.space.with_stack(img.stack_top, STACK_MAX))),
        fds: console_fds(),
        cwd: shell_cwd(),
        brk: Brk { start: img.brk, end: img.brk, limit: img.brk_limit },
        vm: Places { mmap_next: img.mmap_base, mmap_base: img.mmap_base, stack_top: img.stack_top, stack_room: STACK_MAX },
        umask: 0o22,
        prog: Program { exe: String::from(path), exe_host: String::from(path), cmdline: argv.clone(), auxv: img.auxv.clone() },
        acct: Default::default(),
        sigact: [SigAct::default(); 65],
        iso: crate::isolation::Isolation { rights, ..crate::isolation::Isolation::host() },
        res,
        rlim: Default::default(),
        sid: pid,
        stop: Default::default(),
        kid: None,
    };
    let p = Proc {
        pid,
        tgid: pid,
        ppid: 0,
        pgid: pid,
        name: argv.first().cloned().unwrap_or_default(),
        state: State::Ready,
        frame: Box::new(fresh_frame(img.entry, img.sp)),
        kstack,
        fs_base: 0,
        tls: [0; crate::arch::TLS_COUNT],
        segs: [0; 3],
        gs_base: 0,
        altstack: AltStack::default(),
        fault: None,
        clear_tid: 0, robust: 0,
        sigmask: 0,
        pending: 0,
        sus_mask: None,
        killed: None,
        quit: false,
        tune: Default::default(),
        on_cpu: false, closing: false,
        poll_dl: None,
        g: Shared::new(g),
        link: crate::isolation::pid::PidLink::new(crate::isolation::pid::PidNs::initial(), pid),
        pids,
        io_done: 0,
        watch: Vec::new(),
        blocked_at: 0, looks: (0, false), again: false, aside: false, opening: None,
        ready_at: crate::arch::rdtsc(),
        pdeathsig: 0,
        sysfilter: None, sysfilter_args: false, zuteilfehler: false,
        spek: Default::default(),
        prctl: Default::default(),
    };
    Ok(Box::new(p))
}

/// The working directory a process the kernel starts gets: the shell's, else `/`.
fn shell_cwd() -> String {
    let c = SHELL_CWD.lock().clone();
    if c.is_empty() { String::from("/") } else { c }
}

pub fn new_pid() -> u64 {
    loop {
        let p = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        if p > 1 {
            return p;
        }
    }
}

// ------------------------------------------------------------------ Planer

const R_SWITCH: u64 = 1;

fn kstack_top(p: &Proc) -> u64 {
    // 64 Byte: der XSAVE-Bereich eines Programmrahmens liegt dann ausgerichtet (trap.rs)
    (p.kstack.as_ptr() as u64 + p.kstack.len() as u64) & !63
}

static PICKS: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(0) }; crate::arch::MAXCPU];

/// Einen bereiten Faden auf diesem Kern laufen lassen. None: es gibt keine Prozesse; Some(false): nichts bereit.
/// Threads of one group run on several cores at once; inside the kernel only one of them works at
/// a time (the address space's mark, `paging/mark.rs`).
fn run_one() -> Option<bool> {
    bury();
    carried::watch();
    crate::oom::watch();
    crate::groups::freeze::look();
    let cpu = crate::percpu::id();
    nap::look();
    let fp = {
        let mut ps = PROCS.lock();
        if ps.is_empty() {
            return None;
        }
        pass(&mut ps);
        // what runs on other cores in which address space: a `vfork` child (CLONE_VM) is a group of
        // its own inside its parent's address space and runs instead of the parent's threads,
        // never beside them (it stands on the parent's stack)
        let space_of = |p: &Proc| p.g.space.as_ref().map(|s| Arc::as_ptr(s) as usize).unwrap_or(0);
        let mut busy: [(u64, usize); crate::arch::MAXCPU] = [(0, 0); crate::arch::MAXCPU];
        let mut busy_n = 0;
        // (the same pass tells the order of the groups who wants a processor now, groups/share.rs)
        let look = crate::groups::share::look();
        for p in ps.iter() {
            if let State::Running(c) = p.state {
                if c != cpu && busy_n < busy.len() {
                    busy[busy_n] = (p.tgid, space_of(p));
                    busy_n += 1;
                }
            }
            let waits = p.state == State::Ready;
            if (waits || matches!(p.state, State::Running(_))) && !p.held() {
                crate::groups::share::present(p.g.res, p.tune.class(), waits, look);
            }
        }
        crate::groups::share::arrive(look);
        let busy = &busy[..busy_n];
        let is_busy = |p: &Proc| {
            let sp = space_of(p);
            busy.iter().any(|b| b.0 != p.tgid && sp != 0 && b.1 == sp)
        };
        // the first ready thread of each class (`prio::ahead`); every 16th pick takes the one that had no
        // processor for the longest time, whatever its class and group, so nobody waits for ever
        let fair = PICKS[cpu].fetch_add(1, Ordering::Relaxed).is_multiple_of(16);
        let mut first: [Option<usize>; 3] = [None; 3];
        for i in 0..ps.len() {
            if ps[i].state != State::Ready || ps[i].on_cpu || is_busy(&ps[i]) {
                continue;
            }
            // (a thread that is held runs only to end)
            let held = ps[i].killed.is_none() && ps[i].held();
            // (a thread whose sibling works in the kernel on another core is passed: `nap`)
            if !held && !nap::blocked(&ps[i]) {
                let class = if fair { 0 } else { ps[i].tune.class() as usize };
                if first[class].is_none_or(|f| crate::prio::ahead(&ps[i], &ps[f], class, look)) {
                    first[class] = Some(i);
                }
            }
        }
        // taking the address space's mark: from here on this core must give it back. Only threads
        // behind a mark that a sibling holds inside the kernel on another core: a few short looks
        // without the process lock (the sibling needs it to finish its call), then this core sleeps.
        let take = |i: &usize| {
            let Some(sp) = ps[*i].g.space.as_ref() else { return true };
            // (a thread that only goes on in user code does not have to have it)
            let with = crate::paging::mark::try_take(sp);
            if !with && !ps[*i].needs_turn() {
                crate::paging::mark::join(sp);
                return true;
            }
            with
        };
        let Some(i) = first.iter().flatten().copied().find(take) else {
            let raced = first.iter().any(|c| c.is_some());
            drop(ps);
            return Some(nap::vain(raced));
        };
        ps[i].tune.turn = crate::prio::turn();
        if let Some(st) = ps[i].killed {
            let t = ps[i].tgid;
            end_group(&mut ps, t, st);
            crate::paging::mark::clear();
            return Some(true);
        }
        if ps[i].g.space.is_none() || ps[i].quit {
            // Gruppe bereits beendet (Adressraum freigegeben) – Faden nicht mehr fortsetzen
            ps[i].state = if ps[i].quit && ps[i].pid == ps[i].tgid { State::Exiting } else { State::Dead };
            crate::paging::mark::clear();
            return Some(true);
        }
        // offene Signale vor dem Fortsetzen zustellen
        let p = &mut ps[i];
        let mut fr = (*p.frame).clone();
        let aside = core::mem::take(&mut p.aside);
        // (the pages its signal frame needs are its group's)
        match if p.again { Ok(false) } else { crate::heap::scope(p.g.res, || crate::signal::deliver(p, &mut fr)) } {
            Ok(_) if p.g.stop.on() => {
                // it stands still instead (`signal/stop.rs`)
                p.aside = aside;
                let t = p.tgid;
                crate::signal::stop::settle(&mut ps, t);
                crate::paging::mark::clear();
                return Some(true);
            }
            Ok(handler) => {
                *p.frame = fr;
                // straight into the kernel again: nobody gets in between
                if p.again || aside && !handler {
                    crate::paging::mark::first();
                }
            }
            Err(sig) => {
                let t = p.tgid;
                end_group(&mut ps, t, sig);
                crate::paging::mark::clear();
                return Some(true);
            }
        }
        let p = &mut ps[i];
        let top = kstack_top(p);
        let fp = (top - core::mem::size_of::<TrapFrame>() as u64) & !63;
        p.state = State::Running(cpu);
        p.on_cpu = true;
        // (a call that blocked never came back to `on_syscall`)
        lend::note_call(u64::MAX);
        // SAFETY: `fp` lies 64-aligned inside the thread's own kernel stack (below `kstack_top`), which
        // no one uses while it is not running (`on_cpu` was false); the MSRs exist on x86_64.
        unsafe {
            core::ptr::write(fp as *mut TrapFrame, (*p.frame).clone());
            core::arch::asm!("cli");
            crate::percpu::me().kstack_top = top;
            crate::arch::set_kernel_stack(top);
            // TLS entries into this core's GDT, then the selectors (loading %fs sets its base), then
            // the FS base itself (a 64-bit thread's arch_prctl value; a 32-bit one's equals its entry)
            crate::arch::set_tls(&p.tls);
            crate::arch::load_user_segs(&p.segs, &p.tls);
            crate::paging::wrmsr(0xC000_0100, p.fs_base);
            // the user's GS base waits in KERNEL_GS_BASE until `swapgs` on the way out
            crate::paging::wrmsr(0xC000_0102, p.gs_base);
        }
        // Spectre v2 zwischen Programmen: RSB füllen, IBPB bei anderer uid oder anderen Rechten
        crate::cpuschutz::wechsel(p.tgid, p.g.iso.cred.euid(), p.g.iso.rights.bits());
        crate::cpuschutz::spek_anwenden(&p.spek);
        p.space().activate();
        crate::percpu::me().current = p.pid;
        crate::heap::set_context(p.g.res);
        p.g.acct.0.runs += 1;
        // the time it waited for a processor since it became ready
        let now = crate::arch::rdtsc();
        if p.ready_at != 0 {
            p.g.acct.0.delay += now.saturating_sub(core::mem::replace(&mut p.ready_at, 0));
        }
        crate::acct::on();
        nap::picked(&ps, i);
        fp
    };
    // SAFETY: `fp` holds a complete frame on the thread's kernel stack (written above, interrupts off);
    // `sched_ctx` is this core's own slot, where `ultar_back` finds the scheduler stack again.
    let _ = unsafe { ultar_resume(fp as *mut TrapFrame, sched_ctx()) };
    crate::arch::kernel_cr3();
    crate::paging::hide_guard();
    let (ran, in_kernel) = crate::acct::off();
    crate::paging::mark::clear();
    let me = core::mem::replace(&mut crate::percpu::me().current, 0);
    crate::heap::set_context(crate::groups::ROOT);
    crate::heap::clear_refused();
    crate::percpu::me().zuteilfehler = 0;
    let mut deep = None;
    {
        let mut ps = PROCS.lock();
        let mut ended = None;
        let mut left = false;
        let mut stops = None;
        if let Some(p) = ps.iter_mut().find(|p| p.pid == me) {
            p.on_cpu = false;
            stops = p.g.stop.on().then_some(p.tgid);
            // a leader that ended itself has left its stack: now its parent can take it
            left = p.pid == p.tgid && p.ended().is_some();
            p.booked(ran, in_kernel);
            if p.state == State::Running(cpu) {
                p.make_ready();
            }
            if p.quit && !matches!(p.state, State::Zombie(_) | State::Dead | State::Exiting) {
                p.state = if p.pid == p.tgid { State::Exiting } else { State::Dead };
            }
            // its group was ended from elsewhere while this thread was leaving the processor
            if !matches!(p.state, State::Zombie(_) | State::Dead) {
                ended = p.killed.map(|st| (p.tgid, st));
            }
            // the stack is zero until used: a mark below the old size tells how deep this thread got
            let mark = p.kstack.len().saturating_sub(KSTACK_DEEP);
            if mark >= 256 && p.kstack[mark - 256..mark].iter().any(|b| *b != 0) {
                p.kstack[mark - 256..mark].fill(0);
                // no allocation under the process lock: the name goes into a fixed buffer
                let mut name = [0u8; 48];
                let n = p.name.len().min(name.len());
                name[..n].copy_from_slice(&p.name.as_bytes()[..n]);
                deep = Some((p.pid, name, n, p.kstack[..64].iter().any(|b| *b != 0)));
            }
        }
        if let Some((tgid, st)) = ended {
            end_group(&mut ps, tgid, st);
        }
        if left {
            tell_parent(&mut ps, me);
        }
        if let Some(tgid) = stops {
            crate::signal::stop::settle(&mut ps, tgid);
        }
    }
    if let Some(over) = crate::apic::sched_stack_deep() {
        if KSTACK_REPORTS.fetch_add(1, Ordering::Relaxed) < 8 {
            crate::kprintln!("[smp] scheduler stack of core {cpu} deeper than 32 KiB{}", if over { " – OVERFLOW" } else { "" });
        }
    }
    if let Some((pid, name, n, over)) = deep {
        if KSTACK_REPORTS.fetch_add(1, Ordering::Relaxed) < 8 {
            let name = alloc::string::String::from_utf8_lossy(&name[..n]);
            crate::kprintln!("[proc] {name} (pid {pid}): kernel stack deeper than {} KiB{}", KSTACK_DEEP / 1024, if over { " – OVERFLOW" } else { "" });
        }
    }
    crate::arch::sti();
    Some(true)
}

/// Alle Prozesse laufen lassen, bis keiner mehr lebt (Vordergrund der Kern-Konsole). Strg+C: SIGINT, zweimal: beenden.
/// Whether `run_all` runs: programs in the foreground own the terminal. While only background
/// services run (console idle, `hintergrund_schritt`, or on another core), what is typed belongs to
/// the kernel console – their timer ticks must not move it into the terminal's buffer.
static VORDERGRUND_LAEUFT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// See [`VORDERGRUND_LAEUFT`].
pub fn vordergrund_laeuft() -> bool {
    VORDERGRUND_LAEUFT.load(Ordering::Relaxed)
}

/// PID 1 ended (`end_group`) while [`run_all`] ran the session: without it no service is watched, started or
/// stopped, so the rest of the session ends too and the caller starts a new one (`start::sitzung`).
static INIT_WEG: AtomicBool = AtomicBool::new(false);
/// When core 0 last turned its loop (ms since start), and how long it may stay away from it in a program.
static TURN: AtomicU64 = AtomicU64::new(0);
const TURN_MS: u64 = 500;

pub fn run_all() {
    INTERRUPT.store(false, Ordering::Relaxed);
    INIT_WEG.store(false, Ordering::Relaxed);
    VORDERGRUND_LAEUFT.store(true, Ordering::Relaxed);
    between::run(true);
    let mut gemeldet = false;
    loop {
        TURN.store(crate::arch::uptime_ms(), Ordering::Relaxed);
        list::reap_orphans();
        let ran = match run_one() {
            None => break,
            Some(r) => r,
        };
        // nur noch Hintergrund-Dienste übrig: zurück (sie laufen in `start::leerlauf` weiter)
        if hat_hintergrund() && !vordergrund_aktiv() {
            break;
        }
        if INIT_WEG.load(Ordering::Relaxed) {
            // again at every turn: a thread on another core ends only at its next entry
            if !gemeldet && vordergrund_aktiv() {
                gemeldet = true;
                crate::kprintln!("{}", crate::msg::SESSION_INIT_GONE);
            }
            kill_vordergrund();
        }
        crate::syscall::poll_input();
        crate::socket::poll();
        between::done();
        crate::ferntest::tick();
        crate::selftest::tick();
        waechter();
        crate::start::entwickler_nachsehen();
        if INTERRUPT.swap(false, Ordering::Relaxed) {
            crate::kprintln!("^C");
            let now = crate::arch::uptime_ms();
            if now.saturating_sub(LAST_INT.swap(now, Ordering::Relaxed)) < 1000 {
                if hat_hintergrund() { kill_vordergrund() } else { kill_all() }
            } else {
                crate::signal::interrupt_all();
            }
        }
        if !ran {
            idle();
        }
    }
    between::run(false);
    VORDERGRUND_LAEUFT.store(false, Ordering::Relaxed);
    crate::arch::kernel_cr3();
}

/// Nothing to run on this core: sleep until the next interrupt – soon if threads wait for the GPU.
/// With interrupts from the GPU the waiting threads are woken by those, not by the timer.
fn idle() {
    trim_pending();
    if crate::percpu::id() == 0 {
        // an NPU without jobs for a while is powered down (cheap check while it is off)
        crate::drivers::intel_npu::run::idle_tick();
    }
    crate::devices::idle();
    let pictures = crate::percpu::id() != 0 && crate::drivers::gen_xhci::dl3::pictures_move();
    // a thread waits for the GPU or the NPU and no interrupt of it will come: the fast timer wakes it
    // (and the core stays in C1); with interrupts the cores sleep deep, so the NPU gets its full clock
    let short = pictures
        || crate::svcdev::accel::waiting() && !crate::drivers::intel_npu::irq::working()
        || crate::svcdev::dri::waiting() && !crate::drivers::intel_display::gt_irq::working();
    if short {
        crate::apic::fast_timer(true);
    }
    // the pictures of a USB dock's screens are the work of a core with nothing else to do (no
    // interrupt in between: its handlers want the same locks; `hlt` below lets them in again)
    crate::arch::cli();
    crate::drivers::gen_xhci::dl3::mirror(true);
    crate::irqwait::replay();
    // core 0 is held up by a program's long call: keyboards, pointers and the network are this core's work
    between::instead();
    crate::apic::set_idle(true);
    nap::halt(short);
    crate::apic::set_idle(false);
}

/// Planer der weiteren Kerne
pub fn ap_loop() -> ! {
    loop {
        crate::testfehler::reihum();
        match run_one() {
            Some(true) => {}
            _ => idle(),
        }
    }
}

/// When the last wake pass ran (ns since start) and the socket generation it saw.
static LAST_WAKE: AtomicU64 = AtomicU64::new(0);
static LAST_WAKE_GEN: AtomicU64 = AtomicU64::new(u64::MAX);
/// Counts the wake-ups that came from a device (a GPU or NPU interrupt), and the count the last
/// wake pass saw: the pass runs at once for those instead of at its usual pace.
static DEVICE_WAKES: AtomicU64 = AtomicU64::new(0);
static LAST_WAKE_DEV: AtomicU64 = AtomicU64::new(u64::MAX);

/// A device finished something threads wait for: wakes them now (`apic::wake_waiters`) and lets
/// the next wake pass run without its pacing.
pub fn device_wake() {
    DEVICE_WAKES.fetch_add(1, Ordering::Relaxed);
    crate::apic::wake_waiters();
}

/// Who may go on does ([`wake`]), due interval timers send `SIGALRM` (`alarm`, `setitimer`), and who leads a session whose
/// terminal hung up hears of it.
fn pass(ps: &mut Procs) {
    load::look(ps);
    wake(ps);
    crate::itimer::fire(ps);
    crate::signal::stop::terminals(ps);
}

/// Shortest time between two wake passes when no event came in between: every core's scheduler
/// calls `wake` on every timer tick and IPI, 16 cores made that thousands of passes a second, all
/// under the process lock.
const WAKE_EVERY_NS: u64 = 1_000_000;

fn wake(ps: &mut [Box<Proc>]) {
    let now = crate::arch::uptime_ns();
    let gen = crate::waitkey::any();
    // a device finished a job (GPU, NPU): its waiters go on now, not at the next paced pass
    let dev = DEVICE_WAKES.load(Ordering::Relaxed);
    let quiet = gen == LAST_WAKE_GEN.load(Ordering::Relaxed) && dev == LAST_WAKE_DEV.load(Ordering::Relaxed);
    if quiet && now.saturating_sub(LAST_WAKE.load(Ordering::Relaxed)) < WAKE_EVERY_NS {
        return;
    }
    LAST_WAKE.store(now, Ordering::Relaxed);
    LAST_WAKE_GEN.store(gen, Ordering::Relaxed);
    LAST_WAKE_DEV.store(dev, Ordering::Relaxed);
    nap::pass();
    let t0 = crate::arch::rdtsc();
    crate::paging::reclaim_guards();
    let t1 = crate::arch::rdtsc();
    wake_inner(ps);
    let t2 = crate::arch::rdtsc();
    crate::kernspeed::wake_time(t2.wrapping_sub(t0));
    crate::kernspeed::wake_part(0, t1.wrapping_sub(t0));
}

fn wake_inner(ps: &mut [Box<Proc>]) {
    let now = crate::arch::uptime_ms();
    let input = crate::syscall::input_ready();
    let kids = list::Kids::of(ps);
    for i in 0..ps.len() {
        if let State::Blocked(w) = ps[i].state {
            let over = ps[i].killed.is_none() && child_wait_over(ps, &kids, ps[i].tgid, w);
            let p = &mut ps[i];
            // killed while it was still running on another core (`end_group` only marks it then): whatever
            // it waits for, it goes on so that the scheduler ends it – a pause() would hold it forever
            if p.killed.is_some() {
                p.make_ready();
                continue;
            }
            let go = match w {
                Wait::Input => input,
                Wait::Sleep(t) | Wait::Brake(t) => now >= t,
                Wait::Pipe => true,
                Wait::Futex(_, t, ..) => {
                    if t != 0 && now >= t {
                        p.frame.rax = (-110i64) as u64;
                        true
                    } else {
                        false
                    }
                }
                Wait::Signal => {
                    if p.pending & !p.sigmask != 0 {
                        p.frame.rax = (-4i64) as u64;
                        true
                    } else {
                        false
                    }
                }
                Wait::Net(s) => net_wakes(p, s, now),
                Wait::Poll(g, t) => poll_wakes(p, g, t, now, input),
                Wait::Child(..) | Wait::Vfork(_) => over,
                Wait::Tick(e) => crate::apic::epoch() != e,
            };
            if go {
                crate::kernspeed::woke(match w {
                    Wait::Poll(..) => 0,
                    Wait::Net(_) => 1,
                    Wait::Futex(..) => 2,
                    Wait::Sleep(_) => 3,
                    Wait::Child(..) | Wait::Vfork(_) => 4,
                    _ => 5,
                });
                p.make_ready();
            }
        }
    }
}

/// Whether the wait `w` of a thread of process `me` for a child is over (any other wait: no).
fn child_wait_over(ps: &[Box<Proc>], kids: &list::Kids, me: u64, w: Wait) -> bool {
    let lives = |c: u64| ps.iter().any(|p| p.pid == c && p.pid == p.tgid && !matches!(p.state, State::Zombie(_)));
    match w {
        Wait::Child(pid, what) => kids.over(ps, me, pid, what),
        Wait::Vfork(c) => vfork_done(c, lives(c)),
        _ => false,
    }
}

/// `vfork` children whose parent waits: (child, parent, released by `execve`). The parent resumes when
/// its child called `execve` or ended, as on Linux – not only at the end of a long-running child.
static VFORK: Mutex<Vec<(u64, u64, bool)>> = Mutex::new(Vec::new());

/// A `vfork` child was created; its parent is about to wait for it.
pub fn vfork_started(child: u64, parent: u64) {
    crate::heap::kernel(|| VFORK.lock().push((child, parent, false)));
}

/// The calling process completed `execve`: a parent waiting in `vfork` may go on.
pub fn vfork_exec(me: u64) {
    if let Some(e) = VFORK.lock().iter_mut().find(|e| e.0 == me) {
        e.2 = true;
    }
}

/// Thread group `tgid` ended: as a waiting parent it needs no entry any more (as a child, the parent
/// sees it gone and drops the entry when it resumes).
fn vfork_parent_gone(tgid: u64) {
    VFORK.lock().retain(|e| e.1 != tgid);
}

/// Whether the parent waiting for `vfork` child `c` may go on (the child called `execve` or is gone);
/// the entry is dropped then.
fn vfork_done(c: u64, alive: bool) -> bool {
    let mut list = VFORK.lock();
    let done = !alive || list.iter().any(|e| e.0 == c && e.2);
    if done {
        list.retain(|e| e.0 != c);
    }
    done
}

/// A wait that an event ends is looked at again after this time (ms) even without one: a change
/// that no source reported costs a second then, not the program (`waitkey`). While the looks find nothing,
/// each waits twice as long as the one before, up to 32 s: the 600 waiting threads of a desktop at rest
/// woke 210 times a second for them (G1, 24.12.2026, OFFEN-PLAN 3.10).
const RECHECK_MS: u64 = 1000;
const RECHECK_DOUBLED: u8 = 5;

/// Whether the wait of `p` is looked at again now.
fn recheck(p: &mut Proc, now: u64) -> bool {
    let late = now.saturating_sub(p.blocked_at) >= RECHECK_MS << p.looks.0.min(RECHECK_DOUBLED);
    p.looks.0 = p.looks.0.saturating_add(late as u8);
    p.looks.1 = late;
    late
}

/// A system call of `p` is over: the next wait is a new one. One that only such a look ended has met a
/// change that no source reported – or one of this very moment (counted, `kernspeed`).
pub fn syscall_done(p: &mut Proc) {
    p.again = false;
    // the mask of the wait ends with it (`signal::mask_for_wait`)
    if let Some(m) = p.sus_mask.take() {
        p.sigmask = m;
    }
    if core::mem::take(&mut p.looks).1 {
        crate::kernspeed::woke(13);
    }
}

/// Whether a thread in a blocking read, write, accept or connect goes on.
fn net_wakes(p: &mut Proc, seen: crate::waitkey::Seen, now: u64) -> bool {
    if seen.moved(&p.watch) {
        p.looks.1 = false;
        return true;
    }
    let late = recheck(p, now);
    if late {
        crate::kernspeed::woke(12);
    }
    late
}

/// Whether a thread waiting in poll/select/epoll goes on, and why (counted, see `kernspeed`).
fn poll_wakes(p: &mut Proc, seen: crate::waitkey::Seen, t: u64, now: u64, input: bool) -> bool {
    let late = recheck(p, now);
    // unread terminal input ends only a wait that watches the console (`waitkey::Key::CONSOLE`)
    let input = input && seen.covers(crate::waitkey::Key::CONSOLE, &p.watch);
    let why = [seen.moved(&p.watch), input, t != 0 && now >= t, p.pending & !p.sigmask != 0, p.pending & p.sigmask != 0 && has_sigfd(p), late];
    let Some(i) = why.iter().position(|w| *w) else { return false };
    p.looks.1 = i == 5;
    crate::kernspeed::woke(6 + i);
    crate::kernspeed::poll_waker(p.tgid, &p.name);
    true
}

fn has_sigfd(p: &Proc) -> bool {
    p.g.fds.iter().flatten().any(|f| matches!(f.kind, FdKind::SigFd(_)))
}

/// Gives back the room of the process table once most of it is unused: a flood of processes left
/// room for tens of thousands of entries for good before (HW-7 E3: 256 KiB stayed with the kernel
/// after the fork attack on a machine with 96 GiB). The new, smaller table is made without the lock
/// held, so nothing is allocated under it; when the lock is busy or memory is refused, it waits for
/// the next call. Call without holding `PROCS`.
///
/// A call that finds the lock busy (16 cores whose schedulers walk thousands of entries under it) or
/// gets no memory leaves a note, and an idle core tries again (`trim_pending`): the last ends of a
/// flood are often reaped exactly then, and without the retry nothing called it again (HW-8 E3: the
/// kernel kept 128 KiB = room for 16384 entries after two floods of 8191 processes).
pub fn trim_table() {
    let Some((len, cap)) = PROCS.try_lock().map(|ps| (ps.len(), ps.capacity())) else {
        TRIM_PENDING.store(true, Ordering::Relaxed);
        return;
    };
    if cap < TABLE_KEEP || len.saturating_mul(4) > cap {
        TRIM_PENDING.store(false, Ordering::Relaxed);
        return;
    }
    let want = len.saturating_mul(2).max(TABLE_KEEP / 4);
    let Some(mut fresh) = crate::heap::kernel(|| crate::mem::try_with_capacity::<Box<Proc>>(want)) else {
        TRIM_PENDING.store(true, Ordering::Relaxed);
        return;
    };
    let old = {
        let mut ps = PROCS.lock();
        if ps.len() > fresh.capacity() {
            None
        } else {
            fresh.extend(ps.drain(..));
            Some(core::mem::replace(&mut *ps, fresh))
        }
    };
    TRIM_PENDING.store(old.is_none(), Ordering::Relaxed);
    drop(old);
}

/// A trim of the process table that could not be done yet (see [`trim_table`]).
static TRIM_PENDING: AtomicBool = AtomicBool::new(false);

/// Called by a core with nothing to run (no lock held): the trim that was left over.
fn trim_pending() {
    if TRIM_PENDING.load(Ordering::Relaxed) {
        trim_table();
    }
}

/// Entries the process table keeps room for without trimming.
const TABLE_KEEP: usize = 1024;

pub fn kill_all() {
    crate::arch::kernel_cr3();
    let mut ps = PROCS.lock();
    for i in 0..ps.len() {
        if ps[i].pid == ps[i].tgid {
            let g = ps[i].tgid;
            end_group(&mut ps, g, 9);
        }
    }
    ps.retain(|p| p.on_cpu || matches!(p.state, State::Running(_)) || p.killed.is_some() && !matches!(p.state, State::Zombie(_) | State::Dead));
}

/// Prozess anhalten und zurück in den Planer (Rahmen wird gesichert). Keine Sperre darf gehalten werden.
pub fn switch_out(f: &TrapFrame, state: Option<State>) -> ! {
    {
        let mut ps = PROCS.lock();
        let me = current();
        if let Some(p) = ps.iter_mut().find(|p| p.pid == me) {
            *p.frame = f.clone();
            // SAFETY: reads this core's FS/GS base MSRs – the leaving thread's own values; no memory is touched.
            p.fs_base = unsafe { crate::paging::rdmsr(0xC000_0100) };
            p.gs_base = unsafe { crate::paging::rdmsr(0xC000_0102) };
            p.segs = crate::arch::user_segs();
            p.g.acct.0.waits += state.is_some() as u64;
            if state.is_some() {
                p.blocked_at = crate::arch::uptime_ms();
            }
            match state {
                // a wake call since this thread looked at the word (of another process that shares it):
                // it may have been the one it is about to wait for
                Some(State::Blocked(Wait::Futex(key, _, seen, _))) if seen != futex_wakes(key) => p.make_ready(),
                Some(State::Blocked(w)) => {
                    p.state = State::Blocked(w);
                    p.again = w.again();
                    crate::signal::came_meanwhile(p);
                }
                Some(s) => p.state = s,
                None => p.make_ready(),
            }
        }
    }
    // SAFETY: runs on the thread's kernel stack, entered through `ultar_resume` on this core, so
    // `sched_ctx` holds this core's scheduler stack; no lock is held (the block above dropped it).
    unsafe { ultar_back(sched_ctx(), R_SWITCH) }
}

/// How deep ends are nested right now ([`end_group`]; under the lock of `PROCS`).
static ENDING: AtomicU64 = AtomicU64::new(0);
const ENDING_MAX: u64 = 16;

/// Fadengruppe beenden: alle Fäden, Speicher und Dateien freigeben, Gruppenführer wird Zombie
fn end_group(ps: &mut Procs, tgid: u64, status: i32) {
    let cpu = crate::percpu::id();
    let me = current();
    // An end that follows from an end that follows … (a chain of processes that asked to end with their parent):
    // from a certain depth on the rest ends when the scheduler comes to it, so no chain is longer than this stack
    let deep = ENDING.load(Ordering::Relaxed) >= ENDING_MAX;
    // A thread of the group is on another core: running there, or between giving up the processor
    // and the scheduler taking over (`on_cpu`: it still stands on its kernel stack with the group's
    // page tables loaded). Freeing the address space now would pull the page tables from under that
    // core. The group ends at that thread's next entry, or when its switch is complete (`run_one`).
    if deep || ps.iter().any(|t| t.tgid == tgid && (matches!(t.state, State::Running(c) if c != cpu) || (t.on_cpu && t.pid != me))) {
        for t in ps.iter_mut().filter(|t| t.tgid == tgid) {
            t.killed = Some(status);
        }
        return;
    }
    let mut g = None;
    crate::itimer::forget(tgid);
    crate::reclock::process_gone(tgid);
    for t in ps.iter_mut().filter(|t| t.tgid == tgid) {
        t.state = if t.pid == tgid { State::Zombie(status) } else { State::Dead };
        t.opening = None;
        g = Some(t.g.clone());
    }
    if tgid == 1 {
        INIT_WEG.store(true, Ordering::Relaxed);
    }
    // (none of its own threads waits any more: who wakes now is another process)
    robust::group(ps, tgid);
    if let Some(mut g) = g {
        g.stop.over(0);
        // the memory it had at the end counts for `ru_maxrss` (a parent's `wait4`)
        crate::acct::note_rss(&mut g);
        let mut fds = core::mem::take(&mut g.fds);
        let space = g.space.take();
        // Files leave after the process lock is released (`bury`): the last close of a written file
        // stores it, and the file system may wait for a disk behind a driver process - a wait that
        // needs this lock (proc::lend). Until then the descriptions keep the content, so an open of
        // the same path reads what was written (ofile.rs). Everything else goes at once: pipes and
        // sockets tell their peers, the memory is free when the parent's `wait` returns.
        // (none of its threads waits for them any more, and nothing happened to them: another process that has them, too, does
        // not hear of it – its edge-triggered `epoll_wait` told of the last event once more)
        for d in fds.iter_mut().flatten().filter(|d| matches!(d.kind, FdKind::EventFd(..) | FdKind::TimerFd(_) | FdKind::Epoll(_) | FdKind::Inotify(_))) {
            d.kind = FdKind::Null;
        }
        // (the table itself is kept: a process that ends for lack of memory needs none for it)
        fds.retain(|d| d.as_ref().is_some_and(|d| matches!(d.kind, FdKind::File { .. })));
        let mapped = space.as_ref().map(|s| crate::filemap::changed_by(s)).unwrap_or_default();
        drop(space);
        if grave::lay(tgid, fds, mapped) {
            // (its parent hears of the end when that is over)
            ps.iter_mut().filter(|t| t.pid == tgid).for_each(|t| t.closing = true);
        }
    }
    ENDING.fetch_add(1, Ordering::Relaxed);
    crate::signal::stop::parent_ended(ps, tgid);
    leave_children(ps, tgid);
    end_pid_namespace(ps, tgid);
    ENDING.fetch_sub(1, Ordering::Relaxed);
    vfork_parent_gone(tgid);
    tell_parent(ps, tgid);
}

/// The children of the group that ends have no parent any more; each that asked for it (`PR_SET_PDEATHSIG`) learns
/// of the end.
fn leave_children(ps: &mut Procs, tgid: u64) {
    for i in 0..ps.len() {
        if ps[i].ppid != tgid {
            continue;
        }
        ps[i].ppid = 0;
        let (child, thread, sig) = (ps[i].tgid, ps[i].pid, ps[i].pdeathsig);
        if sig != 0 && child != tgid {
            crate::signal::send_locked(ps, child, thread, sig as u64);
        }
    }
}

/// If the group that just ended was pid 1 of a pid namespace: close the namespace and kill every
/// other process in it (and in namespaces nested below).
fn end_pid_namespace(ps: &mut Procs, tgid: u64) {
    let Some(ns) = ps.iter().find(|t| t.pid == tgid).map(|t| t.link.ns().clone()) else { return };
    if ns.is_initial() || ns.init_global() != tgid || ns.is_dead() {
        return;
    }
    ns.mark_dead();
    for i in 0..ps.len() {
        let p = &ps[i];
        if p.pid == p.tgid && p.tgid != tgid && ns.contains(p.link.ns()) && !matches!(p.state, State::Zombie(_) | State::Dead) {
            kill_group(ps, ps[i].tgid, 9);
        }
    }
}

/// Faden nach Linux-Regeln beenden; `group`: exit_group (alle Fäden)
pub fn exit_thread(status: i32, group: bool) -> ! {
    crate::arch::kernel_cr3();
    {
        let mut ps = PROCS.lock();
        let me = current();
        if let Some(i) = ps.iter().position(|p| p.pid == me) {
            robust::let_go(&mut ps, i);
            let tgid = ps[i].tgid;
            // CLONE_CHILD_CLEARTID: 0 schreiben und einen Wartenden wecken (pthread_join)
            let ct = ps[i].clear_tid;
            if ct != 0 {
                if let Some(sp) = ps[i].g.space.as_ref() {
                    // (never refused: who waits for the thread's end would wait for ever)
                    crate::heap::undo(|| write_user(sp, ct, &0u32.to_le_bytes()));
                    if let Some((key, _)) = sp.futex(ct) {
                        futex_wake_for(&mut ps, key, 1, u32::MAX);
                    }
                }
            }
            let others = ps.iter().filter(|t| t.tgid == tgid && t.pid != me && !matches!(t.state, State::Dead | State::Exiting | State::Zombie(_))).count();
            if group || others == 0 {
                end_group(&mut ps, tgid, status);
            } else {
                ps[i].state = if me == tgid { State::Exiting } else { State::Dead };
            }
        }
    }
    // SAFETY: as in `switch_out`: on the thread's kernel stack, entered through `ultar_resume` on this
    // core; `PROCS` was dropped at the end of the block above.
    unsafe { ultar_back(sched_ctx(), R_SWITCH) }
}

/// Prozess beenden (Status wie Linux: Code << 8 oder Signal)
pub fn exit_current(status: i32) -> ! {
    exit_thread(status, true)
}

/// `cgroup.kill`: ends every thread group whose resource group is `g` or lies below it, all
/// under one hold of the process table – no member can exit and free its number in between, so
/// nothing else is ever hit (review R2-3 / S-9). Returns how many groups were ended.
pub fn kill_resource_group(g: u16) -> usize {
    let mut ps = PROCS.lock();
    let mut ended = 0;
    // one at a time: ending a group changes the table (no list to allocate under the lock)
    while let Some(tgid) = ps
        .iter()
        .find(|p| p.pid == p.tgid && p.killed.is_none() && !matches!(p.state, State::Dead | State::Zombie(_)) && crate::groups::within(p.g.res, g))
        .map(|p| p.tgid)
    {
        kill_group(&mut ps, tgid, 9);
        ended += 1;
    }
    ended
}

/// Gruppe von außen beenden (Signal)
pub fn kill_group(ps: &mut Procs, tgid: u64, status: i32) {
    // trifft es die eigene Gruppe mitten in einem Systemaufruf (z. B. abort() → kill(getpid(), SIGABRT)),
    // nicht sofort freigeben: der laufende Aufruf braucht den Adressraum noch – beendet wird beim Rücksprung
    let me = current();
    if ps.iter().any(|t| t.tgid == tgid && t.pid == me) {
        for t in ps.iter_mut().filter(|t| t.tgid == tgid) {
            t.killed = Some(status);
        }
        return;
    }
    end_group(ps, tgid, status);
}

/// Wake calls on futexes since the start, by key (several keys share a counter).
static FUTEX_WAKES: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];

/// The wake calls so far on `key` (or one that shares its counter). Who reads the futex word reads this first
/// and gives it to its wait: a wake call that comes between the look and the wait would find nobody waiting
/// and be lost. Threads of one process cannot meet there (`paging/mark.rs`), two processes with a shared
/// word can.
pub fn futex_wakes(key: crate::paging::FutexKey) -> u64 {
    FUTEX_WAKES[key.slot(FUTEX_WAKES.len())].load(Ordering::SeqCst)
}

/// bis zu `n` Fäden wecken, die auf die Futex `key` und eines der Bits von `mask` warten
pub fn futex_wake_for(ps: &mut [Box<Proc>], key: crate::paging::FutexKey, n: u64, mask: u32) -> u64 {
    FUTEX_WAKES[key.slot(FUTEX_WAKES.len())].fetch_add(1, Ordering::SeqCst);
    let mut k = 0;
    for p in ps.iter_mut() {
        if k >= n {
            break;
        }
        if let State::Blocked(Wait::Futex(a, _, _, bits)) = p.state {
            if a == key && bits & mask != 0 {
                p.make_ready();
                p.frame.rax = 0;
                k += 1;
            }
        }
    }
    k
}

/// Wakes up to `n` who wait on `key`; up to `more` of the others wait on `to` from now on. How many it reached.
pub fn futex_requeue(ps: &mut [Box<Proc>], key: crate::paging::FutexKey, n: u64, (to, more): (crate::paging::FutexKey, u64)) -> u64 {
    // (also for nobody: who has just looked at the word sees that there was a call)
    let mut reached = futex_wake_for(ps, key, n, u32::MAX);
    let most = reached + more;
    for p in ps.iter_mut() {
        if reached == most {
            break;
        }
        if let State::Blocked(Wait::Futex(a, ..)) = &mut p.state {
            if *a == key {
                *a = to;
                reached += 1;
            }
        }
    }
    reached
}

/// Books the time since the last tick on `me`: the end it was told, and whether its group is held.
fn book_lap(me: u64) -> (Option<i32>, bool) {
    let (ran, in_kernel) = crate::acct::lap();
    PROCS
        .lock()
        .iter_mut()
        .find(|p| p.pid == me)
        .map(|p| {
            p.booked(ran, in_kernel);
            crate::rlimit::cpu_pruefen(p);
            (p.killed, p.held())
        })
        .unwrap_or((None, false))
}

/// The 10-ms window in which each core last looked at its time slice.
static SLICE: [core::sync::atomic::AtomicU64; crate::arch::MAXCPU] = [const { core::sync::atomic::AtomicU64::new(0) }; crate::arch::MAXCPU];

/// Zeitgeber aus einem Benutzerprogramm: anderen Prozessen Rechenzeit geben
pub fn on_timer(f: &mut TrapFrame) {
    let me = current();
    let (killed, held) = book_lap(me);
    // (a sibling works in the kernel: it has the address space, and nothing here needs it, `paging/mark.rs`)
    let alone = !crate::paging::mark::held();
    match killed {
        // the scheduler ends it when the sibling is done
        Some(_) if alone => switch_out(f, None),
        Some(st) => exit_thread(st, true),
        None => {}
    }
    // it is stopped, or its group was put to sleep or used up its time (`Proc::held`): off until it goes on
    if held {
        switch_out(f, None);
    }
    let cpu = crate::percpu::id();
    if cpu == 0 {
        // keyboards, pointers and the network, also while a program runs on this core
        between::tick(alone);
    } else {
        // every core is busy: the dock's pictures still go out, late (dl3/mirror.rs)
        crate::drivers::gen_xhci::dl3::mirror(false);
        between::instead();
    }
    // Zeitscheibe 20 ms (jeder zweite Takt); a fast timer (`apic::fast_timer`) ticks often in 10 ms: the first counts
    let window = crate::arch::uptime_ms() / 10;
    if !window.is_multiple_of(2) || SLICE[cpu % SLICE.len()].swap(window, Ordering::Relaxed) == window {
        return;
    }
    let (others, sig) = {
        let mut ps = PROCS.lock();
        // Who sleeps until a point in time, and who waits for something that happened meanwhile, becomes
        // ready in a wake pass, and only the scheduler ran one: with a busy thread on every core and
        // nobody ready no core ever came through the scheduler, and every sleeper of the machine slept
        // on until one of the busy threads blocked (OFFEN-PLAN K-8). The same for due interval timers.
        crate::heap::kernel(|| pass(&mut ps));
        let o = ps.iter().filter(|p| p.state == State::Ready && !p.on_cpu && !p.held()).count();
        let s = ps.iter().find(|p| p.pid == me).map(|p| p.pending & !p.sigmask != 0).unwrap_or(false);
        (o, s)
    };
    if sig {
        switch_out(f, None);
    }
    crate::syscall::poll_input();
    if INTERRUPT.load(Ordering::Relaxed) {
        switch_out(f, None);
    }
    // core 0 turns its loop (`run_all`: end of the session, `waechter`, the switches) also while one computing
    // thread has the core to itself; found with a session whose PID 1 died beside such a thread
    if cpu == 0 && (INIT_WEG.load(Ordering::Relaxed) || crate::arch::uptime_ms().saturating_sub(TURN.load(Ordering::Relaxed)) >= TURN_MS) {
        TURN.store(crate::arch::uptime_ms(), Ordering::Relaxed);
        switch_out(f, None);
    }
    if others > 0 {
        switch_out(f, None);
    }
}

/// Entry into the kernel of a thread whose sibling has been at work there for a while (`paging/mark.rs`): it gives its
/// processor up and stands before this entry again, until the scheduler has the address space for it. `call`: the entry
/// is a system call, an instruction of two bytes; else it touched a page and touches it again.
pub fn step_aside(f: &mut TrapFrame, call: bool) -> ! {
    if call {
        f.rip -= 2;
    }
    let me = current();
    if let Some(p) = PROCS.lock().iter_mut().find(|p| p.pid == me) {
        p.aside = true;
    }
    switch_out(f, None)
}

/// A parent took the end of its child `c` (`wait4`, `waitid`): the child's processor time and
/// that of the child's own waited-for children now count as the caller's children's.
pub fn took_child(ps: &mut [Box<Proc>], c: &Proc) {
    let me = current();
    if let Some(p) = ps.iter_mut().find(|p| p.pid == me) {
        let (own, kids) = c.g.acct;
        p.g.acct.1.add(&own);
        p.g.acct.1.add(&kids);
    }
}

/// Entry into the kernel of a thread whose address space was left by an `execve`: a thread told
/// to end does so before it touches anything (its group already lives in the new address space).
pub fn quit_if_asked() {
    let me = current();
    if PROCS.lock().iter().any(|p| p.pid == me && p.quit) {
        exit_thread(0, false);
    }
}

/// `execve` in a group with threads: the others end. Those that stand still end here; one that
/// runs on another core (or is just leaving it) ends at its next entry into the kernel – until
/// then it runs on in the old address space, which stays alive as long as a core uses it.
pub fn end_siblings() {
    let cpu = crate::percpu::id();
    let me = current();
    let mut ps = PROCS.lock();
    let Some((tgid, space)) = ps.iter().find(|p| p.pid == me).map(|p| (p.tgid, p.g.space.clone())) else { return };
    // the program ends with all its threads, the caller's too: their lists lie in the memory that goes
    robust::group(&mut ps, tgid);
    let mut running = false;
    for t in ps.iter_mut().filter(|t| t.tgid == tgid && t.pid != me && !matches!(t.state, State::Dead | State::Exiting | State::Zombie(_))) {
        t.clear_tid = 0;
        if matches!(t.state, State::Running(c) if c != cpu) || t.on_cpu {
            t.quit = true;
            running = true;
        } else {
            t.state = if t.pid == tgid { State::Exiting } else { State::Dead };
        }
    }
    if let (true, Some(sp)) = (running, space) {
        sp.set_gone();
    }
}

/// Ausnahme in einem Benutzerprogramm: Stapel wachsen lassen oder Prozess beenden
pub fn on_fault(f: &mut TrapFrame, v: u64) {
    let cr2: u64;
    // SAFETY: reads the faulting address of this core's last page fault; no memory is touched.
    unsafe { core::arch::asm!("mov {}, cr2", out(reg) cr2) };
    crate::heap::clear_refused();
    let Some(kernel_page) = window_fault(v, f, cr2) else { return };
    // a page that is not there, or a write to one that is shared since a `fork` (paging/cow.rs)
    let absent = f.err & 1 == 0 || kernel_page;
    if v == 14 && (absent || f.err & 3 == 3) {
        use crate::paging::Fault;
        match page_in(cr2, absent) {
            Fault::Mapped => return brake(f, crate::heap::context()),
            // no page to be had: the process ends or tries again later – the machine keeps running
            Fault::NoMemory => crate::oom::fault(f),
            Fault::NotReserved => {}
        }
    }
    let sig = match v {
        0 | 16 | 19 => 8,
        6 => 4,
        _ => 11,
    };
    {
        let mut ps = PROCS.lock();
        let me = current();
        if let Some(p) = ps.iter_mut().find(|p| p.pid == me) {
            if p.g.sigact[sig as usize].handler > 1 && p.sigmask & (1 << (sig - 1)) == 0 {
                p.pending |= 1 << (sig - 1);
                p.fault = Some(crate::signal::fault_info(v, f, cr2));
                if let Ok(true) = crate::signal::deliver(p, f) {
                    return;
                }
            }
        }
    }
    fatal_log(f, v, cr2);
    exit_current(sig);
}

/// The page the running thread needs at `cr2`: put in place in a reserved range or on the main stack
/// (`absent`), else taken out of the sharing with another process.
fn page_in(cr2: u64, absent: bool) -> crate::paging::Fault {
    use crate::paging::Fault;
    let mut ps = PROCS.lock();
    let me = current();
    let Some(p) = ps.iter_mut().find(|p| p.pid == me) else { return Fault::NotReserved };
    crate::heap::set_context(p.g.res);
    let Some(s) = p.g.space.as_ref() else { return Fault::NotReserved };
    if !absent {
        return s.break_share(cr2);
    }
    match s.fault_in(cr2) {
        Fault::NotReserved if cr2 < p.g.vm.stack_top && cr2 >= p.g.vm.stack_top - crate::rlimit::stapel(p) => s.grow_stack(cr2),
        r => r,
    }
}

/// A page fault of a user access in a low window: `Some(true)` when it met a kernel page (present,
/// no user bit) – an absent page of the window; `None` when the page already allows the access (another
/// core's stale translation, now flushed: nothing more to do); else `Some(false)`.
fn window_fault(v: u64, f: &TrapFrame, cr2: u64) -> Option<bool> {
    if !(v == 14 && f.err & 0xd == 5) {
        return Some(false);
    }
    // a thread on another core may just have widened the rights of any page (`mprotect`)
    let (kernel_page, stale) = {
        let ps = PROCS.lock();
        let me = current();
        match ps.iter().find(|p| p.pid == me).and_then(|p| p.g.space.as_ref()) {
            Some(s) => (s.kernel_page_at(cr2), s.allows(cr2, f.err & 2 != 0, f.err & 0x10 != 0)),
            None => (false, false),
        }
    };
    if stale {
        // in der Kern-Sicht und (KPTI) in der Benutzer-Sicht
        crate::kpti::invlpg_benutzer(cr2);
        return None;
    }
    Some(kernel_page)
}

/// The kernel log line of a fatal exception, with its error code, the instruction's bytes (what the
/// program did) and the thread's %fs base.
fn fatal_log(f: &TrapFrame, v: u64, cr2: u64) {
    // built and freed in an inner scope: nothing on this stack is dropped once the process is gone
    crate::heap::kernel(|| {
        let (name, code, saved, tgid) = PROCS
            .lock()
            .iter()
            .find(|p| p.pid == current())
            .map(|p| (p.name.clone(), p.g.space.as_ref().and_then(|s| read_user(s, f.rip, 8)), p.fs_base, p.tgid))
            .unwrap_or_default();
        crate::kprintln!("[proc] {} (pid {}): {} {} {:#x}, {} {:#x} – {}", name, current(), crate::trap::name(v), crate::sprache::t("bei"), f.rip, crate::sprache::t("adresse"), cr2, crate::sprache::t("beendet"));
        // SAFETY: reads the FS base MSR (still the program's thread pointer); no memory is touched.
        let fs = unsafe { crate::paging::rdmsr(0xC000_0100) };
        // a page fault too: a read near 0 with %fs at 0 is a thread without its TLS (CI 18.12.2026)
        // what the scheduler last kept for it, its %fs selector and core: tells a lost MSR from bookkeeping
        crate::kprintln!(
            "[proc]   {} {:#x}, {:02x?}, fs {:#x} (gemerkt {:#x}, selektor {:#x}), tgid {}, kern {}",
            crate::sprache::t("code"),
            f.err,
            code.unwrap_or_default(),
            fs,
            saved,
            crate::arch::user_segs()[2],
            tgid,
            crate::percpu::id()
        );
    });
}

pub fn on_syscall(f: &mut TrapFrame) {
    let me = current();
    let t0 = crate::arch::rdtsc();
    let ps = PROCS.lock();
    let t1 = crate::arch::rdtsc();
    let nr = f.rax;
    // the system call filter (isolation/sysfilter.rs): one bit of the thread already looked up
    let mine = my_index(&ps);
    let (killed, res, allowed, inject) = mine
        .map(|i| &ps[i])
        .map(|p| (p.killed, p.g.res, crate::isolation::sysfilter::allowed(p.sysfilter.as_ref(), nr), p.zuteilfehler))
        .unwrap_or((None, crate::groups::ROOT, true, false));
    // every 64th epoll_wait/clock_gettime: whose (to find a program that spins)
    if let Some(p) = mine.map(|i| &ps[i]).filter(|_| matches!(nr, 232 | 228) && crate::kernspeed::sample()) {
        crate::kernspeed::spinner(p.tgid, &p.name);
    }
    drop(ps);
    let t2 = crate::arch::rdtsc();
    if let Some(st) = killed {
        exit_thread(st, true);
    }
    // a driver's thread on loan makes only the calls that need none of the waiting path's locks
    if lend::active() && !lend::may(f) {
        lend::put_off(f);
    }
    // everything the call allocates is charged to the caller's group
    crate::heap::set_context(res);
    crate::heap::clear_refused();
    crate::percpu::me().errno = 0;
    let before = charged_before(res);
    if !allowed {
        crate::isolation::sysfilter::refused(me, nr);
    }
    carry_out(f, allowed, inject);
    let run = crate::arch::rdtsc().wrapping_sub(t2);
    crate::kernspeed::syscall_time(t1.wrapping_sub(t0), nr, run);
    crate::oom::after_syscall(res, before);
    // the lowest bytes of the thread's kernel stack are never used: when they are not zero the call
    // ran over the stack – stop at once instead of going on with whatever it wrote below
    let (killed, over) = {
        let ps = PROCS.lock();
        my_index(&ps).map(|i| &ps[i]).map(|p| (p.killed, p.kstack[..64].iter().any(|b| *b != 0))).unwrap_or((None, false))
    };
    if over {
        crate::stop(format_args!("kernel stack overflow in a system call of process {me}"));
    }
    if let Some(st) = killed {
        exit_thread(st, true);
    }
    if before != u64::MAX && crate::groups::memory(res) > before {
        brake(f, res);
    }
}

/// The call itself. Allocation failures are injected only inside it (never in page faults, never for another
/// process): the scheduler clears the mark when the call blocks or the thread ends.
fn carry_out(f: &mut TrapFrame, allowed: bool, inject: bool) {
    crate::percpu::me().zuteilfehler = inject as u64;
    lend::note_call(f.rax);
    crate::testfehler::im_aufruf();
    crate::syscall::dispatch(f, allowed);
    if !lend::active() {
        crate::pipe::settle();
        crate::groups::settle();
    }
    lend::note_call(u64::MAX);
    crate::percpu::me().zuteilfehler = 0;
}

/// Before a system call of a thread of group `g`: what can be taken back goes if memory is short
/// (groups/reclaim.rs). Then what the group has charged, to see what the call adds – only where a bound is set
/// somewhere (else `u64::MAX`).
fn charged_before(g: u16) -> u64 {
    crate::groups::reclaim::before_call(g);
    let bounds = crate::groups::limits_set() || crate::groups::high::any();
    if bounds { crate::groups::memory(g) } else { u64::MAX }
}

/// The running thread needed memory, and its call or page fault is done: if its group `g` is above its
/// `memory.high`, it goes on later (groups/high.rs).
fn brake(f: &TrapFrame, g: u16) {
    let ms = crate::groups::high::brake(g);
    // (a tick is 10 ms; a driver's thread on loan is waited for by a core that holds locks)
    if ms >= 10 && !lend::active() {
        switch_out(f, Some(State::Blocked(Wait::Brake(crate::arch::uptime_ms() + ms))));
    }
}

/// Lowest and highest address of the process table's entries and the ns of one read pass over them
/// (state, pending signals, frame) – to tell slow memory from slow code.
pub fn table_probe() -> (u64, u64, u64) {
    let ps = PROCS.lock();
    let t = crate::arch::uptime_ns();
    let mut x = 0u64;
    for p in ps.iter() {
        x = x.wrapping_add(p.pending).wrapping_add(p.frame.rax).wrapping_add(matches!(p.state, State::Ready) as u64);
    }
    core::hint::black_box(x);
    let ns = crate::arch::uptime_ns() - t;
    let addrs = ps.iter().map(|p| &**p as *const Proc as u64);
    (addrs.clone().min().unwrap_or(0), addrs.max().unwrap_or(0), ns)
}

/// Entries of the process table by state: (all, ready, blocked, running, zombie, exiting or dead).
/// (entries, ready, blocked, running, zombies, exiting or dead, room of the table in entries)
pub fn table_states() -> (usize, usize, usize, usize, usize, usize, usize) {
    let ps = PROCS.lock();
    let n = |f: &dyn Fn(&State) -> bool| ps.iter().filter(|p| f(&p.state)).count();
    (ps.len(), n(&|s| *s == State::Ready), n(&|s| matches!(s, State::Blocked(_))), n(&|s| matches!(s, State::Running(_))), n(&|s| matches!(s, State::Zombie(_))), n(&|s| matches!(s, State::Exiting | State::Dead)), ps.capacity())
}

/// This core's stack pointer lies below the thread's stack: the stack ran over. Logs which code
/// addresses repeat between the stack pointer and the stack's lowest address (the recursion).
fn overrun_report(rsp: u64, lo: u64) {
    crate::kprintln!("[mem] stack overrun by {} KiB – most frequent code addresses in it:", (lo - rsp) / 1024);
    let anchor = crate::trap::anchor();
    let mut seen = [(0u64, 0u32); 96];
    let mut a = rsp & !7;
    while a < lo {
        // SAFETY: identity-mapped memory between the stack pointer and the stack's base.
        let v = unsafe { core::ptr::read_volatile(a as *const u64) };
        if v.abs_diff(anchor) < (16 << 20) {
            if let Some(e) = seen.iter_mut().find(|e| e.0 == v || e.0 == 0) {
                *e = (v, e.1 + 1);
            }
        }
        a += 8;
    }
    seen.sort_unstable_by_key(|e| core::cmp::Reverse(e.1));
    for e in seen.iter().take(14).filter(|e| e.1 > 0) {
        crate::kprintln!("[mem]   {:#x} x{}", e.0, e.1);
    }
    crate::kprintln!("[stop] rip 0 anchor ultar_trap_rust {anchor:#x}");
}

/// For the report of damaged memory: whose stack `addr` lies in (a thread's kernel stack, or within
/// 64 KiB below one – a stack that ran over), and where the stack pointer of this core is. Takes
/// the process table only if it is free (the report may come from code that holds it).
pub fn stack_report(addr: u64) {
    let rsp: u64;
    // SAFETY: reads the stack pointer only.
    unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp) };
    crate::kprintln!("[mem] address {addr:#x}: page records (before, itself, after) {:?}; this core {} runs at rsp {rsp:#x}, process {}", crate::mem::page_records(addr), crate::percpu::id(), current());
    let ps = match PROCS.try_lock() {
        Some(ps) => ps,
        None => {
            // the kernel is stopping: the table is read although another core (or this one) holds it
            crate::kprintln!("[mem] process table busy – read anyway");
            // SAFETY: only on the way to a kernel stop; the holder never runs on (interrupts are off
            // on this core, the other cores are about to halt), the table is only read.
            unsafe { PROCS.force_unlock() };
            PROCS.lock()
        }
    };
    let me = current();
    match ps.iter().find(|p| p.pid == me) {
        Some(p) => {
            let (lo, hi) = (p.kstack.as_ptr() as u64, p.kstack.as_ptr() as u64 + p.kstack.len() as u64);
            crate::kprintln!("[mem] process {me} ({}): kernel stack {lo:#x}..{hi:#x} state {:?} on_cpu {}", p.name, p.state, p.on_cpu);
            if rsp < lo && lo - rsp < (64 << 20) {
                overrun_report(rsp, lo);
            }
        }
        None => crate::kprintln!("[mem] process {me} is not in the process table"),
    }
    for p in ps.iter() {
        let (lo, hi) = (p.kstack.as_ptr() as u64, p.kstack.as_ptr() as u64 + p.kstack.len() as u64);
        let own = |a: u64| a >= lo && a < hi;
        let below = |a: u64| a < lo && lo - a <= 64 * 1024;
        if own(addr) || below(addr) || own(rsp) {
            crate::kprintln!(
                "[mem] kernel stack {lo:#x}..{hi:#x} of pid {} ({}) state {:?} on_cpu {}: {}{}",
                p.pid,
                p.name,
                p.state,
                p.on_cpu,
                if own(addr) { "holds the address" } else if below(addr) { "the address lies below it" } else { "" },
                if own(rsp) { " – this core's stack" } else { "" }
            );
        }
    }
}

/// Group (kernel-wide number) of the calling thread; 0 outside a process.
pub fn current_group() -> u64 {
    let me = current();
    PROCS.lock().iter().find(|p| p.pid == me).map(|p| p.tgid).unwrap_or(0)
}

/// Whether the reader lives in the initial pid namespace (the kernel console counts as that).
pub fn reader_in_initial_pid_ns() -> bool {
    let me = current();
    PROCS.lock().iter().find(|p| p.pid == me).map(|p| p.link.ns().is_initial()).unwrap_or(true)
}

/// Namespace of kind `kind` ("mnt", "pid" or "user") of the group with the kernel-wide number
/// `tgid`.
pub fn ns_ref(tgid: u64, kind: &str) -> Option<crate::isolation::NsRef> {
    let ps = PROCS.lock();
    let p = ps.iter().find(|p| p.pid == tgid)?;
    match kind {
        "mnt" => Some(crate::isolation::NsRef::Mnt(p.g.iso.mnt.clone())),
        "pid" => Some(crate::isolation::NsRef::Pid(p.link.ns().clone())),
        "user" => Some(crate::isolation::NsRef::User(p.g.iso.userns.clone())),
        _ => None,
    }
}

/// Calls `each(thread, saved frame, command line)` for every thread – nothing when the table is busy
/// (from an interrupt: never waits for the lock, allocates nothing). The frame is the one saved when
/// the thread last stopped.
pub fn each_state(mut each: impl FnMut(&Proc, &TrapFrame, &[String])) {
    if let Some(ps) = PROCS.try_lock() {
        for p in ps.iter() {
            each(p, &p.frame, &p.g.prog.cmdline);
        }
    }
}

/// Whether the caller's window lets it move the process `tgid` into another memory group (V-06,
/// [`crate::cred::reaches`]); a process that is gone passes, [`move_group`] says so.
pub fn group_in_reach(tgid: u64) -> bool {
    let Some(w) = crate::syscall::with(|p| p.g.iso.ids) else { return true };
    let ps = PROCS.lock();
    ps.iter().find(|p| p.tgid == tgid).is_none_or(|p| crate::cred::reaches(w.as_ref(), &p.g.iso.outward_cred().uid))
}

/// Move the thread group `tgid` (kernel-wide number) into resource group `to`: its threads are
/// counted there from now on and new memory is charged there. Memory charged so far stays with the
/// old group until it is freed. `Err`: negative error number (`ESRCH`, `EAGAIN` if `to` or an
/// ancestor has no room for the threads, `ENOENT` if the group is gone).
pub fn move_group(tgid: u64, to: u16) -> Result<(), i64> {
    let mut ps = PROCS.lock();
    if !crate::groups::is_live(to) {
        return Err(-2);
    }
    let from = match ps.iter().find(|p| p.tgid == tgid && !matches!(p.state, State::Dead)) {
        Some(p) => p.g.res,
        None => return Err(-3),
    };
    let mut moved = 0;
    let mut failed = false;
    for p in ps.iter_mut().filter(|p| p.tgid == tgid) {
        if p.pids.move_to(to).is_err() {
            failed = true;
            break;
        }
        moved += 1;
    }
    if failed {
        // all or nothing: put the threads moved so far back (their old places are still free)
        for p in ps.iter_mut().filter(|p| p.tgid == tgid).take(moved) {
            let _ = p.pids.move_to(from);
        }
        return Err(-11);
    }
    if let Some(p) = ps.iter_mut().find(|p| p.tgid == tgid) {
        p.g.res = to;
    }
    if tgid == ps.iter().find(|p| p.pid == current()).map(|p| p.tgid).unwrap_or(0) {
        crate::heap::set_context(to);
    }
    Ok(())
}
