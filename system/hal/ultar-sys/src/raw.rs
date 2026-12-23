//! The raw system calls: the **only** file of this crate with `unsafe`.
//!
//! Rules of this file:
//!
//! * every `unsafe` block has a `SAFETY` comment;
//! * every public function is safe: all pointers passed to the kernel point
//!   to local variables that outlive the call, all lengths are the sizes
//!   of those variables;
//! * nothing here allocates on the call path or panics.

use crate::Errno;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};

#[path = "raw_nr.rs"]
mod nr;

/// Issues one system call with up to five arguments.
///
/// # Safety
///
/// The caller guarantees that the arguments are valid for system call `nr`:
/// every pointer argument points to memory that is valid for the access the
/// kernel performs and stays valid until the call returns.
// SAFETY: an `unsafe fn`; its contract is the `# Safety` section above.
#[cfg(target_arch = "x86_64")]
unsafe fn raw(nr: usize, a: [usize; 5]) -> isize {
    let ret: isize;
    // SAFETY: the `syscall` instruction with the Linux x86_64 register
    // convention; it clobbers only rax, rcx and r11, which are declared.
    // Validity of the arguments is the caller's obligation (see above).
    unsafe {
        std::arch::asm!(
            "syscall",
            inlateout("rax") nr as isize => ret,
            in("rdi") a[0],
            in("rsi") a[1],
            in("rdx") a[2],
            in("r10") a[3],
            in("r8") a[4],
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    ret
}

/// Issues one system call with up to five arguments.
///
/// # Safety
///
/// See the x86_64 variant.
// SAFETY: an `unsafe fn`; its contract is the `# Safety` section above.
#[cfg(target_arch = "aarch64")]
unsafe fn raw(nr: usize, a: [usize; 5]) -> isize {
    let ret: isize;
    // SAFETY: the `svc 0` instruction with the Linux aarch64 register
    // convention (number in x8, arguments in x0..x4, result in x0).
    unsafe {
        std::arch::asm!(
            "svc 0",
            in("x8") nr,
            inlateout("x0") a[0] as isize => ret,
            in("x1") a[1],
            in("x2") a[2],
            in("x3") a[3],
            in("x4") a[4],
            options(nostack),
        );
    }
    ret
}

/// Issues one system call with up to five arguments.
///
/// # Safety
///
/// See the x86_64 variant.
// SAFETY: an `unsafe fn`; its contract is the `# Safety` section above.
#[cfg(target_arch = "arm")]
unsafe fn raw(nr: usize, a: [usize; 5]) -> isize {
    let ret: isize;
    // SAFETY: the `svc 0` instruction with the Linux ARM EABI register
    // convention (number in r7, arguments in r0..r4, result in r0).
    unsafe {
        std::arch::asm!(
            "svc 0",
            in("r7") nr,
            inlateout("r0") a[0] as isize => ret,
            in("r1") a[1],
            in("r2") a[2],
            in("r3") a[3],
            in("r4") a[4],
            options(nostack),
        );
    }
    ret
}

fn check(ret: isize) -> Result<usize, Errno> {
    if (-4095..0).contains(&ret) {
        Err(Errno(i32::try_from(-ret).unwrap_or(i32::MAX)))
    } else {
        Ok(ret as usize)
    }
}

/// Size of the kernel's signal set in bytes.
const SIGSET_BYTES: usize = 8;
/// `SIG_BLOCK`.
const SIG_BLOCK: usize = 0;
/// `SFD_CLOEXEC`.
const SFD_CLOEXEC: usize = 0o2_000_000;

/// Adds the signals in `mask` (bit `n - 1` for signal `n`) to the blocked
/// signals of the calling thread and returns the previous mask. Threads
/// created afterwards inherit the mask.
pub fn block_signals(mask: u64) -> Result<u64, Errno> {
    let mut old: u64 = 0;
    // SAFETY: both pointers refer to local `u64` values (8 bytes each, the
    // size passed as fourth argument) that live across the call.
    let ret = unsafe {
        raw(
            nr::RT_SIGPROCMASK,
            [
                SIG_BLOCK,
                std::ptr::from_ref(&mask) as usize,
                std::ptr::from_mut(&mut old) as usize,
                SIGSET_BYTES,
                0,
            ],
        )
    };
    check(ret).map(|_| old)
}

/// `SIG_SETMASK`.
const SIG_SETMASK: usize = 2;

/// Replaces the blocked signals of the calling thread with `mask` and
/// returns the previous mask. A launcher calls it with 0 before `execve`:
/// the blocked mask is inherited across `execve`, and a service must not
/// start with the supervisor's signals blocked.
pub fn set_signal_mask(mask: u64) -> Result<u64, Errno> {
    let mut old: u64 = 0;
    // SAFETY: both pointers refer to local `u64` values (8 bytes each, the
    // size passed as fourth argument) that live across the call.
    let ret = unsafe {
        raw(
            nr::RT_SIGPROCMASK,
            [
                SIG_SETMASK,
                std::ptr::from_ref(&mask) as usize,
                std::ptr::from_mut(&mut old) as usize,
                SIGSET_BYTES,
                0,
            ],
        )
    };
    check(ret).map(|_| old)
}

/// Creates a descriptor from which the signals in `mask` can be read as
/// 128-byte `signalfd_siginfo` records (signal number in the first four
/// bytes). The signals must be blocked, see [`block_signals`].
pub fn signal_fd(mask: u64) -> Result<OwnedFd, Errno> {
    // SAFETY: the mask pointer refers to a local `u64` of the stated size.
    let ret = unsafe {
        raw(
            nr::SIGNALFD4,
            [
                usize::MAX,
                std::ptr::from_ref(&mask) as usize,
                SIGSET_BYTES,
                SFD_CLOEXEC,
                0,
            ],
        )
    };
    let fd = i32::try_from(check(ret)?).map_err(|_| Errno::EBADF)?;
    // SAFETY: the kernel just returned `fd` as a new descriptor that nothing
    // else in this process knows, so taking ownership is sound.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Credentials of the process on the other end of a Unix socket.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ucred {
    /// Process id.
    pub pid: u32,
    /// Effective user id at `connect` time.
    pub uid: u32,
    /// Effective group id at `connect` time.
    pub gid: u32,
}

/// `SOL_SOCKET`.
const SOL_SOCKET: usize = 1;
/// `SO_PEERCRED`.
const SO_PEERCRED: usize = 17;

/// Reads `SO_PEERCRED` of a connected Unix socket.
///
/// A kernel that does not implement the option is reported as
/// [`Errno::ENOPROTOOPT`]: that is the case when the call fails, when the
/// kernel returns fewer than the twelve bytes of `struct ucred`, or when it
/// reports the "nobody" user id of a socket that is not connected. Process id
/// 0 is accepted: both Linux and the Ultar kernel report it for a peer that
/// is not visible in the caller's pid namespace, with a valid user id. An older
/// Ultar kernel answered every unknown socket option with four zero bytes and
/// is caught by the length check.
pub fn peer_credentials(socket: BorrowedFd<'_>) -> Result<Ucred, Errno> {
    let mut cred = [0u32; 3];
    let mut len: u32 = 12;
    // SAFETY: `cred` is 12 bytes, `len` says so and is a valid in/out
    // pointer; the descriptor is borrowed and therefore open.
    let ret = unsafe {
        raw(
            nr::GETSOCKOPT,
            [
                socket.as_raw_fd() as usize,
                SOL_SOCKET,
                SO_PEERCRED,
                std::ptr::from_mut(&mut cred) as usize,
                std::ptr::from_mut(&mut len) as usize,
            ],
        )
    };
    check(ret)?;
    parse_ucred(cred, len)
}

/// Judges the kernel's answer to `SO_PEERCRED`: twelve bytes, and a user id that is not the
/// "nobody" of a socket that is not connected. A process id of 0 is a real answer (the peer
/// lives in another pid namespace), not a sign of a missing option.
fn parse_ucred(cred: [u32; 3], len: u32) -> Result<Ucred, Errno> {
    if len != 12 || cred[1] == u32::MAX {
        return Err(Errno::ENOPROTOOPT);
    }
    Ok(Ucred {
        pid: cred[0],
        uid: cred[1],
        gid: cred[2],
    })
}

/// `F_GETFD`.
const F_GETFD: usize = 1;
/// `F_SETFD`.
const F_SETFD: usize = 2;
/// `FD_CLOEXEC`.
const FD_CLOEXEC: usize = 1;

/// Whether descriptor number `fd` is open in this process.
pub fn is_open(fd: i32) -> bool {
    let Ok(number) = usize::try_from(fd) else {
        return false;
    };
    // SAFETY: `fcntl(F_GETFD)` only inspects the descriptor table.
    check(unsafe { raw(nr::FCNTL, [number, F_GETFD, 0, 0, 0]) }).is_ok()
}

/// Takes ownership of the inherited descriptor `fd` and marks it
/// close-on-exec.
///
/// Only [`crate::inherit::take_inherited`] calls this – once per process,
/// before the process has opened anything itself – so the number can only
/// name a descriptor the parent passed on, and nothing else owns it.
pub(crate) fn adopt_number(fd: i32) -> Result<OwnedFd, Errno> {
    if fd < 3 || !is_open(fd) {
        return Err(Errno::EBADF);
    }
    // SAFETY: only integer arguments; marks the descriptor close-on-exec.
    check(unsafe { raw(nr::FCNTL, [fd as usize, F_SETFD, FD_CLOEXEC, 0, 0]) })?;
    // SAFETY: `fd` is open (checked above); by this function's contract
    // (one call per number, before anything owns a descriptor above the
    // standard streams) no other owner exists.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Closes the inherited descriptor `fd`; `true` if it was open.
///
/// Same contract as [`adopt_number`]: only called by
/// [`crate::inherit::take_inherited`] before anything in this process owns
/// a descriptor above the standard streams.
pub(crate) fn close_number(fd: i32) -> bool {
    if fd < 3 || !is_open(fd) {
        return false;
    }
    // SAFETY: by the contract above no Rust object owns `fd`; it is a
    // descriptor leaked into this process by its parent.
    check(unsafe { raw(nr::CLOSE, [fd as usize, 0, 0, 0, 0]) }).is_ok()
}

/// `prctl` option of the Ultar kernel: read the rights of the process.
const PR_ULTAR_RIGHTS_GET: usize = 0x554c_5200;
/// `prctl` option of the Ultar kernel: drop the rights in the mask.
const PR_ULTAR_RIGHTS_DROP: usize = 0x554c_5201;

/// The rights of this process on the Ultar kernel, as its bit mask. Any
/// other kernel does not know the option and answers with an error.
pub fn ultar_rights() -> Result<u64, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_RIGHTS_GET, 0, 0, 0, 0]) }).map(|bits| bits as u64)
}

