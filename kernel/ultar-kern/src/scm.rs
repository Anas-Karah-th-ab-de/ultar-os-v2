//! Messages on connected Unix sockets with ancillary data: `SCM_RIGHTS` (descriptors travel with the
//! bytes, as on Linux), `MSG_DONTWAIT` and `MSG_NOSIGNAL`.
//!
//! `SCM_CREDENTIALS` a sender attaches are checked as on Linux – its own process id (as its pid
//! namespace numbers it) and one of its own user and group ids, other values only with the right
//! `SET_ID` – else `EPERM`. A receiver that asked for it (`SO_PASSCRED`) gets with every `recvmsg` who sent
//! the bytes: what the sender attached, else its process id and real ids, noted by the kernel at every
//! write (`pipe/senders.rs`) – also for bytes sent before it asked, for which Linux names nobody. Bytes
//! of two senders never arrive together then.
//!
//! The descriptors of one `sendmsg` travel with its first byte. A `recvmsg` that reads that byte gets
//! them as new descriptors; it never reads past the next byte that carries descriptors, so the
//! descriptors of two messages never arrive together. A plain `read` discards them.

use crate::pipe::{later, PushError};
use crate::proc::{Fd, FdKind, Proc};
use alloc::vec::Vec;

const EBADF: i64 = 9;
const EAGAIN: i64 = 11;
const ENOMEM: i64 = 12;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;
const EPIPE: i64 = 32;
const EOPNOTSUPP: i64 = 95;

const SOL_SOCKET: u32 = 1;
const SCM_RIGHTS: u32 = 1;
const SCM_CREDENTIALS: u32 = 2;
const EPERM: i64 = 1;
/// Most descriptors one message carries (Linux: `SCM_MAX_FD`).
pub const MAX_FDS: usize = 253;
pub const MSG_CTRUNC: u32 = 8;
pub const MSG_DONTWAIT: u64 = 0x40;
pub const MSG_NOSIGNAL: u64 = 0x4000;
pub const MSG_CMSG_CLOEXEC: u64 = 0x4000_0000;
/// Bytes of one message, at most (as `sendmsg` on other sockets).
const MAX_BYTES: usize = 1 << 20;

/// Outcome of a call: a result, or wait for the event counter to move past the value.
pub enum Step {
    Val(i64),
    Wait(crate::waitkey::Seen),
}

/// Whether `fd` is a connected Unix socket (the calls here are for those only).
pub fn is_conn(fd: u64) -> bool {
    crate::syscall::with(|p| matches!(p.fd(fd).map(|d| &d.kind), Some(FdKind::UnixConn(..)))).unwrap_or(false)
}

/// The descriptor numbers in a control buffer (`SCM_RIGHTS` messages; others are ignored).
fn rights_in(ctl: &[u8]) -> Result<Vec<i32>, i64> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 16 <= ctl.len() {
        let len = u64::from_le_bytes(ctl[at..at + 8].try_into().unwrap_or([0; 8])) as usize;
        let level = u32::from_le_bytes(ctl[at + 8..at + 12].try_into().unwrap_or([0; 4]));
        let kind = u32::from_le_bytes(ctl[at + 12..at + 16].try_into().unwrap_or([0; 4]));
        if len < 16 || at + len > ctl.len() {
            return Err(-EINVAL);
        }
        if level == SOL_SOCKET && kind == SCM_RIGHTS {
            for c in ctl[at + 16..at + len].chunks_exact(4) {
                out.push(i32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
        }
        at += len.div_ceil(8) * 8;
    }
    if out.len() > MAX_FDS {
        return Err(-EINVAL);
    }
    Ok(out)
}

/// The `struct ucred` (pid, uid, gid) of every `SCM_CREDENTIALS` message in a control buffer.
fn credentials_in(ctl: &[u8]) -> Vec<(i32, u32, u32)> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 16 <= ctl.len() {
        let len = u64::from_le_bytes(ctl[at..at + 8].try_into().unwrap_or([0; 8])) as usize;
        let level = u32::from_le_bytes(ctl[at + 8..at + 12].try_into().unwrap_or([0; 4]));
        let kind = u32::from_le_bytes(ctl[at + 12..at + 16].try_into().unwrap_or([0; 4]));
        if len < 16 || at + len > ctl.len() {
            break;
        }
        if level == SOL_SOCKET && kind == SCM_CREDENTIALS && len >= 28 {
            let word = |o: usize| u32::from_le_bytes(ctl[at + o..at + o + 4].try_into().unwrap_or([0; 4]));
            out.push((word(16) as i32, word(20), word(24)));
        }
        at += len.div_ceil(8) * 8;
    }
    out
}

