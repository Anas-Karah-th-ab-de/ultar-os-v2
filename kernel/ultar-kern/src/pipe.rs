//! Pipes: a bounded byte queue between a writing and a reading end. Also the two directions of a
//! connected Unix socket.
//!
//! The buffer has a capacity (64 KiB for a pipe like Linux, 256 KiB per direction of a Unix
//! socket). A writer that finds it full waits (or gets `EAGAIN` with `O_NONBLOCK`); a write of at
//! most [`PIPE_BUF`] bytes is all-or-nothing. `F_SETPIPE_SZ` changes the capacity up to
//! [`max_size`], which a holder of the `MANAGE_GROUPS` right can set through
//! `/proc/sys/fs/pipe-max-size`. The buffered bytes are charged to the writer's resource group.

mod left;
mod senders;

pub use left::{any as any_left, later, settle, take as take_left};

use alloc::collections::VecDeque;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

/// Default capacity of a pipe.
pub const PIPE_DEFAULT: u64 = 64 * 1024;
/// Capacity of each direction of a Unix socket connection.
pub const UNIX_DEFAULT: u64 = 256 * 1024;
/// Writes up to this size are atomic.
pub const PIPE_BUF: usize = 4096;
/// Smallest capacity (one page).
pub const PIPE_MIN: u64 = 4096;
/// Hard ceiling of the configurable maximum.
pub const PIPE_MAX_CEILING: u64 = 64 << 20;

static MAX_SIZE: AtomicU64 = AtomicU64::new(1 << 20);

/// Largest capacity `F_SETPIPE_SZ` grants.
pub fn max_size() -> u64 {
    MAX_SIZE.load(Ordering::Relaxed)
}

/// Set the largest capacity; `false` if `bytes` is outside one page … 64 MiB.
pub fn set_max_size(bytes: u64) -> bool {
    let ok = (PIPE_MIN..=PIPE_MAX_CEILING).contains(&bytes);
    if ok {
        MAX_SIZE.store(bytes, Ordering::Relaxed);
    }
    ok
}

/// Why nothing could be written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PushError {
    /// No room (for a write of at most [`PIPE_BUF`] bytes: not enough room for all of it).
    Full,
    /// The buffer could not grow: no memory for the writer's group.
    NoMemory,
    /// Packet mode: the message is larger than the buffer can ever hold (`EMSGSIZE`).
    TooBig,
}

/// What a `recvmsg` took ([`Pipe::take_with_rights`]).
pub struct Taken {
    pub data: alloc::vec::Vec<u8>,
    pub fds: alloc::vec::Vec<crate::proc::Fd>,
    /// With `SO_PASSCRED`: who wrote the bytes, as far as it is known.
    pub sender: Option<Option<crate::uds::Peer>>,
}

/// One direction of data flow.
pub struct Pipe {
    /// Buffered bytes.
    pub buf: Mutex<VecDeque<u8>>,
    /// Open reading ends.
    pub readers: AtomicU64,
    /// Open writing ends.
    pub writers: AtomicU64,
    cap: AtomicU64,
    /// Unix socket: identity of the process that writes into this direction – its process number
    /// (0 = not set: a plain pipe) and user id / group id packed into one word.
    writer: [AtomicU64; 2],
    /// This direction was shut down (`shutdown` of a Unix socket): readers get end of file once the
    /// buffer is empty, writers `EPIPE`.
    shut: core::sync::atomic::AtomicBool,
    /// Packet mode (device events): lengths of the messages in `buf`, in order; `None`: a stream.
    /// Always locked after `buf`.
    lens: Mutex<Option<VecDeque<u32>>>,
    /// Descriptors in flight (`SCM_RIGHTS`): the stream offset of the byte they travel with, and the
    /// descriptors. Always locked after `buf`.
    rights: Mutex<VecDeque<(u64, alloc::vec::Vec<crate::proc::Fd>)>>,
    /// Bytes taken out of `buf` so far: the stream offset of its first byte. Changed under `buf`.
    taken: AtomicU64,
    /// Unix socket pair: the type it was made with (`SOCK_STREAM` 1, `SOCK_DGRAM` 2,
    /// `SOCK_SEQPACKET` 5); the last two keep message boundaries (packet mode).
    pub sock_type: AtomicU64,
    /// Unix socket: `SO_RCVTIMEO` of the end that reads this direction, in milliseconds (0 = none).
    pub read_timeout_ms: AtomicU64,
    /// Unix socket: `SO_SNDTIMEO` of the end that writes this direction, in milliseconds (0 = none).
    pub write_timeout_ms: AtomicU64,
    /// Unix socket: `SO_PASSCRED` of the end that reads this direction.
    pub pass_cred: AtomicBool,
    /// Unix socket: who wrote the bytes in `buf`. Always locked after `buf`.
    senders: Mutex<senders::Senders>,
}

