//! `splice`, `tee`, `vmsplice` and `sendfile`: bytes go from one descriptor to another, or between a pipe and the
//! caller's memory, without the program reading and writing them. Rust's `io::copy`, Go, `cat` and `pv` ask for it
//! first. On Linux pages change hands; here the kernel copies the bytes once itself. A program sees no difference: the
//! same answers as Linux 6.18, down to the order of the checks.
//!
//! No byte is lost and none comes twice: what goes into a pipe is taken only after room for it was found and its
//! memory is there, what the target of a pipe did not take goes back to the pipe's front.

use super::*;
use crate::memfd::MemObj;
use crate::ofile::{write_only, MemFile, OpenFile};

const SPLICE_F_NONBLOCK: u64 = 2;
/// `SPLICE_F_MOVE`, `_NONBLOCK`, `_MORE`, `_GIFT`: only the second changes anything here.
const KNOWN: u64 = 0xf;
/// Most bytes one call moves (the caller asks again for the rest).
const MOST: usize = 256 << 10;

/// Where bytes come from.
enum Source {
    Pipe(Arc<Pipe>),
    Unix(Arc<Pipe>),
    Inet(usize),
    File(Arc<OpenFile>),
    /// A memory object, or a large file of a disk that is read in pages.
    Pages(Arc<MemObj>, Arc<MemFile>),
    Zero,
}

/// Where they go.
enum Target {
    Pipe(Arc<Pipe>),
    File(Arc<OpenFile>),
    /// What [`write_bytes`] finds behind the descriptor.
    Other,
}

fn source(d: &Fd) -> Result<Source, i64> {
    match &d.kind {
        FdKind::PipeR(p) => Ok(Source::Pipe(p.clone())),
        FdKind::PipeW(_) => Err(-EBADF),
        FdKind::Fifo(e) => e.reads().map(|p| Source::Pipe(p.clone())).ok_or(-EBADF),
        FdKind::UnixConn(rx, _) => Ok(Source::Unix(rx.clone())),
        FdKind::Sock(h) => Ok(Source::Inet(h.0)),
        FdKind::File { .. } if write_only(d) => Err(-EBADF),
        FdKind::File { of, .. } => Ok(Source::File(of.clone())),
        FdKind::Mem(m, at) => Ok(Source::Pages(m.clone(), at.clone())),
        FdKind::Zero => Ok(Source::Zero),
        _ => Err(-EINVAL),
    }
}

fn target(d: &Fd) -> Result<Target, i64> {
    match &d.kind {
        FdKind::PipeW(p) => Ok(Target::Pipe(p.clone())),
        FdKind::Fifo(e) => e.writes().map(|p| Target::Pipe(p.clone())).ok_or(-EBADF),
        FdKind::PipeR(_) | FdKind::File { write: false, .. } | FdKind::Dir(_) => Err(-EBADF),
        FdKind::File { append: true, .. } => Err(-EINVAL),
        FdKind::File { of, .. } => Ok(Target::File(of.clone())),
        _ => Ok(Target::Other),
    }
}

/// The descriptor `fd` and whether it does not wait (`O_NONBLOCK`).
fn end<T>(fd: u64, what: fn(&Fd) -> Result<T, i64>) -> Result<(T, bool), i64> {
    with(|p| p.fd(fd).map(|d| what(d).map(|e| (e, d.flags & 0x800 != 0)))).flatten().unwrap_or(Err(-EBADF))
}

/// The offset a program keeps itself.
fn offset(at: u64) -> Result<u64, i64> {
    get(at, 8).and_then(|b| crate::le::u64_at(&b, 0)).ok_or(-EFAULT)
}

fn keep(at: u64, to: u64, moved: usize) -> Res {
    Res::Val(if put(at, &to.to_le_bytes()) { moved as i64 } else { -EFAULT })
}

/// Nothing to do now: wait for what comes after `seen`, or say so.
fn later(nonblock: bool, seen: crate::waitkey::Seen) -> Res {
    if nonblock { Res::Val(-EAGAIN) } else { Res::Block(Wait::Net(seen)) }
}

