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
//! * a class of devices has a fixed key (input nodes, Bluetooth, sound, camera, signals),
//! * events without a key of their own count under [`Key::UNSORTED`],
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
//! Locks: none are taken here. [`Key::changed`] is two atomic additions and may be called under
//! any lock and from interrupt handlers; the wake pass reads under `PROCS`.

use crate::kernspeed::Src;
use crate::proc::FdKind;
use core::sync::atomic::{AtomicU64, Ordering};

/// Generations in the table.
const SLOTS: usize = 4096;
/// Most keys one wait notes; a wait for more watches [`Key::ANY`].
pub const MAX_WATCH: usize = 1024;

static GENS: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];

/// A source of events that threads wait for: an index into the table of generations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key(u16);

impl Key {
    /// Moves with every event of every key.
    pub const ANY: Key = Key(0);
    /// Events of sources without a key of their own (TCP and UDP sockets).
    pub const UNSORTED: Key = Key(1);
    /// A signal was sent to some process (`signalfd` waiters look whether it is theirs).
    pub const SIGNAL: Key = Key(2);
    /// Events arrived at an input node `/dev/input/event*`.
    pub const INPUT_NODES: Key = Key(3);
    /// A Bluetooth controller finished a transfer (`/dev/ultar/hci*`).
    pub const BLUETOOTH: Key = Key(4);
    /// A sound card finished a packet (`/dev/ultar/pcm`).
    pub const SOUND: Key = Key(5);
    /// A camera finished a transfer (`/dev/ultar/kamera`).
    pub const CAMERA: Key = Key(6);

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
    /// How the keys in `watch` stand now, together.
    pub fn of_set(watch: &[u16]) -> Seen {
        Seen { what: SET, gen: sum(watch) }
    }

    /// The generation (or sum) itself – to tell two looks apart, nothing else.
    pub fn value(self) -> u64 {
        self.gen
    }

    /// Whether what this stands for changed since. `watch`: the waiting thread's `Proc::watch`.
    pub fn moved(self, watch: &[u16]) -> bool {
        self.gen != if self.what == SET { sum(watch) } else { gen(self.what) }
    }
}

/// The keys a wait for a descriptor of `kind` watches (none: its readiness never changes by an
/// event – a file is always ready, the console is asked by the wake pass itself, a timer by time).
pub fn keys_of(kind: &FdKind, mut add: impl FnMut(Key)) {
    match kind {
        FdKind::PipeR(_) | FdKind::PipeW(_) | FdKind::UnixConn(..) | FdKind::Pty(..) | FdKind::UnixSock(_) => add(Key::UNSORTED),
        FdKind::EventFd(..) | FdKind::TimerFd(_) | FdKind::Epoll(_) | FdKind::Sock(_) => add(Key::UNSORTED),
        FdKind::SigFd(_) => add(Key::SIGNAL),
        FdKind::Eingabe(_) => add(Key::INPUT_NODES),
        FdKind::Hci(_) => add(Key::BLUETOOTH),
        FdKind::Pcm(_) => add(Key::SOUND),
        FdKind::Kamera(_) => add(Key::CAMERA),
        FdKind::Console | FdKind::Null | FdKind::Zero | FdKind::Random | FdKind::File { .. } | FdKind::Dir { .. } => {}
        FdKind::Fb(_) | FdKind::Ns(_) | FdKind::RawPart(_) | FdKind::Mem(..) | FdKind::Uinput(_) | FdKind::Dri(_) | FdKind::Accel(_) => {}
    }
}