impl Pipe {
    /// Empty pipe with the default capacity and no open ends.
    pub fn new() -> Arc<Pipe> {
        Pipe::with_capacity(PIPE_DEFAULT)
    }

    /// Empty pipe with the given capacity and no open ends.
    pub fn with_capacity(cap: u64) -> Arc<Pipe> {
        Arc::new(Pipe { buf: Mutex::new(VecDeque::new()), readers: AtomicU64::new(0), writers: AtomicU64::new(0), cap: AtomicU64::new(cap), writer: [AtomicU64::new(0), AtomicU64::new(0)], shut: core::sync::atomic::AtomicBool::new(false), lens: Mutex::new(None), rights: Mutex::new(VecDeque::new()), taken: AtomicU64::new(0), sock_type: AtomicU64::new(1), read_timeout_ms: AtomicU64::new(0), write_timeout_ms: AtomicU64::new(0), pass_cred: AtomicBool::new(false), senders: Mutex::new(senders::Senders::default()) })
    }

    /// Empty pipe in packet mode: every [`Pipe::push_packet`] is read back as one message.
    /// The key threads waiting for this pipe watch (`waitkey`).
    pub fn key(&self) -> crate::waitkey::Key {
        crate::waitkey::Key::at(self)
    }

    /// Something a waiter looks at changed – bytes, room, an end closed or shut down: its
    /// waiters look again. Call it after the change. Everything in this file that changes the
    /// buffer does; who changes the counts of open ends (`readers`, `writers`) calls it himself.
    pub fn changed(&self, src: crate::kernspeed::Src) {
        self.key().changed(src);
    }

    pub fn packets(cap: u64) -> Arc<Pipe> {
        let p = Pipe::with_capacity(cap);
        *p.lens.lock() = Some(VecDeque::new());
        p
    }

    /// Packet mode: append the whole message or nothing (`false`: no room or no memory).
    pub fn push_packet(&self, data: &[u8]) -> bool {
        let mut b = self.buf.lock();
        let mut lens = self.lens.lock();
        let Some(lens) = lens.as_mut() else { return false };
        if b.len() as u64 + data.len() as u64 > self.capacity() || data.len() > u32::MAX as usize {
            return false;
        }
        if crate::heap::fallible(|| b.try_reserve(data.len()).and(lens.try_reserve(1))).is_err() {
            return false;
        }
        b.extend(data);
        lens.push_back(data.len() as u32);
        self.changed(crate::kernspeed::Src::PipeIn);
        true
    }