/// Drops the Ultar kernel rights in `mask` for this process (rights can
/// only shrink).
pub fn ultar_drop_rights(mask: u64) -> Result<(), Errno> {
    // SAFETY: the option takes the mask as a plain integer, no pointer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_RIGHTS_DROP, mask as usize, 0, 0, 0]) }).map(|_| ())
}

/// `prctl` option of the Ultar kernel: narrow the id window (`lo | hi << 32`).
const PR_ULTAR_ID_WINDOW: usize = 0x554c_5208;
/// `prctl` option of the Ultar kernel: the id window, `ENODATA` without one.
const PR_ULTAR_ID_WINDOW_GET: usize = 0x554c_5209;

/// Narrows the ids the right `set_id` (and `kill_any`) still reaches on the
/// Ultar kernel to `lo..=hi` and the ids this process holds now. Inherited by
/// every later child, never widened. Other kernels answer with an error.
pub fn ultar_id_window(lo: u32, hi: u32) -> Result<(), Errno> {
    let arg = lo as u64 | (hi as u64) << 32;
    // SAFETY: the option takes the window as a plain integer, no pointer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_ID_WINDOW, arg as usize, 0, 0, 0]) }).map(|_| ())
}

/// The id window of this process as `(lo, hi)`; `Err(ENODATA)` without one.
pub fn ultar_id_window_get() -> Result<(u32, u32), Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_ID_WINDOW_GET, 0, 0, 0, 0]) })
        .map(|v| (v as u64 as u32, (v as u64 >> 32) as u32))
}