/// A pipe nobody reads any more.
fn broken() -> Res {
    with(|p| p.pending |= 1 << (crate::signal::SIGPIPE - 1));
    Res::Val(-EPIPE)
}

impl Source {
    /// Whether it has a position.
    fn seeks(&self) -> bool {
        matches!(self, Source::File(_) | Source::Pages(..))
    }

    fn pos(&self) -> u64 {
        match self {
            Source::File(of) => of.pos(),
            Source::Pages(_, at) => at.pos.load(Ordering::SeqCst),
            _ => 0,
        }
    }

    fn set_pos(&self, to: u64) {
        match self {
            Source::File(of) => of.set_pos(to),
            Source::Pages(_, at) => at.pos.store(to, Ordering::SeqCst),
            _ => {}
        }
    }

    /// Up to `n` bytes, from `at` on where there are positions. Empty: the end. `Err`: what the call answers.
    fn read(&self, at: u64, n: usize, nonblock: bool) -> Result<Vec<u8>, Res> {
        let bytes = match self {
            Source::File(of) => of.bytes(at, n),
            Source::Pages(m, _) => m.read(at, n),
            Source::Zero => crate::mem::try_vec(n).ok_or(-ENOMEM),
            Source::Inet(id) => return inet(*id, n, nonblock),
            Source::Pipe(p) | Source::Unix(p) => return queued(p, n, nonblock),
        };
        bytes.map_err(Res::Val)
    }
}

/// What a socket of the internet has received.
fn inet(id: usize, n: usize, nonblock: bool) -> Result<Vec<u8>, Res> {
    use crate::socket::Recv;
    let seen = crate::socket::gen(id);
    let r = crate::socket::recv(id, n, false);
    let waits = matches!(r, Recv::Wait) && !nonblock && !crate::socket::is_nonblock(id);
    if waits {
        return Err(sock_wait(id, false, seen, -EAGAIN));
    }
    sock_done(id, false, Res::Keep);
    match r {
        Recv::Data(d, _) => Ok(d),
        Recv::Eof => Ok(Vec::new()),
        Recv::Err(e) => Err(Res::Val(e)),
        Recv::Wait => Err(Res::Val(-EAGAIN)),
    }
}

/// What waits in a pipe or in one direction of a Unix socket.
fn queued(p: &Pipe, n: usize, nonblock: bool) -> Result<Vec<u8>, Res> {
    let (seen, limit) = (p.key().seen(), p.read_timeout_ms.load(Ordering::Relaxed));
    let mut b = p.buf.lock();
    if !b.is_empty() {
        let bytes = p.take(&mut b, n).ok_or(Res::Val(-ENOMEM));
        drop(b);
        if limit != 0 {
            poll_done();
        }
        return bytes;
    }
    if p.write_closed() {
        return Ok(Vec::new());
    }
    drop(b);
    Err(if limit != 0 && !nonblock { timed(limit, seen) } else { later(nonblock, seen) })
}

/// Bytes go into the pipe `to`.
fn fill(from: &Source, at: u64, to: &Pipe, len: usize, nonblock: (bool, bool)) -> Res {
    if at != 0 && !from.seeks() {
        return Res::Val(-EINVAL);
    }
    let start = match at {
        0 => from.pos(),
        at => match offset(at) {
            Ok(v) => v,
            Err(e) => return Res::Val(e),
        },
    };
    let seen = to.key().seen();
    if to.read_closed() {
        return broken();
    }
    let n = len.min(MOST).min(to.room());
    if n == 0 {
        return later(nonblock.1, seen);
    }
    if !to.reserve(n) {
        return Res::Val(-ENOMEM);
    }
    let bytes = match from.read(start, n, nonblock.0) {
        Ok(b) => b,
        Err(r) => return r,
    };
    to.put(&bytes);
    let (moved, end) = (bytes.len(), start + bytes.len() as u64);
    if at != 0 {
        return keep(at, end, moved);
    }
    from.set_pos(end);
    Res::Val(moved as i64)
}

