//! A system call filter of Linux (seccomp with a classic BPF program) for a process that runs
//! code it does not trust and cannot be put into a cell: the full web engine of the TV box, whose
//! Linux 3.10 has neither the Ultar kernel's filter (`ultar-sysfilter`) nor namespaces a process
//! without privileges could use. It lists refusals, not permissions – what a web engine needs is
//! too wide to list; refused is what a page never needs and what reaches the corners through
//! which a process became root on kernels of that age:
//!
//! * calls that change the system or look into other processes (`ptrace`, `mount`, kernel
//!   modules, kernel keys, `perf_event_open`, `bpf`, …): `EPERM`;
//! * new namespaces (`unshare`, `setns`, `clone` with a namespace flag): `EPERM`; `clone3`, whose
//!   flags a filter cannot read, and `io_uring`: `ENOSYS` (the C library then uses `clone`);
//! * a socket of another family than Unix, IPv4, IPv6 and route netlink: `EAFNOSUPPORT`
//!   (`EPROTONOSUPPORT` for another netlink protocol); IPv4 and IPv6 only as TCP and UDP – no
//!   "ping" socket (CVE-2015-3636), no DCCP (CVE-2017-6074), no SCTP, no raw socket:
//!   `ESOCKTNOSUPPORT` for the kind, `EPROTONOSUPPORT` for the protocol;
//! * `futex` with the requeue-PI operations (CVE-2014-3153, open in kernels of that age; the C
//!   library has not used them since 2.25): `ENOSYS`;
//! * every call of another architecture's table (a 32-bit call from a 64-bit process, x32):
//!   `ENOSYS` – its numbers mean other calls.
//!
//! What a filter cannot do: it sees numbers, not the names of files. What the process may open
//! is decided by its user id, and a hole in a call the engine needs (`madvise`, `ioctl` of a
//! device it may open) stays open.
//!
//! The filter holds for the thread that installs it and for everything that thread starts
//! afterwards (threads, processes, across `execve`); it cannot be taken off again, so it is
//! installed before the first thread starts. It needs [`crate::set_no_new_privileges`] first. A
//! kernel built without seccomp filters says so ([`available`]): nothing is installed there.

use crate::{raw, Errno};

/// One instruction of a filter program (`struct sock_filter`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    /// What to do.
    pub code: u16,
    /// Instructions to skip when the condition holds.
    pub jt: u8,
    /// Instructions to skip when it does not.
    pub jf: u8,
    /// The operand.
    pub k: u32,
}

/// Loads the word at offset `k` of the call's data.
pub const LOAD: u16 = 0x20;
/// Keeps the bits of `k`.
pub const AND: u16 = 0x54;
/// Jumps when the loaded word is `k`.
pub const IF_EQUAL: u16 = 0x15;
/// Jumps when the loaded word is at least `k`.
pub const IF_AT_LEAST: u16 = 0x35;
/// Jumps when the loaded word has a bit of `k`.
pub const IF_ANY_BIT: u16 = 0x45;
/// Ends with the verdict `k`.
pub const RETURN: u16 = 0x06;

/// Verdict: the call goes on.
pub const ALLOW: u32 = 0x7fff_0000;

/// Verdict: the call fails with `errno`.
pub const fn refuse(errno: u32) -> u32 {
    0x0005_0000 | errno
}

/// `EPERM`.
pub const EPERM: u32 = 1;
/// `ENOSYS`.
pub const ENOSYS: u32 = 38;
/// `EPROTONOSUPPORT`.
pub const EPROTONOSUPPORT: u32 = 93;
/// `ESOCKTNOSUPPORT`.
pub const ESOCKTNOSUPPORT: u32 = 94;
/// `EAFNOSUPPORT`.
pub const EAFNOSUPPORT: u32 = 97;

/// Offset of the call's number in its data (`struct seccomp_data`).
pub const NUMBER: u32 = 0;
/// Offset of the architecture.
pub const ARCHITECTURE: u32 = 4;

/// Offset of the low word of argument `n` (the machines this crate supports are little-endian).
pub const fn argument(n: u32) -> u32 {
    16 + 8 * n
}

