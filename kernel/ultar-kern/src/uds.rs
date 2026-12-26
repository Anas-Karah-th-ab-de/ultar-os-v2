//! Unix sockets and the file system: the node a bound socket has in the file tree, who may connect,
//! and who the peer is (`SO_PEERCRED`).
//!
//! * `bind` to a path creates a node of type socket there (mode `0777 & ~umask`, owned by the
//!   binder); a path that exists is `EADDRINUSE`. The node stays when the socket closes – as on
//!   Linux a server removes a stale node with `unlink` before it binds again.
//! * `connect` needs the node to exist (`ENOENT`), to be a socket with a listener
//!   (`ECONNREFUSED`), and write permission on it (`EACCES`, see `perm.rs`).
//! * Each end of a connection knows the process id, effective user id and group id its peer had
//!   when the connection was made: the connector's at `connect`, the listener's at `bind`.
//! * Abstract names (leading NUL) have no node and no permission check; they are resolved in the
//!   caller's file tree view as before, so a cell cannot reach the abstract sockets of its host.

use crate::fs;
use crate::isolation::path::{parent, Loc};
use crate::perm;
use crate::pipe::Pipe;
use crate::proc::{FdKind, UnixState};
use crate::syscall::with;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const EPERM: i64 = 1;
const ENOENT: i64 = 2;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;
const ENOSPC: i64 = 28;
const EROFS: i64 = 30;
const ENOTSOCK: i64 = 88;
const ENOPROTOOPT: i64 = 92;
const EADDRINUSE: i64 = 98;
const ENOTCONN: i64 = 107;
const ECONNREFUSED: i64 = 111;
const SOL_SOCKET: u64 = 1;
/// Size of `struct ucred`.
pub const UCRED: usize = 12;

/// Identity of the process at one end of a connection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Peer {
    /// Kernel-wide number of the thread group.
    pub pid: u64,
    /// Effective user id.
    pub uid: u32,
    /// Effective group id.
    pub gid: u32,
}

/// Identity of the calling process.
pub fn me() -> Peer {
    with(|p| {
        // a cell's root is not root towards the other end of a socket (SA-3b N-10)
        let c = p.g.iso.outward_cred();
        Peer { pid: p.tgid, uid: c.euid(), gid: c.egid() }
    }).unwrap_or(Peer { pid: 0, uid: 0, gid: 0 })
}

/// Mark both directions of a fresh connection: `ours` is what the caller writes to, `theirs` what
/// the other end (identity `other`) writes to.
pub fn mark(ours: &Pipe, theirs: &Pipe, other: Peer) {
    ours.set_writer(me());
    theirs.set_writer(other);
}

/// `bind` to a path: create the socket node. Nothing to do for an abstract name.
pub fn bind_node(loc: &Loc, abstract_name: bool) -> Result<(), i64> {
    if abstract_name {
        return Ok(());
    }
    if perm::of(&loc.host).is_some() {
        return Err(-EADDRINUSE);
    }
    if loc.read_only {
        return Err(-EROFS);
    }
    // a cell must not add entries to the kernel's own trees (they are shared by every view)
    if loc.confined && ["/proc", "/dev"].iter().any(|d| crate::isolation::mount::below(&loc.host, d).is_some()) {
        return Err(-EPERM);
    }
    if !matches!(fs::stat(&parent(&loc.host)), Some((1, _))) {
        return Err(-ENOENT);
    }
    perm::may_create(&loc.host)?;
    // the node is an empty entry of the RAM layer (also below a directory on disk: it is not
    // meant to outlive a restart), subject to the quota of its tree
    if !crate::isolation::tmpfs::store(&loc.host, Arc::new(Vec::new())) {
        return Err(-ENOSPC);
    }
    perm::created(&loc.host, perm::S_IFSOCK, 0o777);
    crate::ftime::touch(&loc.host);
    crate::ftime::beside(&loc.host);
    crate::notify::made(&loc.host, false);
    Ok(())
}

/// `listen`: from now on who connects comes in. A socket without a name cannot (`EINVAL`).
pub fn listen(s: &crate::proc::UnixSocket) -> i64 {
    if !matches!(&*s.lock(), UnixState::Listening(..)) {
        return -EINVAL;
    }
    s.open.store(true, Ordering::SeqCst);
    0
}

/// The address `bind` was given, as `getsockname` tells it: a path ends with its zero, a name without a node (it begins
/// with one) is told as it was given.
pub fn address(given: &[u8]) -> alloc::vec::Vec<u8> {
    match given.get(2..).filter(|path| path.first() != Some(&0)).map(|path| path.iter().position(|&c| c == 0).unwrap_or(path.len())) {
        Some(end) => [&given[..2 + end], &[0]].concat(),
        None => given.to_vec(),
    }
}