/// Bytes go from one pipe to another; `stays`: they stay in the first, too (`tee`).
fn between(from: &Pipe, to: &Pipe, len: usize, nonblock: bool, stays: bool) -> Res {
    loop {
        let (news, space) = (from.key().seen(), to.key().seen());
        let have = from.buf.lock().len();
        if have == 0 {
            return if from.write_closed() { Res::Val(0) } else { later(nonblock, news) };
        }
        if to.read_closed() {
            return broken();
        }
        let n = len.min(MOST).min(have).min(to.room());
        if n == 0 {
            return later(nonblock, space);
        }
        if !to.reserve(n) {
            return Res::Val(-ENOMEM);
        }
        let bytes = if stays { from.look(n) } else { from.take(&mut from.buf.lock(), n) };
        let Some(bytes) = bytes else { return Res::Val(-ENOMEM) };
        // (nothing: somebody else read it meanwhile)
        if !bytes.is_empty() {
            to.put(&bytes);
            return Res::Val(bytes.len() as i64);
        }
    }
}

/// Bytes go out of the pipe `from` to the descriptor `fd`.
fn drain(from: &Pipe, fd: u64, to: &Target, at: u64, len: usize, nonblock: bool) -> Res {
    let file = match (to, at) {
        (_, 0) => None,
        (Target::File(of), at) => match offset(at) {
            Ok(start) => Some((of, start)),
            Err(e) => return Res::Val(e),
        },
        _ => return Res::Val(-EINVAL),
    };
    let bytes = match queued(from, len.min(MOST), nonblock) {
        Ok(b) if b.is_empty() => return Res::Val(0),
        Ok(b) => b,
        Err(r) => return r,
    };
    let r = match &file {
        Some((of, start)) => write_at(of, *start, &bytes),
        None => write_bytes(fd, &bytes),
    };
    let taken = if let Res::Val(n @ 1..) = r { n as usize } else { 0 };
    from.give_back(&bytes[taken.min(bytes.len())..]);
    match file {
        Some((_, start)) if taken > 0 => keep(at, start + taken as u64, taken),
        _ => r,
    }
}

/// A write at `at`, whatever the position of the descriptor: through a description of its own.
fn write_at(of: &Arc<OpenFile>, at: u64, data: &[u8]) -> Res {
    let most = with(|p| p.g.rlim.weich(crate::rlimit::FSIZE)).unwrap_or(crate::rlimit::INF);
    let Some(n) = crate::rlimit::regel::schreiben_kuerzen(most, at, data.len()) else {
        with(|p| p.pending |= 1 << (25 - 1)); // SIGXFSZ
        return Res::Val(-EFBIG);
    };
    let own = of.again();
    own.set_pos(at);
    Res::Val(write_file(&own, false, &data[..n]).map_or_else(|e| e, |()| n as i64))
}

pub(super) fn sys_splice([from, at_from, to, at_to, len, flags]: [u64; 6]) -> Res {
    if len == 0 {
        return Res::Val(0);
    }
    if flags & !KNOWN != 0 {
        return Res::Val(-EINVAL);
    }
    let ((source, waits_not), (target, full_not)) = match (end(from, source), end(to, target)) {
        (Ok(s), Ok(t)) => (s, t),
        (Err(e), _) if e == -EBADF => return Res::Val(e),
        (_, Err(e)) | (Err(e), _) => return Res::Val(e),
    };
    let (now, len) = (flags & SPLICE_F_NONBLOCK != 0, usize::try_from(len).unwrap_or(usize::MAX));
    match (&source, &target) {
        (Source::Pipe(_), Target::Pipe(_)) if at_from != 0 || at_to != 0 => Res::Val(-ESPIPE),
        (Source::Pipe(a), Target::Pipe(b)) if Arc::ptr_eq(a, b) => Res::Val(-EINVAL),
        (Source::Pipe(a), Target::Pipe(b)) => between(a, b, len, now || waits_not || full_not, false),
        (Source::Pipe(_), _) if at_from != 0 => Res::Val(-ESPIPE),
        (Source::Pipe(a), _) => drain(a, to, &target, at_to, len, now || waits_not),
        (_, Target::Pipe(_)) if at_to != 0 => Res::Val(-ESPIPE),
        (_, Target::Pipe(b)) => fill(&source, at_from, b, len, (now || waits_not, now || full_not)),
        _ => Res::Val(-EINVAL),
    }
}