/// The Unix socket family: every kind of socket of it may be opened.
pub const UNIX: u32 = 1;
/// IPv4 and IPv6: only stream and datagram sockets ([`KINDS`]) of TCP and UDP ([`PROTOCOLS`]).
pub const INTERNET: [u32; 2] = [2, 10];
/// The bits of a socket's type that name its kind (without `SOCK_CLOEXEC`, `SOCK_NONBLOCK`).
pub const KIND: u32 = 0xf;
/// `SOCK_STREAM`, `SOCK_DGRAM`.
pub const KINDS: [u32; 2] = [1, 2];
/// The default of the kind, TCP, UDP.
pub const PROTOCOLS: [u32; 3] = [0, 6, 17];
/// The netlink family; only its route protocol (0: addresses and links, as the name resolver
/// and the network monitor of a web engine read them) may be opened.
pub const NETLINK: u32 = 16;
/// The `futex` operations refused (`FUTEX_WAIT_REQUEUE_PI`, `FUTEX_CMP_REQUEUE_PI`), compared
/// without the flag bits.
pub const REQUEUE_PI: [u32; 2] = [11, 12];
/// The bits of a `futex` operation that name it (`FUTEX_CMD_MASK` without the flags).
pub const FUTEX_COMMAND: u32 = 0x7f;
/// The `clone` flags that make a namespace (mount, cgroup, UTS, IPC, user, pid, network).
pub const NAMESPACES: u32 = 0x7e02_0000;
/// `clone3`: the same number on every architecture.
pub const CLONE3: u32 = 435;
/// `io_uring_setup`, `io_uring_enter`, `io_uring_register`: the same numbers everywhere.
pub const IO_URING: [u32; 3] = [425, 426, 427];

/// The numbers of this architecture (from the kernel's tables `unistd_64.h`, `unistd-eabi.h`
/// and `asm-generic/unistd.h`).
#[cfg(target_arch = "x86_64")]
pub mod calls {
    /// `AUDIT_ARCH_X86_64`.
    pub const ARCHITECTURE: u32 = 0xc000_003e;
    /// From here on the numbers are x32 calls.
    pub const FOREIGN_FROM: Option<u32> = Some(0x4000_0000);
    /// Refused with `EPERM`: ptrace, process_vm_readv, process_vm_writev, mount, umount2,
    /// pivot_root, chroot, swapon, swapoff, reboot, kexec_load, kexec_file_load, init_module,
    /// finit_module, delete_module, acct, settimeofday, clock_settime, adjtimex, clock_adjtime,
    /// sethostname, setdomainname, syslog, quotactl, add_key, request_key, keyctl,
    /// perf_event_open, unshare, setns, vhangup, lookup_dcookie, open_by_handle_at,
    /// name_to_handle_at, bpf, userfaultfd, iopl, ioperm.
    pub const REFUSED: &[u32] = &[
        101, 310, 311, 165, 166, 155, 161, 167, 168, 169, 246, 320, 175, 313, 176, 163, 164, 227,
        159, 305, 170, 171, 103, 179, 248, 249, 250, 298, 272, 308, 153, 212, 304, 303, 321, 323,
        172, 173,
    ];
    /// `socket`, `socketpair`.
    pub const SOCKET: [u32; 2] = [41, 53];
    /// `clone`.
    pub const CLONE: u32 = 56;
    /// `futex`.
    pub const FUTEX: &[u32] = &[202];
    /// `execve`, `execveat`.
    pub const PROGRAMS: [u32; 2] = [59, 322];
}