/// `prctl` option of the Ultar kernel: like [`PR_ULTAR_ID_WINDOW`], a window made by it also reaches
/// id 0 while the process sits in a cell.
const PR_ULTAR_ID_WINDOW_CELL_ROOT: usize = 0x554c_520c;
/// `prctl` option of the Ultar kernel: 1 when the window reaches id 0 in a cell, `ENODATA` without one.
const PR_ULTAR_ID_WINDOW_CELL_ROOT_GET: usize = 0x554c_520d;

/// Like [`ultar_id_window`], and the window (when this call makes it) also reaches id 0, but only
/// while this process sits in a cell (a mount namespace of its own or a root other than `/`): for a
/// service that is root of its cells, never of the host tree. On a process with a window it only
/// narrows. Other kernels answer with an error.
pub fn ultar_id_window_cell_root(lo: u32, hi: u32) -> Result<(), Errno> {
    let arg = lo as u64 | (hi as u64) << 32;
    // SAFETY: the option takes the window as a plain integer, no pointer.
    check(unsafe {
        raw(
            nr::PRCTL,
            [PR_ULTAR_ID_WINDOW_CELL_ROOT, arg as usize, 0, 0, 0],
        )
    })
    .map(|_| ())
}

/// Whether the id window of this process reaches id 0 in a cell; `Err(ENODATA)` without a window.
pub fn ultar_id_window_cell_root_get() -> Result<bool, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_ID_WINDOW_CELL_ROOT_GET, 0, 0, 0, 0]) }).map(|v| v == 1)
}