/// Whether the caller may claim the credentials `(pid, uid, gid)` (see the module text).
fn may_claim(p: &Proc, (pid, uid, gid): (i32, u32, u32)) -> bool {
    // a cell's root claims no root on a socket, not even as "its own id" (SA-3b N-10)
    let cred = p.g.iso.outward_cred();
    let w = p.g.iso.ids.as_ref();
    let privileged = p.g.iso.rights.has(crate::isolation::rights::Rights::SET_ID) && crate::cred::users_ok(w, &[uid], false) && crate::cred::groups_ok(w, &[gid], false);
    let own_pid = pid >= 0 && p.link.ns().local(p.tgid) == Some(pid as u64);
    privileged || (own_pid && cred.uid.contains(&uid) && cred.gid.contains(&gid))
}

/// Copies of the caller's descriptors `nums` (they stay open in the caller), to travel in `into`.
///
/// A connected Unix socket may travel (Wine hands the server one end of a socket pair for every new
/// process) when no Unix socket travels in its own receiving direction and it would not land in that
/// direction itself. Then no ring of sockets that only hold each other can form – the last socket
/// sent into such a ring would already carry the next one – and every socket is freed without a
/// collector. Listening sockets (`EOPNOTSUPP`) never travel: their waiting connections could hold them.
/// The caller holds the process lock, so two sends cannot pass the check crosswise.
fn copies(p: &mut Proc, nums: &[i32], into: &alloc::sync::Arc<crate::proc::Pipe>) -> Result<Vec<Fd>, i64> {
    let mut out = Vec::new();
    if !crate::mem::try_reserve(&mut out, nums.len()) {
        return Err(-ENOMEM);
    }
    for &n in nums {
        let refused = match (n >= 0).then(|| p.fd(n as u64)).flatten() {
            None => EBADF,
            Some(Fd { kind: FdKind::UnixSock(_), .. }) => EOPNOTSUPP,
            Some(Fd { kind: FdKind::UnixConn(rx, _), .. }) if alloc::sync::Arc::ptr_eq(rx, into) || rx.carries_sockets() => EOPNOTSUPP,
            Some(d) => {
                out.push(d.dup());
                continue;
            }
        };
        later(out);
        return Err(-refused);
    }
    Ok(out)
}

/// Who sends: the credentials it attached (checked by [`may_claim`]), else its own.
fn sender(p: &Proc, claimed: &[(i32, u32, u32)]) -> crate::uds::Peer {
    let own = crate::uds::sender(p);
    match claimed.last() {
        Some(&(pid, uid, gid)) => crate::uds::Peer { pid: p.link.ns().global(pid as u64).unwrap_or(own.pid), uid, gid },
        None => own,
    }
}