/// The numbers of this architecture (see the x86_64 list for the names, in the same order).
#[cfg(target_arch = "aarch64")]
pub mod calls {
    /// `AUDIT_ARCH_AARCH64`.
    pub const ARCHITECTURE: u32 = 0xc000_00b7;
    /// No second table shares the architecture word.
    pub const FOREIGN_FROM: Option<u32> = None;
    /// Refused with `EPERM` (no iopl and ioperm here).
    pub const REFUSED: &[u32] = &[
        117, 270, 271, 40, 39, 41, 51, 224, 225, 142, 104, 294, 105, 273, 106, 89, 170, 112, 171,
        266, 161, 162, 116, 60, 217, 218, 219, 241, 97, 268, 58, 18, 265, 264, 280, 282,
    ];
    /// `socket`, `socketpair`.
    pub const SOCKET: [u32; 2] = [198, 199];
    /// `clone`.
    pub const CLONE: u32 = 220;
    /// `futex`.
    pub const FUTEX: &[u32] = &[98];
    /// `execve`, `execveat`.
    pub const PROGRAMS: [u32; 2] = [221, 281];
}

/// The numbers of 32-bit ARM (EABI): the TV box. After the list of x86_64 (without iopl and
/// ioperm) come the calls with a 64-bit time, clock_settime64 and clock_adjtime64.
#[cfg(target_arch = "arm")]
pub mod calls {
    /// `AUDIT_ARCH_ARM`.
    pub const ARCHITECTURE: u32 = 0x4000_0028;
    /// The kernel filters only where the old ABI is not built in.
    pub const FOREIGN_FROM: Option<u32> = None;
    /// Refused with `EPERM`.
    pub const REFUSED: &[u32] = &[
        26, 376, 377, 21, 52, 218, 61, 87, 115, 88, 347, 401, 128, 379, 129, 51, 79, 262, 124, 372,
        74, 121, 103, 131, 309, 310, 311, 364, 337, 375, 111, 249, 371, 370, 386, 388, 404, 405,
    ];
    /// `socket`, `socketpair`.
    pub const SOCKET: [u32; 2] = [281, 288];
    /// `clone`.
    pub const CLONE: u32 = 120;
    /// `futex`, `futex_time64`.
    pub const FUTEX: &[u32] = &[240, 422];
    /// `execve`, `execveat`.
    pub const PROGRAMS: [u32; 2] = [11, 387];
}

/// Where a jump of the program goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Start,
    Socket,
    Internet,
    Protocol,
    Netlink,
    Futex,
    Clone,
    Allowed,
    Refused,
    NoSuchCall,
    /// The upper half of a step of the search by number.
    Upper(u16),
}

/// One step of the program before its jumps are counted out.
enum Step {
    Do(u16, u32),
    /// Jumps to the place when the condition holds, else goes on.
    If(u16, u32, Place),
    At(Place),
}

/// Jumps to `place` when the loaded word is one of `values`.
fn one_of<'a>(values: impl IntoIterator<Item = &'a u32>, place: Place) -> Vec<Step> {
    let values = values.into_iter();
    values.map(|v| Step::If(IF_EQUAL, *v, place)).collect()
}

/// The calls that are judged by more than "goes on", in the order of their numbers.
fn judged() -> Vec<(u32, Place)> {
    let to = |place: Place| move |number: &u32| (*number, place);
    let mut judged: Vec<(u32, Place)> = calls::REFUSED.iter().map(to(Place::Refused)).collect();
    judged.extend(IO_URING.iter().chain(&[CLONE3]).map(to(Place::NoSuchCall)));
    judged.extend(calls::SOCKET.iter().map(to(Place::Socket)));
    judged.extend(calls::FUTEX.iter().map(to(Place::Futex)));
    judged.push((calls::CLONE, Place::Clone));
    judged.sort_unstable_by_key(|(number, _)| *number);
    judged
}

/// The most numbers compared one after the other at the end of the search.
const LEAF: usize = 3;

/// Looks the loaded number up among `judged` by halving, and lets a number that is not there
/// go on. The kernel of the TV box interprets the program on every call of the engine: this
/// way a call passes a dozen instructions, not one for every judged number.
fn search(judged: &[(u32, Place)], halves: &mut u16, steps: &mut Vec<Step>) {
    let (lower, upper) = judged.split_at(judged.len() / 2);
    let Some((first_of_upper, _)) = upper.first().filter(|_| judged.len() > LEAF) else {
        steps.extend(
            judged
                .iter()
                .map(|(n, place)| Step::If(IF_EQUAL, *n, *place)),
        );
        steps.push(Step::Do(RETURN, ALLOW));
        return;
    };
    let half = Place::Upper(*halves);
    *halves = halves.saturating_add(1);
    steps.push(Step::If(IF_AT_LEAST, *first_of_upper, half));
    search(lower, halves, steps);
    steps.push(Step::At(half));
    search(upper, halves, steps);
}