/// `prctl` option of the Ultar kernel: the id window bounds the right `file_admin` as a whole.
const PR_ULTAR_ID_WINDOW_FILES: usize = 0x554c_520e;

/// From now on the id window of this process bounds its right `file_admin` as a whole: entries of the
/// users in the window (and the ids held when it was set), device nodes and `/run/ultar` – no file of
/// root, a person or another service. Never taken back. `Err(ENODATA)` without a window; other
/// kernels answer with an error.
pub fn ultar_id_window_files() -> Result<(), Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_ID_WINDOW_FILES, 0, 0, 0, 0]) }).map(|_| ())
}

/// `prctl` option of the Ultar kernel: set or narrow the device window.
const PR_ULTAR_DEVICE_WINDOW: usize = 0x554c_520a;
/// `prctl` option of the Ultar kernel: the device window.
const PR_ULTAR_DEVICE_WINDOW_GET: usize = 0x554c_520b;

/// Sets (first call) or narrows the PCI devices the right `device_handle`
/// binds on the Ultar kernel: `packed` holds two ids `vendor << 16 | device`
/// (low and high half, 0 = empty). Inherited, never widened.
pub fn ultar_device_window(packed: u64) -> Result<(), Errno> {
    // SAFETY: the option takes the window as a plain integer, no pointer.
    check(unsafe {
        raw(
            nr::PRCTL,
            [PR_ULTAR_DEVICE_WINDOW, packed as usize, 0, 0, 0],
        )
    })
    .map(|_| ())
}

/// The device window of this process, packed as for [`ultar_device_window`].
pub fn ultar_device_window_get() -> Result<u64, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_DEVICE_WINDOW_GET, 0, 0, 0, 0]) }).map(|v| v as u64)
}