    /// Take what one `read` of at most `max` bytes gets: up to `max` bytes of a stream, or the
    /// next message in packet mode (cut to `max`, the rest of it dropped). `buf` is this pipe's
    /// locked buffer. `None` if memory for the copy is refused – then nothing was taken.
    /// Descriptors that travel with the bytes taken are closed (a plain `read` discards them; `left.rs`).
    pub fn take(&self, buf: &mut VecDeque<u8>, max: usize) -> Option<alloc::vec::Vec<u8>> {
        let out = self.take_bytes(buf, max)?;
        self.changed(crate::kernspeed::Src::PipeOut);
        let end = self.taken.fetch_add(out.len() as u64, Ordering::SeqCst) + out.len() as u64;
        self.senders.lock().read_to(end);
        let mut r = self.rights.lock();
        while r.front().is_some_and(|e| e.0 < end) {
            later(r.pop_front().map(|e| e.1).unwrap_or_default());
        }
        Some(out)
    }

    /// `recvmsg` of a stream: like [`Pipe::take`], but the descriptors that travel with the first byte
    /// come along, and the read stops before the next byte that carries descriptors. With `SO_PASSCRED`
    /// also who wrote the bytes; the read stops where another process's begin.
    pub fn take_with_rights(&self, buf: &mut VecDeque<u8>, max: usize) -> Option<Taken> {
        let start = self.taken.load(Ordering::SeqCst);
        let asked = self.pass_cred.load(Ordering::Relaxed);
        let (sender, same) = if asked { self.senders.lock().of(start) } else { (None, None) };
        let mut r = self.rights.lock();
        let mut limit = same.map_or(max, |n| max.min(n as usize));
        let mut i = 0;
        if r.front().is_some_and(|e| e.0 == start) {
            i = 1;
        }
        if let Some(next) = r.get(i) {
            limit = limit.min((next.0 - start) as usize);
        }
        let out = self.take_bytes(buf, limit)?;
        self.changed(crate::kernspeed::Src::PipeOut);
        self.taken.fetch_add(out.len() as u64, Ordering::SeqCst);
        self.senders.lock().read_to(start + out.len() as u64);
        let fds = if i == 1 { r.pop_front().map(|e| e.1).unwrap_or_default() } else { alloc::vec::Vec::new() };
        Some(Taken { data: out, fds, sender: asked.then_some(sender) })
    }

    /// Whether a Unix socket travels in this direction (a descriptor sent but not yet received).
    pub fn carries_sockets(&self) -> bool {
        use crate::proc::FdKind;
        self.rights.lock().iter().any(|(_, fds)| fds.iter().any(|d| matches!(d.kind, FdKind::UnixConn(..) | FdKind::UnixSock(_))))
    }

    /// Append like [`Pipe::push`]; `fds` travel with the first byte. On error the descriptors come back.
    pub fn push_with_rights(&self, data: &[u8], fds: alloc::vec::Vec<crate::proc::Fd>) -> Result<usize, (PushError, alloc::vec::Vec<crate::proc::Fd>)> {
        let mut b = self.buf.lock();
        let at = self.taken.load(Ordering::SeqCst) + b.len() as u64;
        let mut r = self.rights.lock();
        if crate::heap::fallible(|| r.try_reserve(1)).is_err() {
            return Err((PushError::NoMemory, fds));
        }
        match self.push_locked(&mut b, data) {
            // (the last reader closed after the caller looked: `reader_gone` found nothing, or finds this)
            Ok(n) if self.readers.load(Ordering::SeqCst) == 0 => {
                later(fds);
                Ok(n)
            }
            Ok(n) => {
                r.push_back((at, fds));
                Ok(n)
            }
            Err(e) => Err((e, fds)),
        }
    }

    /// How many bytes the next read of at most `max` bytes gets: the reader's memory for them is made ready
    /// before they are taken (`AddrSpace::ready_to_write`), else they would be lost.
    pub fn next_read(&self, buf: &VecDeque<u8>, max: usize) -> usize {
        let whole = self.lens.lock().as_ref().and_then(|l| l.front().map(|&n| n as usize));
        whole.unwrap_or(buf.len()).min(max)
    }

