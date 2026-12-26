//! Waiting per object: what a blocked thread watches, and who wakes it.
//!
//! A thread that waits in `read`, `accept`, `poll`, `select` or `epoll_wait` used to watch one
//! counter for the whole system: every pipe write, every signal, every finished USB packet made
//! every such thread run, look at its descriptors, find nothing and block again. On a desktop at
//! rest that was more than ten thousand useless wake-ups a second.
//!
//! Now there is a table of generations ([`GENS`]) and every source of events has a [`Key`] into
//! it. A waiter remembers the generation of what it waits for ([`Seen`]) and the wake pass
//! (`proc::wake`) makes it ready only when that moved:
//!
//! * an object has the key its address hashes to ([`Key::of`]): a pipe (so both directions of a Unix
//!   socket or pseudo-terminal, and netlink and uevent queues), a listening Unix socket, an eventfd,
//!   a timerfd, an epoll list, a process's table of descriptors. Two objects may share a key; then
//!   one's event makes the other's waiter look in vain, nothing more,
//! * an object named by a number has the key that number hashes to ([`Key::of_id`]): a TCP or UDP
//!   socket (`socket::key`),
//! * a class of devices has a fixed key (input nodes, Bluetooth, sound, camera), and so have
//!   signals and the console,
//! * [`Key::ANY`] moves with every event – for a wait that cannot name what it watches.
//!
//! A wait for several descriptors (`poll`, `select`, `epoll_wait`) notes their keys in
//! `Proc::watch` and remembers the sum of their generations; the wake pass adds them up again
//! without making the thread ready.
//!
//! No wake-up is lost when both sides keep this order (the same as with the single counter):
//! the waiter reads the generation, *then* looks at the object, then blocks with what it read;
//! the source changes the object, *then* moves the generation. A generation only ever grows, so
//! a sum of generations moves exactly when one of them does.
//!
//! As a net below all this, a wait that an event ends is looked at again after a second
//! (`proc::RECHECK_MS`, counted as `nachschau` in `/proc/ultar/gruppen`): a change that no source
//! reported costs a second then, not the program.
//!
//! The wake pass runs when a core comes through the scheduler. So that this does not wait for a
//! timer tick while the other cores sleep, a core that reported an event and returns to user
//! code without a pass of its own wakes one sleeping core (`proc::nap::event`, `to_user`).
//!
//! Locks: none are taken here. [`Key::changed`] is two atomic additions and one flag of the
//! reporting core; it may be called under any lock and from interrupt handlers. The wake pass
//! reads under `PROCS`; an object's own lock (a pipe's buffer, an eventfd's counter) is taken
//! inside `PROCS` where both are needed, as before, and a generation may be read or moved under
//! either.

use crate::kernspeed::Src;
use crate::proc::FdKind;
use core::sync::atomic::{AtomicU64, Ordering};

/// Generations in the table: fewer than a [`Key`] could name ([`SET`] is none of them). With 4096 of them one of the few busy objects of a machine
/// at rest (a descriptor table, a socket) shared its place with a quiet one at every other start, and the quiet one's
/// waiter ran twenty times a second for nothing (`ultar-btd` on the G1, 25.12.2026).
const SLOTS: usize = 1 << 15;
/// The first keys are fixed ([`Key::ANY`] and the classes); objects hash to the rest.
const FIXED: usize = 16;
/// Most keys one wait notes; a wait for more watches [`Key::ANY`].
pub const MAX_WATCH: usize = 1024;

static GENS: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];

/// A source of events that threads wait for: an index into the table of generations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key(u16);

impl Key {
    /// Moves with every event of every key.
    pub const ANY: Key = Key(0);
    /// Events arrived at an input node `/dev/input/event*`.
    pub const INPUT_NODES: Key = Key(3);
    /// A Bluetooth controller finished a transfer (`/dev/ultar/hci*`).
    pub const BLUETOOTH: Key = Key(4);
    /// A sound card finished a packet (`/dev/ultar/pcm`).
    pub const SOUND: Key = Key(5);
    /// A camera finished a transfer (`/dev/ultar/kamera`).
    pub const CAMERA: Key = Key(6);
    /// A file lock went (`flock.rs`).
    pub const FLOCK: Key = Key(8);
    /// The kernel wrote a line into its log (`klog.rs`, `ofile/made.rs`).
    pub const LOG: Key = Key(9);
    /// The console (terminal input). It never moves: the wake pass asks the terminal itself
    /// (`syscall::input_ready`); a poll-like wait notes it to say that it watches the console.
    pub const CONSOLE: Key = Key(7);

    /// The key of the shared object `obj`.
    pub fn of<T>(obj: &alloc::sync::Arc<T>) -> Key {
        Key::at(&**obj)
    }

    /// The key of the object at this address. `obj` must be the object itself, where every
    /// holder sees it (inside its `Arc`) – not a reference or handle that each holder has a
    /// copy of: use [`Key::of`] for an `Arc`.
    pub(crate) fn at<T>(obj: &T) -> Key {
        // (heap blocks are 16 bytes apart at least; a multiplicative hash spreads the rest)
        let hash = ((obj as *const T as usize >> 4) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40;
        Key((FIXED as u64 + hash % (SLOTS - FIXED) as u64) as u16)
    }

    /// The key of an object that is named by a number rather than kept in an `Arc`: a TCP or UDP
    /// socket's number in the socket table (`socket::key`). The numbers are not reused.
    pub fn of_id(id: u64) -> Key {
        // (a different multiplier than `at`: an id and an address do not meet by design)
        let hash = (id ^ 0x5bd1_e995).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) >> 40;
        Key((FIXED as u64 + hash % (SLOTS - FIXED) as u64) as u16)
    }