/// `connect` to a path: the node must be a socket the caller may write to.
pub fn connect_node(loc: &Loc, abstract_name: bool) -> Result<(), i64> {
    if abstract_name {
        return Ok(());
    }
    match perm::of(&loc.host) {
        None => Err(-ENOENT),
        Some(a) if a.mode & perm::S_IFMT != perm::S_IFSOCK => Err(-ECONNREFUSED),
        Some(_) => perm::check(&loc.host, perm::W),
    }
}

/// `SO_RCVTIMEO`.
pub const SO_RCVTIMEO: u64 = 20;
/// `SO_SNDTIMEO`.
pub const SO_SNDTIMEO: u64 = 21;

/// `SO_PASSCRED`.
const SO_PASSCRED: u64 = 16;

/// A Unix or netlink socket.
enum Socket {
    /// Connected: the direction it reads, the one it writes.
    Conn(Arc<Pipe>, Arc<Pipe>),
    Open(Arc<crate::proc::UnixSocket>),
    /// The queue of a netlink socket.
    Queue(Arc<Pipe>),
}

/// The socket `fd`; `None`: another descriptor.
fn socket(fd: u64) -> Option<Socket> {
    let found = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixConn(rx, tx)) => Some(Socket::Conn(rx.clone(), tx.clone())),
        Some(FdKind::UnixSock(s)) => Some(Socket::Open(s.clone())),
        Some(FdKind::PipeR(p)) => Some(Socket::Queue(p.clone())),
        _ => None,
    })??;
    // (the reading end of a pipe looks the same)
    let pipe = matches!(found, Socket::Queue(_)) && !crate::devices::events::is_event_fd(fd) && crate::rtnl::route_fd(fd).is_none();
    (!pipe).then_some(found)
}

/// Calls `f` with the timeout (`send`: `SO_SNDTIMEO`, else `SO_RCVTIMEO`; milliseconds, 0 = none) of
/// the Unix or netlink socket `fd`; `None`: another descriptor.
fn timeout_of<R>(fd: u64, send: bool, f: impl FnOnce(&AtomicU64) -> R) -> Option<R> {
    Some(match (socket(fd)?, send) {
        // (a request to the kernel is answered at once: the time to send never runs)
        (Socket::Conn(rx, _) | Socket::Queue(rx), false) => f(&rx.read_timeout_ms),
        (Socket::Conn(_, tx) | Socket::Queue(tx), true) => f(&tx.write_timeout_ms),
        (Socket::Open(s), _) => f(&s.timeouts[usize::from(send)]),
    })
}

/// Calls `f` with `SO_PASSCRED` of the Unix or netlink socket `fd`; `None`: another descriptor.
fn pass_cred_of<R>(fd: u64, f: impl FnOnce(&AtomicBool) -> R) -> Option<R> {
    Some(match socket(fd)? {
        Socket::Conn(rx, _) | Socket::Queue(rx) => f(&rx.pass_cred),
        Socket::Open(s) => f(&s.pass_cred),
    })
}

/// Whether what the netlink socket `fd` receives comes with the credentials of its sender (`recvmsg`).
pub fn kernel_cred(fd: u64) -> bool {
    matches!(socket(fd), Some(Socket::Queue(q)) if q.pass_cred.load(Ordering::Relaxed))
}

/// `setsockopt` of what this module acts on, on a Unix or netlink socket. `None`: another option or
/// descriptor.
///
/// * The timeouts (a `timeval`, rounded up to whole milliseconds; 0 = wait without limit): a blocking
///   read, `accept` or write that waited that long ends with `EAGAIN`, or with what it moved until then,
///   as on Linux – the bus relies on both: its client greets a broker that may be going away, its broker
///   writes to a client that may not read.
/// * `SO_PASSCRED`: `recvmsg` tells who sent what it gives (`scm.rs`).
pub fn setsockopt(fd: u64, level: u64, opt: u64, val: u64, len: u64) -> Option<i64> {
    match (level, opt) {
        (SOL_SOCKET, SO_RCVTIMEO | SO_SNDTIMEO) => match timeval_ms(val, len) {
            Ok(ms) => timeout_of(fd, opt == SO_SNDTIMEO, |t| t.store(ms, Ordering::Relaxed)).map(|()| 0),
            Err(e) => timeout_of(fd, false, |_| e),
        },
        (SOL_SOCKET, SO_PASSCRED) => {
            let on = if len < 4 { Err(-EINVAL) } else { crate::syscall::get(val, 4).map(|v| v.iter().any(|b| *b != 0)).ok_or(-EFAULT) };
            pass_cred_of(fd, |c| match on {
                Ok(on) => {
                    c.store(on, Ordering::Relaxed);
                    0
                }
                Err(e) => e,
            })
        }
        _ => None,
    }
}