/// `prctl` option of the Ultar kernel: set the "internet only" barrier (one way, inherited).
const PR_ULTAR_NET_GUARD: usize = 0x554c_5202;
/// `prctl` option of the Ultar kernel: whether the barrier is set.
const PR_ULTAR_NET_GUARD_GET: usize = 0x554c_5203;

/// Sets the Ultar kernel's "internet only" barrier on this process and
/// every later child: no host loopback, no address of the device, no LAN,
/// broadcast or multicast; only the internet and the leased DNS servers on
/// port 53. There is no way back. Other kernels answer with an error.
pub fn ultar_net_guard() -> Result<(), Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_GUARD, 0, 0, 0, 0]) }).map(|_| ())
}

/// `prctl` option of the Ultar kernel: the barrier in its form "internet and the local network".
const PR_ULTAR_NET_GUARD_LAN: usize = 0x554c_5212;

/// Sets the Ultar kernel's barrier on this process and every later child in its wider form: the
/// internet and the private and link-local addresses of the local network (a printer, a NAS), but
/// nothing of this device, no broadcast, no multicast. A process behind the narrow barrier gets
/// `EPERM`; the way back to it ([`ultar_net_guard`]) stays open, the one to no barrier does not exist.
///
/// An older Ultar kernel answers 0 to an option it does not know: ask [`ultar_net_guarded_lan`]
/// afterwards.
pub fn ultar_net_guard_lan() -> Result<(), Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_GUARD_LAN, 0, 0, 0, 0]) }).map(|_| ())
}

/// Whether this process carries the barrier "internet and the local network".
pub fn ultar_net_guarded_lan() -> Result<bool, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_GUARD_GET, 0, 0, 0, 0]) }).map(|v| v == 2)
}

/// Whether this process carries the "internet only" barrier.
pub fn ultar_net_guarded() -> Result<bool, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_GUARD_GET, 0, 0, 0, 0]) }).map(|v| v == 1)
}

/// `prctl` option of the Ultar kernel: no internet sockets any more (one way, inherited).
const PR_ULTAR_NET_OFF: usize = 0x554c_5210;
/// `prctl` option of the Ultar kernel: whether the process has no network.
const PR_ULTAR_NET_OFF_GET: usize = 0x554c_5211;

/// Takes the network from this process and every later child on the Ultar
/// kernel: opening an internet socket fails with `EACCES` from now on (the
/// loopback included); Unix sockets stay. There is no way back.
///
/// An older Ultar kernel answers 0 to an option it does not know: ask
/// [`ultar_net_is_off`] afterwards.
pub fn ultar_net_off() -> Result<(), Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_OFF, 0, 0, 0, 0]) }).map(|_| ())
}

/// Whether this process has no network ([`ultar_net_off`]).
pub fn ultar_net_is_off() -> Result<bool, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_OFF_GET, 0, 0, 0, 0]) }).map(|v| v == 1)
}

/// Narrows this process's system call filter on the Ultar kernel to the
/// profile `profile` (intersected with any filter it already has; it can
/// never grow again, and every later child inherits it). A call the filter
/// forbids then fails with `EPERM`. Other kernels answer with an error.
pub fn ultar_syscall_profile(profile: ultar_sysfilter::Profil) -> Result<(), Errno> {
    // SAFETY: the option takes the profile number as a plain integer, no pointer.
    check(unsafe {
        raw(
            nr::PRCTL,
            [
                ultar_sysfilter::PR_ULTAR_SYSCALLS_PROFILE as usize,
                profile.nummer() as usize,
                0,
                0,
                0,
            ],
        )
    })
    .map(|_| ())
}

/// Switches on the argument rules of the profile `app` for this thread and its later children (Ultar
/// kernel, `ultar_sysfilter::argumente`); they are never switched off. Then checks they are on: a kernel
/// that does not know the option answers `Err(EINVAL)`-like or reads 0, both an error here.
pub fn ultar_syscall_args() -> Result<(), Errno> {
    let opt = ultar_sysfilter::PR_ULTAR_SYSCALLS_ARGS as usize;
    // SAFETY: the option takes plain integers, no pointer.
    check(unsafe { raw(nr::PRCTL, [opt, 1, 0, 0, 0]) })?;
    // SAFETY: as above.
    match check(unsafe { raw(nr::PRCTL, [opt, 0, 0, 0, 0]) })? {
        1 => Ok(()),
        _ => Err(Errno::EINVAL),
    }
}