/// The checks every call passes: the architecture, then the number.
fn by_number() -> Vec<Step> {
    let mut steps = vec![
        Step::Do(LOAD, ARCHITECTURE),
        Step::If(IF_EQUAL, calls::ARCHITECTURE, Place::Start),
        Step::Do(RETURN, refuse(ENOSYS)),
        Step::At(Place::Start),
        Step::Do(LOAD, NUMBER),
    ];
    if let Some(from) = calls::FOREIGN_FROM {
        steps.push(Step::If(IF_AT_LEAST, from, Place::NoSuchCall));
    }
    search(&judged(), &mut 0, &mut steps);
    steps
}

/// A socket is judged by its family (first argument), an internet socket also by its kind
/// (second) and protocol (third), a netlink socket by its protocol.
fn by_socket() -> Vec<Step> {
    let mut steps = vec![
        Step::At(Place::Socket),
        Step::Do(LOAD, argument(0)),
        Step::If(IF_EQUAL, UNIX, Place::Allowed),
    ];
    steps.extend(one_of(&INTERNET, Place::Internet));
    steps.extend([
        Step::If(IF_EQUAL, NETLINK, Place::Netlink),
        Step::Do(RETURN, refuse(EAFNOSUPPORT)),
        Step::At(Place::Internet),
        Step::Do(LOAD, argument(1)),
        Step::Do(AND, KIND),
    ]);
    steps.extend(one_of(&KINDS, Place::Protocol));
    steps.extend([
        Step::Do(RETURN, refuse(ESOCKTNOSUPPORT)),
        Step::At(Place::Protocol),
        Step::Do(LOAD, argument(2)),
    ]);
    steps.extend(one_of(&PROTOCOLS, Place::Allowed));
    steps.extend([
        Step::Do(RETURN, refuse(EPROTONOSUPPORT)),
        Step::At(Place::Netlink),
        Step::Do(LOAD, argument(2)),
        Step::If(IF_EQUAL, 0, Place::Allowed),
        Step::Do(RETURN, refuse(EPROTONOSUPPORT)),
    ]);
    steps
}

/// `futex` is judged by its operation (second argument), `clone` by its flags (first); then
/// the verdicts the jumps end in.
fn by_operation() -> Vec<Step> {
    let mut steps = vec![
        Step::At(Place::Futex),
        Step::Do(LOAD, argument(1)),
        Step::Do(AND, FUTEX_COMMAND),
    ];
    steps.extend(one_of(&REQUEUE_PI, Place::NoSuchCall));
    steps.extend([
        Step::Do(RETURN, ALLOW),
        Step::At(Place::Clone),
        Step::Do(LOAD, argument(0)),
        Step::If(IF_ANY_BIT, NAMESPACES, Place::Refused),
        Step::At(Place::Allowed),
        Step::Do(RETURN, ALLOW),
        Step::At(Place::Refused),
        Step::Do(RETURN, refuse(EPERM)),
        Step::At(Place::NoSuchCall),
        Step::Do(RETURN, refuse(ENOSYS)),
    ]);
    steps
}

/// The filter program for this architecture; `None` if a jump of it would not fit (more than
/// 255 instructions ahead) – it is far from that, and such a program is never installed.
pub fn program() -> Option<Vec<Instruction>> {
    let mut steps = by_number();
    steps.extend(by_socket());
    steps.extend(by_operation());
    let mut places: Vec<(Place, usize)> = Vec::new();
    let mut at = 0;
    for step in &steps {
        match step {
            Step::At(place) => places.push((*place, at)),
            _ => at += 1,
        }
    }
    let mut program = Vec::with_capacity(at);
    for step in &steps {
        let here = program.len();
        let (code, jt, k) = match *step {
            Step::At(_) => continue,
            Step::Do(code, k) => (code, 0, k),
            Step::If(code, k, place) => {
                let (_, target) = places.iter().find(|(p, _)| *p == place)?;
                (code, u8::try_from(target.checked_sub(here + 1)?).ok()?, k)
            }
        };
        program.push(Instruction { code, jt, jf: 0, k });
    }
    Some(program)
}