/// What a connection takes over from the sockets it came from: `own`, that called `connect`, reads
/// `from_them` and writes `to_them`, which the listener's end reads.
pub fn inherit(own: &crate::proc::UnixSocket, listener: &crate::proc::UnixSocket, from_them: &Pipe, to_them: &Pipe) {
    from_them.read_timeout_ms.store(own.timeouts[0].load(Ordering::Relaxed), Ordering::Relaxed);
    to_them.write_timeout_ms.store(own.timeouts[1].load(Ordering::Relaxed), Ordering::Relaxed);
    from_them.pass_cred.store(own.pass_cred.load(Ordering::Relaxed), Ordering::Relaxed);
    to_them.pass_cred.store(listener.pass_cred.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// Who process `p` is to the reader of what it writes: its real ids, as Linux attaches them.
pub fn sender(p: &crate::proc::Proc) -> Peer {
    let c = p.g.iso.outward_cred();
    Peer { pid: p.tgid, uid: c.uid[0], gid: c.gid[0] }
}

/// Process `p` is about to write to `fd`: a Unix socket notes it. `false`: no memory for that.
pub fn note_writer(p: &mut crate::proc::Proc, fd: u64) -> bool {
    let who = sender(p);
    match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixConn(_, tx)) => tx.sent_by(who),
        _ => true,
    }
}

/// The `timeval` of a socket timeout in milliseconds, rounded up (0 = none; at most some 34 years,
/// so that a deadline never overflows).
pub fn timeval_ms(val: u64, len: u64) -> Result<u64, i64> {
    if len < 16 {
        return Err(-EINVAL);
    }
    let tv = crate::syscall::get(val, 16).ok_or(-EFAULT)?;
    let sec = i64::from_le_bytes(tv[0..8].try_into().unwrap_or([0; 8]));
    let usec = i64::from_le_bytes(tv[8..16].try_into().unwrap_or([0; 8]));
    if sec < 0 || !(0..1_000_000).contains(&usec) {
        return Err(-33); // EDOM, as Linux
    }
    Ok((sec as u64).saturating_mul(1000).saturating_add((usec as u64).div_ceil(1000)).min(1 << 40))
}

/// `getsockopt` of a socket timeout of `ms` milliseconds.
pub fn reply_timeval(val: u64, lenp: u64, ms: u64) -> i64 {
    let mut tv = [0u8; 16];
    tv[0..8].copy_from_slice(&(ms / 1000).to_le_bytes());
    tv[8..16].copy_from_slice(&((ms % 1000) * 1000).to_le_bytes());
    reply(val, lenp, &tv)
}

/// What `getsockopt` can tell about a Unix socket descriptor.
enum Kind {
    Connected(Option<Peer>),
    Listening,
    Unbound,
    Netlink,
}

/// The type of a Unix socket (`SOCK_STREAM` unless it is a datagram or sequenced-packet pair).
fn sock_type(fd: u64) -> u64 {
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixConn(rx, _)) => rx.sock_type.load(Ordering::Relaxed),
        _ => 1,
    })
    .unwrap_or(1)
}

fn kind_of(fd: u64) -> Option<Kind> {
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixConn(rx, _)) => Some(Kind::Connected(rx.writer())),
        Some(FdKind::UnixSock(s)) => Some(if s.open.load(Ordering::SeqCst) && matches!(&*s.lock(), UnixState::Listening(..)) { Kind::Listening } else { Kind::Unbound }),
        _ => None,
    })
    .flatten()
    .or_else(|| matches!(socket(fd), Some(Socket::Queue(_))).then_some(Kind::Netlink))
}

/// `struct ucred` of `peer` as the caller sees it: the pid in the caller's pid namespace (0 if the
/// peer is not visible there); "nobody" (`-1`) for a socket that is not connected.
fn ucred(peer: Option<Peer>) -> [u8; UCRED] {
    match peer {
        Some(p) => with(|me| ucred_for(me, p)).unwrap_or([0; UCRED]),
        None => ucred_of(0, u32::MAX, u32::MAX),
    }
}

/// `struct ucred` of `peer` as process `me` sees it: in its pid namespace and its user namespace.
pub fn ucred_for(me: &crate::proc::Proc, peer: Peer) -> [u8; UCRED] {
    let (uid, gid) = crate::isolation::idmaps::shown_in(me.g.iso.userns.as_ref(), peer.uid, peer.gid);
    ucred_of(me.link.ns().local(peer.pid).unwrap_or(0) as u32, uid, gid)
}