/// Whether this process has a system call filter on the Ultar kernel.
pub fn ultar_syscalls_filtered() -> Result<bool, Errno> {
    // SAFETY: with a null second argument the option writes nothing and only returns an integer.
    check(unsafe {
        raw(
            nr::PRCTL,
            [ultar_sysfilter::PR_ULTAR_SYSCALLS_GET as usize, 0, 0, 0, 0],
        )
    })
    .map(|v| v == 1)
}

/// `PR_SET_SECCOMP`.
const PR_SET_SECCOMP: usize = 22;
/// `SECCOMP_MODE_FILTER`.
const SECCOMP_MODE_FILTER: usize = 2;
/// `EFAULT`.
const EFAULT: i32 = 14;

/// The head of a filter program as the kernel reads it (`struct sock_fprog`).
#[repr(C)]
struct FilterProgram {
    len: u16,
    filter: *const crate::seccomp::Instruction,
}

/// Whether this kernel can filter system calls with a program (seccomp filters). Asked to
/// install a program that is not there, a kernel that can says "bad address" and one that
/// cannot says "invalid"; nothing changes either way.
pub fn seccomp_available() -> bool {
    // SAFETY: the null program is never read by this process; the kernel answers with an
    // error and changes nothing.
    let answer = unsafe { raw(nr::PRCTL, [PR_SET_SECCOMP, SECCOMP_MODE_FILTER, 0, 0, 0]) };
    check(answer) == Err(Errno(EFAULT))
}

/// Puts the system call filter `program` on this thread and everything it starts afterwards
/// (`crate::seccomp`); it cannot be taken off again. Needs `set_no_new_privileges` first.
pub fn seccomp_set_filter(program: &[crate::seccomp::Instruction]) -> Result<(), Errno> {
    let len = u16::try_from(program.len()).map_err(|_| Errno::EINVAL)?;
    let head = FilterProgram {
        len,
        filter: program.as_ptr(),
    };
    let head = std::ptr::from_ref(&head) as usize;
    // SAFETY: the head and the `len` instructions it points to (each `repr(C)`, the layout of
    // `struct sock_filter`) live until the call returns; the kernel copies them and keeps no
    // pointer.
    check(unsafe { raw(nr::PRCTL, [PR_SET_SECCOMP, SECCOMP_MODE_FILTER, head, 0, 0]) }).map(|_| ())
}

/// `CLONE_NEWNS | CLONE_NEWUTS | CLONE_NEWIPC | CLONE_NEWPID | CLONE_NEWNET`:
/// the only flags [`unshare_namespaces`] passes on. Notably not
/// `CLONE_FILES`, `CLONE_FS` or `CLONE_NEWUSER`.
const NAMESPACE_FLAGS: usize = 0x0002_0000 | 0x0400_0000 | 0x0800_0000 | 0x2000_0000 | 0x4000_0000;

/// `unshare(flags)` restricted to the namespace flags of
/// [`NAMESPACE_FLAGS`]; any other bit is refused with `EINVAL` before the
/// kernel is asked. (`rustix` marks its `unshare` unsafe because of
/// `CLONE_FILES`, which this wrapper never passes.)
pub fn unshare_namespaces(flags: usize) -> Result<(), Errno> {
    if flags & !NAMESPACE_FLAGS != 0 || flags == 0 {
        return Err(Errno::EINVAL);
    }
    // SAFETY: a single integer argument; only namespace flags (checked
    // above), which change what the calling thread sees, never memory or
    // the descriptor table of this process.
    check(unsafe { raw(nr::UNSHARE, [flags, 0, 0, 0, 0]) }).map(|_| ())
}