/// The program of [`refuse_programs`].
pub fn no_programs() -> [Instruction; 5] {
    let step = |code, k, jt| Instruction { code, jt, jf: 0, k };
    [
        step(LOAD, NUMBER, 0),
        step(IF_EQUAL, calls::PROGRAMS[0], 2),
        step(IF_EQUAL, calls::PROGRAMS[1], 1),
        step(RETURN, ALLOW, 0),
        step(RETURN, refuse(EPERM), 0),
    ]
}

/// The program that lets the calls of `numbers` (this machine's) go on; every other one – also of
/// another architecture's table – fails. `None` where it would not fit.
pub(crate) fn pass(numbers: &[u32]) -> Option<Vec<Instruction>> {
    let step = |code, k, jt| Instruction { code, jt, jf: 0, k };
    let mut program = vec![
        step(LOAD, ARCHITECTURE, 0),
        step(IF_EQUAL, calls::ARCHITECTURE, 1),
        step(RETURN, refuse(ENOSYS), 0),
        step(LOAD, NUMBER, 0),
    ];
    // (over the calls still to compare and the refusal)
    for (at, number) in numbers.iter().enumerate() {
        let over = u8::try_from(numbers.len() - at).ok()?;
        program.push(step(IF_EQUAL, *number, over));
    }
    program.extend([step(RETURN, refuse(EPERM), 0), step(RETURN, ALLOW, 0)]);
    Some(program)
}

/// The program of [`allow_only`] on Linux ([`pass`]). `None` where it would not fit, or on a
/// machine whose calls have other numbers than the filter's (x86_64).
pub fn only(wanted: &ultar_sysfilter::Filter) -> Option<Vec<Instruction>> {
    if !cfg!(target_arch = "x86_64") {
        return None;
    }
    let numbers = (0..ultar_sysfilter::NUMMERN as u32).filter(|n| wanted.erlaubt(u64::from(*n)));
    pass(&numbers.collect::<Vec<u32>>())
}

/// From now on this thread, everything it starts and the program it becomes may make only the
/// calls of `wanted`: with the filter of the Ultar kernel, on Linux with a program ([`only`]).
/// Needs [`crate::set_no_new_privileges`] first. An error: nothing was narrowed.
pub fn allow_only(wanted: &ultar_sysfilter::Filter) -> Result<(), Errno> {
    if crate::ultar_rights().is_ok() {
        return raw::ultar_syscall_limit(wanted);
    }
    if !available() {
        return Err(Errno::ENOSYS);
    }
    raw::seccomp_set_filter(&only(wanted).ok_or(Errno::ENOSYS)?)
}

/// Whether this kernel can filter system calls with a program.
pub fn available() -> bool {
    raw::seccomp_available()
}

/// Puts the filter ([`program`]) on this thread and everything it starts from now on.
/// `Ok(false)`: the kernel has no seccomp filters and nothing was installed. An error (for
/// example without [`crate::set_no_new_privileges`]) leaves the thread unfiltered too.
pub fn refuse_dangerous_calls() -> Result<bool, Errno> {
    if !available() {
        return Ok(false);
    }
    let program = program().ok_or(Errno::EINVAL)?;
    raw::seccomp_set_filter(&program).map(|()| true)
}

/// For a process that only reads what it was handed and starts no program: `execve` and
/// `execveat` fail with `EPERM` from now on. A second filter beside [`refuse_dangerous_calls`]
/// (of two verdicts the stricter one holds) – that one also refuses the calls of another
/// architecture, whose numbers this one does not know. Answers as that function does.
pub fn refuse_programs() -> Result<bool, Errno> {
    if !available() {
        return Ok(false);
    }
    raw::seccomp_set_filter(&no_programs()).map(|()| true)
}

#[cfg(test)]
#[path = "seccomp_tests.rs"]
pub(crate) mod tests;