    fn take_bytes(&self, buf: &mut VecDeque<u8>, max: usize) -> Option<alloc::vec::Vec<u8>> {
        let mut lens = self.lens.lock();
        let Some(lens) = lens.as_mut() else { return Pipe::pull(buf, max) };
        let whole = lens.front().map_or(buf.len(), |&l| l as usize);
        let out = Pipe::pull(buf, max.min(whole))?;
        buf.drain(..whole - out.len());
        lens.pop_front();
        Some(out)
    }

    /// Unix socket: what is written next is `who`'s (under the process lock, right before the write).
    /// `false`: no memory to note it.
    pub fn sent_by(&self, who: crate::uds::Peer) -> bool {
        let b = self.buf.lock();
        let at = self.taken.load(Ordering::SeqCst) + b.len() as u64;
        self.senders.lock().note(at, who)
    }

    /// Unix socket: remember who writes into this direction (see `uds.rs`).
    pub fn set_writer(&self, who: crate::uds::Peer) {
        self.writer[1].store((who.uid as u64) << 32 | who.gid as u64, Ordering::Relaxed);
        self.writer[0].store(who.pid, Ordering::Relaxed);
    }

    /// Unix socket: who writes into this direction, if it was recorded.
    pub fn writer(&self) -> Option<crate::uds::Peer> {
        let (pid, ids) = (self.writer[0].load(Ordering::Relaxed), self.writer[1].load(Ordering::Relaxed));
        (pid != 0).then_some(crate::uds::Peer { pid, uid: (ids >> 32) as u32, gid: ids as u32 })
    }

    /// One reading end less (the caller tells the waiters: [`Pipe::changed`]). With the last one, descriptors
    /// still on their way to it are closed (`left.rs`), as on Linux – the writer may stay for long, and the other
    /// ends of what it sent would wait with it. The bytes stay: nobody reads them, they go with the pipe.
    pub fn reader_gone(&self) {
        if self.readers.fetch_sub(1, Ordering::SeqCst) == 1 {
            let on_the_way = core::mem::take(&mut *self.rights.lock());
            on_the_way.into_iter().for_each(|(_, fds)| later(fds));
        }
    }

    /// Shut this direction down (see `shut`).
    pub fn shut_down(&self) {
        self.shut.store(true, Ordering::SeqCst);
        self.changed(crate::kernspeed::Src::PipeEnd);
    }

    /// Whether nobody will write any more: no writing end is open, or the direction was shut down.
    pub fn write_closed(&self) -> bool {
        self.writers.load(Ordering::SeqCst) == 0 || self.shut.load(Ordering::SeqCst)
    }

    /// Whether nobody reads any more: no reading end is open, or the direction was shut down.
    pub fn read_closed(&self) -> bool {
        self.readers.load(Ordering::SeqCst) == 0 || self.shut.load(Ordering::SeqCst)
    }

    /// Capacity in bytes.
    pub fn capacity(&self) -> u64 {
        self.cap.load(Ordering::Relaxed)
    }

    /// Change the capacity (rounded up to a page). Returns the new capacity, or `None` if more
    /// bytes are buffered than would fit.
    pub fn set_capacity(&self, bytes: u64) -> Option<u64> {
        let cap = bytes.max(PIPE_MIN).div_ceil(4096) * 4096;
        let b = self.buf.lock();
        if b.len() as u64 > cap {
            return None;
        }
        self.cap.store(cap, Ordering::Relaxed);
        self.changed(crate::kernspeed::Src::PipeEnd);
        Some(cap)
    }

    /// Whether a writer would get at least [`PIPE_BUF`] bytes in (what `poll` reports as writable).
    pub fn writable(&self) -> bool {
        let len = self.buf.lock().len() as u64;
        let cap = self.capacity();
        cap.saturating_sub(len) >= (PIPE_BUF as u64).min(cap)
    }