/// `sendmsg`/`sendto` on a connected Unix socket: `data` and the control buffer `ctl`.
pub fn send(fd: u64, data: &[u8], ctl: &[u8], flags: u64) -> Step {
    let nums = match rights_in(ctl) {
        Ok(n) => n,
        Err(e) => return Step::Val(e),
    };
    let mut claimed = credentials_in(ctl);
    crate::syscall::with(|p| {
        // (ids as the sender's user namespace names them)
        for c in &mut claimed {
            let Some((uid, gid)) = crate::isolation::idmaps::named_in(p.g.iso.userns.as_ref(), c.1, c.2) else { return Step::Val(-EINVAL) };
            (c.1, c.2) = (uid, gid);
        }
        if !claimed.iter().all(|&c| may_claim(p, c)) {
            return Step::Val(-EPERM);
        }
        let Some(d) = p.fd(fd) else { return Step::Val(-EBADF) };
        let nonblock = d.flags & 0x800 != 0 || flags & MSG_DONTWAIT != 0;
        let FdKind::UnixConn(_, tx) = &d.kind else { return Step::Val(-EBADF) };
        let tx = tx.clone();
        // read before the look at the reader's end and the room
        let seen = tx.key().seen();
        let fds = match copies(p, &nums, &tx) {
            Ok(f) => f,
            Err(e) => return Step::Val(e),
        };
        if tx.read_closed() {
            if flags & MSG_NOSIGNAL == 0 {
                p.pending |= 1 << (crate::signal::SIGPIPE - 1);
            }
            later(fds);
            return Step::Val(-EPIPE);
        }
        if !tx.sent_by(sender(p, &claimed)) {
            later(fds);
            return Step::Val(-ENOMEM);
        }
        let r = if fds.is_empty() { tx.push(data).map_err(|e| (e, fds)) } else { tx.push_with_rights(data, fds) };
        let e = match r {
            Ok(n) => return Step::Val(n as i64),
            Err((e, fds)) => {
                later(fds);
                e
            }
        };
        match e {
            PushError::Full if nonblock => Step::Val(-EAGAIN),
            PushError::Full => Step::Wait(seen),
            PushError::NoMemory => Step::Val(-ENOMEM),
            PushError::TooBig => Step::Val(-90),
        }
    })
    .unwrap_or(Step::Val(-EBADF))
}

/// What `recvmsg` reports besides the bytes.
pub struct Received {
    pub len: i64,
    /// Bytes of the control buffer used.
    pub ctl_len: u64,
    pub msg_flags: u32,
}

/// `recvmsg`/`recvfrom` on a connected Unix socket: fill the buffers `iov`, put descriptors into the
/// control buffer at `ctl` (room `ctl_room`).
pub fn recv(fd: u64, iov: &[(u64, u64)], ctl: u64, ctl_room: u64, flags: u64) -> Result<Received, Step> {
    let total = iov.iter().map(|x| x.1).fold(0u64, |a, b| a.saturating_add(b)).min(MAX_BYTES as u64) as usize;
    crate::syscall::with(|p| {
        let Some(d) = p.fd(fd) else { return Err(Step::Val(-EBADF)) };
        let nonblock = d.flags & 0x800 != 0 || flags & MSG_DONTWAIT != 0;
        let FdKind::UnixConn(rx, _) = &d.kind else { return Err(Step::Val(-EBADF)) };
        let rx = rx.clone();
        // read before the look at the buffer and the writer's end
        let seen = rx.key().seen();
        let mut b = rx.buf.lock();
        if total == 0 || b.is_empty() && rx.write_closed() {
            return Ok(Received { len: 0, ctl_len: 0, msg_flags: 0 });
        }
        if b.is_empty() {
            return Err(if nonblock { Step::Val(-EAGAIN) } else { Step::Wait(seen) });
        }
        // (what is taken is gone: the caller's pages for it are made ready first)
        let mut left = rx.next_read(&b, total);
        let ready = iov.iter().all(|&(at, len)| {
            let k = left.min(len as usize);
            left -= k;
            p.space().ready_to_write(at, k)
        });
        if !ready || !p.space().ready_to_write(ctl, ctl_room.min(4096) as usize) {
            return Err(Step::Val(-EFAULT));
        }
        let Some(crate::pipe::Taken { data, fds, sender }) = rx.take_with_rights(&mut b, total) else { return Err(Step::Val(-ENOMEM)) };
        drop(b);
        if !scatter(p, iov, &data) {
            return Err(Step::Val(-EFAULT));
        }
        let (used, cut) = match sender {
            Some(who) => put_cred(p, who.map_or(NOBODY, |w| crate::uds::ucred_for(p, w)), ctl, ctl_room),
            None => (0, 0),
        };
        let (ctl_len, msg_flags) = deliver(p, fds, ctl + used, ctl_room - used, flags & MSG_CMSG_CLOEXEC != 0);
        let (ctl_len, msg_flags) = (used + ctl_len, cut | msg_flags);
        Ok(Received { len: data.len() as i64, ctl_len, msg_flags })
    })
    .unwrap_or(Err(Step::Val(-EBADF)))
}