/// `unshare(CLONE_NEWUSER)`: the calling process gets a user namespace of its own (Linux; the
/// Ultar kernel answers `EINVAL`). Only for a single-threaded caller (the kernel refuses
/// otherwise). The id maps are written by [`crate::cellnet::enter_user_namespace`].
pub fn unshare_user() -> Result<(), Errno> {
    const CLONE_NEWUSER: usize = 0x1000_0000;
    // SAFETY: a single integer argument, the one flag `CLONE_NEWUSER`: it changes which
    // ids and capabilities the calling thread has, never memory or the descriptor table.
    check(unsafe { raw(nr::UNSHARE, [CLONE_NEWUSER, 0, 0, 0, 0]) }).map(|_| ())
}

/// `SYSLOG_ACTION_READ_ALL`.
const SYSLOG_READ_ALL: usize = 3;

/// Reads the kernel's log buffer into `buf` without clearing it (`syslog(2)` READ_ALL);
/// returns the bytes read.
pub fn kernel_log(buf: &mut [u8]) -> Result<usize, Errno> {
    let len = buf.len().min(i32::MAX as usize);
    // SAFETY: the kernel writes at most `len <= buf.len()` bytes to `buf`, which is mutably
    // borrowed for the call.
    check(unsafe {
        raw(
            nr::SYSLOG,
            [SYSLOG_READ_ALL, buf.as_mut_ptr() as usize, len, 0, 0],
        )
    })
}

/// `SIOCGIFFLAGS`.
const SIOCGIFFLAGS: usize = 0x8913;
/// `SIOCSIFFLAGS`.
const SIOCSIFFLAGS: usize = 0x8914;
/// Size of `struct ifreq`: 16 bytes name and a union of 24 bytes (64-bit targets) or 16 bytes
/// (32-bit targets).
#[cfg(target_pointer_width = "64")]
pub(crate) const IFREQ_SIZE: usize = 40;
/// See the 64-bit variant.
#[cfg(target_pointer_width = "32")]
pub(crate) const IFREQ_SIZE: usize = 32;

/// Reads (`set == false`) or writes the flags of the `struct ifreq` in `req` through the
/// socket `socket` (`SIOCGIFFLAGS` / `SIOCSIFFLAGS`).
pub(crate) fn if_flags(
    socket: BorrowedFd<'_>,
    req: &mut [u8; IFREQ_SIZE],
    set: bool,
) -> Result<(), Errno> {
    let request = if set { SIOCSIFFLAGS } else { SIOCGIFFLAGS };
    let fd = socket.as_raw_fd() as usize;
    // SAFETY: both requests read the name from and (GET) write the flags into a `struct ifreq`,
    // 40 bytes on 64-bit targets: `req` has exactly that size and is borrowed for the call;
    // the flags member holds no pointer.
    check(unsafe { raw(nr::IOCTL, [fd, request, req.as_mut_ptr() as usize, 0, 0]) }).map(|_| ())
}

/// Bytes of the key bitmap of an event device asked for (key codes up to 767).
pub const KEY_BITS_BYTES: usize = 96;

/// The key bitmap of the event device `device` (`EVIOCGBIT(EV_KEY, 96)`); returns the bytes the
/// kernel wrote.
pub fn key_bits(device: BorrowedFd<'_>, bits: &mut [u8; KEY_BITS_BYTES]) -> Result<usize, Errno> {
    // _IOC(_IOC_READ, 'E', 0x20 + EV_KEY, 96)
    let request = 0x8000_0000 | (KEY_BITS_BYTES << 16) | (0x45 << 8) | (0x20 + 1);
    let fd = device.as_raw_fd() as usize;
    // SAFETY: the request's size field is 96, the length of `bits`, which is borrowed for the
    // call: the kernel writes at most that many bytes into it.
    check(unsafe { raw(nr::IOCTL, [fd, request, bits.as_mut_ptr() as usize, 0, 0]) })
}

#[cfg(test)]
#[path = "raw_tests.rs"]
mod ucred_tests;