/// The three numbers as `struct ucred`.
pub fn ucred_of(pid: u32, uid: u32, gid: u32) -> [u8; UCRED] {
    let mut out = [0u8; UCRED];
    out[0..4].copy_from_slice(&pid.to_le_bytes());
    out[4..8].copy_from_slice(&uid.to_le_bytes());
    out[8..12].copy_from_slice(&gid.to_le_bytes());
    out
}

fn user_len(lenp: u64) -> Option<usize> {
    let b = with(|p| crate::proc::read_user(p.space(), lenp, 4)).flatten()?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn reply(val: u64, lenp: u64, data: &[u8]) -> i64 {
    let Some(room) = user_len(lenp) else { return -EFAULT };
    if room < data.len() {
        return -EINVAL;
    }
    let ok = with(|p| crate::proc::write_user(p.space(), val, data) && crate::proc::write_user(p.space(), lenp, &(data.len() as u32).to_le_bytes())).unwrap_or(false);
    if ok {
        0
    } else {
        -EFAULT
    }
}

/// `getsockname` and `getpeername` (`peer`) of a Unix socket: the name `bind` gave it, else its family alone. Programs ask
/// before they take a descriptor over: GLib's GSocket (ENOTSOCK made WebKit's processes fail to adopt their IPC socket), Rust's `peer_addr`
/// (until 26.12.2026 getpeername said yes and wrote nothing: the bridge took the launcher's files channel for no socket,
/// and no Linux or Windows program had the file window). `None`: another descriptor.
pub fn name(fd: u64, addr: u64, lenp: u64, peer: bool) -> Option<i64> {
    match kind_of(fd)? {
        Kind::Netlink => return None,
        Kind::Listening | Kind::Unbound if peer => return Some(-ENOTCONN),
        _ => {}
    }
    let Some(room) = user_len(lenp) else { return Some(-EFAULT) };
    // (the name it was bound to, whatever its node is called by now; else its family alone)
    let own = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::UnixSock(s)) if !peer => Some(s.name.lock().clone()),
        _ => None,
    });
    let name = own.flatten().filter(|n| !n.is_empty()).unwrap_or_else(|| 1u16.to_le_bytes().to_vec());
    let written = with(|p| crate::proc::write_user(p.space(), addr, &name[..room.min(name.len())]) && crate::proc::write_user(p.space(), lenp, &(name.len() as u32).to_le_bytes()));
    Some(if written == Some(true) { 0 } else { -EFAULT })
}

/// `getsockopt` on a Unix or netlink socket: `SO_PEERCRED`, and the few integer options programs ask for.
pub fn getsockopt(fd: u64, level: u64, opt: u64, val: u64, lenp: u64) -> i64 {
    let Some(kind) = kind_of(fd) else { return -ENOTSOCK };
    if level != SOL_SOCKET {
        return -ENOPROTOOPT;
    }
    if matches!(opt, SO_RCVTIMEO | SO_SNDTIMEO) {
        let ms = timeout_of(fd, opt == SO_SNDTIMEO, |t| t.load(Ordering::Relaxed)).unwrap_or(0);
        return reply_timeval(val, lenp, ms);
    }
    let number: i32 = match (opt, &kind) {
        // AF_NETLINK; its protocol and type are not kept
        (39, Kind::Netlink) => 16,
        (3 | 7 | 8 | 17 | 30 | 38, Kind::Netlink) => return -ENOPROTOOPT,
        // SO_PEERCRED
        (17, Kind::Connected(peer)) => return reply(val, lenp, &ucred(*peer)),
        (17, _) => return reply(val, lenp, &ucred(None)),
        // SO_TYPE: the type of a pair (stream, datagram, sequenced packets)
        (3, _) => sock_type(fd) as i32,
        // SO_DOMAIN (AF_UNIX); SO_ERROR, SO_PROTOCOL (0)
        (39, _) => 1,
        (4, _) | (38, _) => 0,
        (SO_PASSCRED, _) => i32::from(pass_cred_of(fd, |c| c.load(Ordering::Relaxed)).unwrap_or(false)),
        // SO_ACCEPTCONN
        (30, Kind::Listening) => 1,
        (30, _) => 0,
        // SO_SNDBUF, SO_RCVBUF: the bounded buffer of one direction
        (7, _) | (8, _) => crate::pipe::UNIX_DEFAULT as i32,
        _ => return -ENOPROTOOPT,
    };
    reply(val, lenp, &number.to_le_bytes())
}