    /// Take up to `max` bytes out of the front of the queue (in bulk); `None` if memory for the
    /// copy is refused – then nothing was taken.
    pub fn pull(buf: &mut VecDeque<u8>, max: usize) -> Option<alloc::vec::Vec<u8>> {
        let k = max.min(buf.len());
        let mut out = crate::mem::try_with_capacity(k)?;
        let (front, back) = buf.as_slices();
        let first = k.min(front.len());
        out.extend_from_slice(&front[..first]);
        out.extend_from_slice(&back[..k - first]);
        buf.drain(..k);
        Some(out)
    }

    /// Bytes that fit until it is full.
    pub fn room(&self) -> usize {
        usize::try_from(self.capacity()).unwrap_or(usize::MAX).saturating_sub(self.buf.lock().len())
    }

    /// Gets the memory for `n` more bytes now, so that [`Pipe::put`] cannot fail for want of it. `false`: refused.
    pub fn reserve(&self, n: usize) -> bool {
        crate::heap::fallible(|| self.buf.lock().try_reserve(n)).is_ok()
    }

    /// Appends all of `data`. Whoever moves bytes looked for [`room`](Pipe::room) before taking them from somewhere: was
    /// another writer faster since, the pipe holds more than its capacity for a while, and nothing is lost.
    pub fn put(&self, data: &[u8]) {
        self.buf.lock().extend(data);
        self.changed(crate::kernspeed::Src::PipeIn);
    }

    /// Puts back to the front what was taken there and could not be used.
    pub fn give_back(&self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let mut b = self.buf.lock();
        b.extend(data);
        b.rotate_right(data.len());
        self.taken.fetch_sub(data.len() as u64, Ordering::SeqCst);
        drop(b);
        self.changed(crate::kernspeed::Src::PipeIn);
    }

    /// A copy of the first up to `max` bytes, which stay. `None`: no memory for it.
    pub fn look(&self, max: usize) -> Option<alloc::vec::Vec<u8>> {
        let b = self.buf.lock();
        let mut out = crate::mem::try_with_capacity(max.min(b.len()))?;
        out.extend(b.iter().take(max));
        Some(out)
    }

    /// Append as much of `data` as fits and return that count (never 0 for non-empty data).
    pub fn push(&self, data: &[u8]) -> Result<usize, PushError> {
        let mut b = self.buf.lock();
        self.push_locked(&mut b, data)
    }

    fn push_locked(&self, b: &mut VecDeque<u8>, data: &[u8]) -> Result<usize, PushError> {
        // packet mode (a SOCK_SEQPACKET or SOCK_DGRAM pair): every write is one whole message
        let mut lens = self.lens.lock();
        if let Some(sizes) = lens.as_mut() {
            if data.len() as u64 > self.capacity() || data.len() > u32::MAX as usize {
                return Err(PushError::TooBig);
            }
            if b.len() as u64 + data.len() as u64 > self.capacity() {
                return Err(PushError::Full);
            }
            if crate::heap::fallible(|| b.try_reserve(data.len()).and(sizes.try_reserve(1))).is_err() {
                return Err(PushError::NoMemory);
            }
            b.extend(data);
            sizes.push_back(data.len() as u32);
            drop(lens);
            self.changed(crate::kernspeed::Src::PipeIn);
            return Ok(data.len());
        }
        drop(lens);
        let room = self.capacity().saturating_sub(b.len() as u64) as usize;
        let n = room.min(data.len());
        if n == 0 && !data.is_empty() || data.len() <= PIPE_BUF && n < data.len() {
            return Err(PushError::Full);
        }
        if crate::heap::fallible(|| b.try_reserve(n)).is_err() {
            return Err(PushError::NoMemory);
        }
        // from a slice the queue copies in bulk
        b.extend(&data[..n]);
        self.changed(crate::kernspeed::Src::PipeIn);
        Ok(n)
    }
}

/// What travels in a direction that ends is closed later, never in here (`left.rs`).
impl Drop for Pipe {
    fn drop(&mut self) {
        for (_, fds) in core::mem::take(self.rights.get_mut()) {
            later(fds);
        }
    }
}