pub(super) fn sys_tee(from: u64, to: u64, len: u64, flags: u64) -> Res {
    if flags & !KNOWN != 0 {
        return Res::Val(-EINVAL);
    }
    if len == 0 {
        return Res::Val(0);
    }
    match (end(from, source), end(to, target)) {
        (Ok((Source::Pipe(a), x)), Ok((Target::Pipe(b), y))) if !Arc::ptr_eq(&a, &b) => {
            let len = usize::try_from(len).unwrap_or(usize::MAX);
            between(&a, &b, len, flags & SPLICE_F_NONBLOCK != 0 || x || y, true)
        }
        (Err(e), _) | (_, Err(e)) if e == -EBADF => Res::Val(e),
        _ => Res::Val(-EINVAL),
    }
}

/// Memory of the caller goes into a pipe, or – at the end that is read – what is in it into the caller's memory.
pub(super) fn sys_vmsplice(fd: u64, vec: u64, count: u64, flags: u64) -> Res {
    if flags & !KNOWN != 0 {
        return Res::Val(-EINVAL);
    }
    let now = flags & SPLICE_F_NONBLOCK != 0;
    let to = match (end(fd, source), end(fd, target)) {
        (_, Ok((Target::Pipe(p), _))) => p,
        (Ok((Source::Pipe(p), _)), _) => {
            let empty = p.buf.lock().is_empty() && !p.write_closed();
            return if now && empty { Res::Val(-EAGAIN) } else { sys_readv(fd, vec, count) };
        }
        _ => return Res::Val(-EBADF),
    };
    let parts = iov(vec, count);
    if parts.iter().all(|p| p.1 == 0) {
        return Res::Val(0);
    }
    let seen = to.key().seen();
    if to.read_closed() {
        return broken();
    }
    let room = to.room().min(MOST);
    if room == 0 {
        return later(now, seen);
    }
    if !to.reserve(room) {
        return Res::Val(-ENOMEM);
    }
    let mut done = 0;
    for (at, n) in parts {
        let n = (room - done).min(usize::try_from(n).unwrap_or(usize::MAX));
        let Some(bytes) = get(at, n) else {
            return Res::Val(if done == 0 { -EFAULT } else { done as i64 });
        };
        to.put(&bytes);
        done += n;
    }
    Res::Val(done as i64)
}

/// `sendfile`: from a file or memory object to anything that is written.
pub(super) fn sys_sendfile(to: u64, from: u64, at: u64, count: u64) -> Res {
    let source = match end(from, source) {
        Ok((s, _)) if s.seeks() || matches!(s, Source::Zero) => s,
        Ok(_) => return Res::Val(-EINVAL),
        Err(e) => return Res::Val(e),
    };
    // with a pointer the file is read from there, the pointer moves and the position of the descriptor stays
    let start = match at {
        0 => source.pos(),
        at => match offset(at) {
            Ok(v) => v,
            Err(e) => return Res::Val(e),
        },
    };
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    // what is held in memory is lent, not copied
    let held = match &source {
        Source::File(of) => of.held(),
        _ => None,
    };
    let sent = match held {
        Some(all) => {
            let from = usize::try_from(start).unwrap_or(usize::MAX).min(all.len());
            let n = count.min(1 << 24).min(all.len() - from);
            if n == 0 { Res::Val(0) } else { write_bytes(to, &all[from..from + n]) }
        }
        None => match source.read(start, count.min(MOST), true) {
            Ok(b) if b.is_empty() => Res::Val(0),
            Ok(b) => write_bytes(to, &b),
            Err(r) => r,
        },
    };
    match sent {
        Res::Val(n @ 1..) if at != 0 => keep(at, start + n as u64, n as usize),
        Res::Val(n @ 1..) => {
            source.set_pos(start + n as u64);
            Res::Val(n)
        }
        r => r,
    }
}