/// Copy `data` into the caller's buffers in order.
pub fn scatter(p: &mut Proc, iov: &[(u64, u64)], data: &[u8]) -> bool {
    let mut off = 0usize;
    for &(b, l) in iov {
        if off >= data.len() {
            break;
        }
        let k = (l as usize).min(data.len() - off);
        if !crate::proc::write_user(p.space(), b, &data[off..off + k]) {
            return false;
        }
        off += k;
    }
    true
}

/// `struct ucred` of a sender that is not known (as Linux: no process, `nobody`).
const NOBODY: [u8; crate::uds::UCRED] = [0, 0, 0, 0, 0xfe, 0xff, 0, 0, 0xfe, 0xff, 0, 0];

/// Writes `cred` as one `SCM_CREDENTIALS` message to the control buffer at `ctl` (room `room`): (bytes
/// used, message flags – `MSG_CTRUNC` when it does not fit).
pub fn put_cred(p: &mut Proc, cred: [u8; crate::uds::UCRED], ctl: u64, room: u64) -> (u64, u32) {
    let len = 16 + cred.len() as u64;
    let mut msg = [0u8; 32];
    msg[0..8].copy_from_slice(&len.to_le_bytes());
    msg[8..12].copy_from_slice(&SOL_SOCKET.to_le_bytes());
    msg[12..16].copy_from_slice(&SCM_CREDENTIALS.to_le_bytes());
    msg[16..16 + cred.len()].copy_from_slice(&cred);
    let used = room.min(msg.len() as u64);
    if room < len || !crate::proc::write_user(p.space(), ctl, &msg[..used as usize]) {
        return (0, MSG_CTRUNC);
    }
    (used, 0)
}

/// Fills the `msghdr` at `m` after `recvmsg` read from `fd`, no internet or Unix socket: a route socket
/// names the kernel as the sender (busybox `ip` checks the length); a netlink socket with `SO_PASSCRED` gets
/// its credentials (libudev takes a device event from nobody else), others no control data.
pub fn received(fd: u64, name: u64, m: u64) {
    use crate::syscall::{get, put};
    if crate::rtnl::route_fd(fd).is_some() {
        if name != 0 {
            put(name, &crate::rtnl::kernel_addr());
        }
        put(m + 8, &12u32.to_le_bytes());
    }
    let cred = || {
        let c = get(m + 32, 16)?;
        let (ctl, room) = (crate::le::u64_at(&c, 0)?, crate::le::u64_at(&c, 8)?);
        crate::syscall::with(|p| put_cred(p, crate::uds::ucred_of(0, 0, 0), ctl, if ctl == 0 { 0 } else { room }))
    };
    let (used, flags) = if crate::uds::kernel_cred(fd) { cred().unwrap_or((0, 0)) } else { (0, 0) };
    put(m + 40, &used.to_le_bytes());
    put(m + 48, &flags.to_le_bytes());
}

/// Install the received descriptors and write one `SCM_RIGHTS` message for those that fit into the
/// control buffer; the rest are closed (`MSG_CTRUNC`). Returns (bytes used, message flags).
fn deliver(p: &mut Proc, fds: Vec<Fd>, ctl: u64, room: u64, cloexec: bool) -> (u64, u32) {
    if fds.is_empty() {
        return (0, 0);
    }
    let fit = (room.saturating_sub(16) / 4) as usize;
    let wanted = fds.len();
    let mut nums = Vec::new();
    let mut fds = fds.into_iter();
    for mut f in fds.by_ref().take(fit) {
        f.cloexec = cloexec;
        let n = p.add_fd(f, 0);
        if n < 0 {
            break;
        }
        nums.push(n as i32);
    }
    later(fds.collect());
    if nums.is_empty() {
        return (0, MSG_CTRUNC);
    }
    let len = 16 + 4 * nums.len() as u64;
    let mut msg = Vec::new();
    msg.extend_from_slice(&len.to_le_bytes());
    msg.extend_from_slice(&SOL_SOCKET.to_le_bytes());
    msg.extend_from_slice(&SCM_RIGHTS.to_le_bytes());
    nums.iter().for_each(|n| msg.extend_from_slice(&n.to_le_bytes()));
    if !crate::proc::write_user(p.space(), ctl, &msg) {
        return (0, MSG_CTRUNC);
    }
    let flags = if nums.len() < wanted { MSG_CTRUNC } else { 0 };
    ((len.div_ceil(8) * 8).min(room), flags)
}