    /// Signals for the thread group `tgid` (its `signalfd` waiters). One key for all processes woke every
    /// service each time any process ended (device 24.12.2026: 45 services, 3.6 times a second each).
    pub fn signals(tgid: u64) -> Key {
        Key::of_id(!tgid)
    }

    /// The key's index, as `Proc::watch` keeps it.
    pub fn slot(self) -> u16 {
        self.0
    }

    /// How this key stands now. Read it before looking at the object.
    pub fn seen(self) -> Seen {
        Seen { what: self.0, gen: gen(self.0) }
    }

    /// Something threads wait for changed at this key; call it after the change. `src` says who
    /// reports it (counted, `/proc/ultar/gruppen`, line `ereignisse`).
    pub fn changed(self, src: Src) {
        crate::kernspeed::event(src);
        // (the key first: a wake pass that runs because `ANY` moved finds the key moved too)
        GENS[self.0 as usize % SLOTS].fetch_add(1, Ordering::SeqCst);
        GENS[Key::ANY.0 as usize].fetch_add(1, Ordering::SeqCst);
        // (after the generations moved: a wake pass is due – this core's next, or a sleeping
        // core's when this one returns to user code first, `proc/nap.rs`)
        crate::proc::nap::event();
    }
}

fn gen(slot: u16) -> u64 {
    GENS[slot as usize % SLOTS].load(Ordering::SeqCst)
}

fn sum(watch: &[u16]) -> u64 {
    watch.iter().fold(0u64, |a, s| a.wrapping_add(gen(*s)))
}

/// Events of all keys since the start: tells a wake pass whether anything happened at all.
pub fn any() -> u64 {
    gen(Key::ANY.0)
}

/// What a waiter saw before it looked at its objects: one key's generation, or the sum over
/// the keys in its `Proc::watch`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    what: u16,
    gen: u64,
}

/// [`Seen::what`] of a sum over `Proc::watch` (never a slot: the table is smaller).
const SET: u16 = u16::MAX;

impl Seen {
    /// How the keys in `watch` stand now, together. `first`: what the caller saw of the key in
    /// `watch[0]` earlier – that older look counts for it, not how it stands now.
    pub fn of_set(watch: &[u16], first: Option<Seen>) -> Seen {
        let gen = match (first, watch) {
            (Some(f), [slot, rest @ ..]) if *slot == f.what => f.gen.wrapping_add(sum(rest)),
            _ => sum(watch),
        };
        Seen { what: SET, gen }
    }

    /// The key this look was at (the marker of a set for [`Seen::of_set`]).
    pub fn slot(self) -> u16 {
        self.what
    }

    /// The generation (or sum) itself – to tell two looks apart, nothing else.
    pub fn value(self) -> u64 {
        self.gen
    }

    /// Whether this look covers `key`: it is that key, everything ([`Key::ANY`]), or a set whose
    /// `watch` holds it. The wake pass asks this for the console, which has no generation.
    pub fn covers(self, key: Key, watch: &[u16]) -> bool {
        self.what == key.0 || self.what == Key::ANY.0 || self.what == SET && watch.contains(&key.0)
    }

    /// Whether what this stands for changed since. `watch`: the waiting thread's `Proc::watch`.
    pub fn moved(self, watch: &[u16]) -> bool {
        self.gen != if self.what == SET { sum(watch) } else { gen(self.what) }
    }
}

/// The keys a wait for a descriptor of `kind` watches (none: its readiness never changes by an
/// event – a file is always ready, a timer by time; the console's key only marks that the wait
/// watches it, the wake pass asks the terminal itself).
/// `tgid`: the group that waits (a `signalfd` tells of the signals of whoever looks).
pub fn keys_of(kind: &FdKind, tgid: u64, mut add: impl FnMut(Key)) {
    match kind {
        FdKind::PipeR(p) | FdKind::PipeW(p) => add(p.key()),
        FdKind::Fifo(e) => add(e.pipe().key()),
        FdKind::UnixConn(rx, tx) | FdKind::Pty(rx, tx, _) => {
            add(rx.key());
            add(tx.key());
        }
        FdKind::UnixSock(s) => add(Key::of(s)),
        FdKind::EventFd(count, _) => add(Key::of(count)),
        FdKind::TimerFd(t) => add(Key::of(t)),
        FdKind::Epoll(list) => add(Key::of(list)),
        FdKind::Inotify(i) => add(i.key()),
        FdKind::Sock(h) => add(crate::socket::key(h.0)),
        FdKind::SigFd(_) => add(Key::signals(tgid)),
        FdKind::Eingabe(_) => add(Key::INPUT_NODES),
        FdKind::Hci(_) => add(Key::BLUETOOTH),
        FdKind::Tun(t) => add(Key::of(t)),
        FdKind::Pci(h) => {
            if let Some(k) = crate::svcdev::pci::wait_key(h) {
                add(k)
            }
        }
        FdKind::Pcm(_) => add(Key::SOUND),
        FdKind::Kamera(_) => add(Key::CAMERA),
        FdKind::Console => add(Key::CONSOLE),
        FdKind::File { of, .. } if of.is_log() => add(Key::LOG),
        FdKind::Null | FdKind::Zero | FdKind::Random | FdKind::File { .. } | FdKind::Dir(_) => {}
        FdKind::Fb(_) | FdKind::Ns(_) | FdKind::RawPart(_) | FdKind::Mem(..) | FdKind::Uinput(_) | FdKind::Dri(_) | FdKind::Accel(_) => {}
    }
}
