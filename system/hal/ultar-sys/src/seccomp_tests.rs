//! Tests of the system call filter: the program judged by a small interpreter of the few
//! instructions it uses, and installed on a thread of a kernel that has seccomp filters.

use super::*;

/// What the kernel hands the program for one call (`struct seccomp_data`, little-endian).
pub(crate) fn data(architecture: u32, number: u32, arguments: [u64; 3]) -> [u8; 64] {
    let mut data = [0; 64];
    data[0..4].copy_from_slice(&number.to_le_bytes());
    data[4..8].copy_from_slice(&architecture.to_le_bytes());
    for (n, argument) in arguments.iter().enumerate() {
        data[16 + 8 * n..24 + 8 * n].copy_from_slice(&argument.to_le_bytes());
    }
    data
}

/// The verdict of `program`, run as the kernel runs it, and the instructions it took. `None`:
/// an instruction this interpreter does not know, a load outside the data or a jump out of
/// the program.
pub(crate) fn run(program: &[Instruction], data: &[u8; 64]) -> Option<(u32, usize)> {
    let mut word = 0u32;
    let mut at = 0;
    for taken in 1.. {
        let instruction = program.get(at)?;
        at += 1;
        let jump = match instruction.code {
            LOAD => {
                let from = usize::try_from(instruction.k).ok()?;
                word = u32::from_le_bytes(data.get(from..from + 4)?.try_into().ok()?);
                continue;
            }
            AND => {
                word &= instruction.k;
                continue;
            }
            RETURN => return Some((instruction.k, taken)),
            IF_EQUAL => word == instruction.k,
            IF_AT_LEAST => word >= instruction.k,
            IF_ANY_BIT => word & instruction.k != 0,
            _ => return None,
        };
        at += usize::from(if jump { instruction.jt } else { instruction.jf });
    }
    None
}

/// The filter program; every jump of it fitted.
fn filter() -> Vec<Instruction> {
    program().expect("every jump fits")
}

/// The verdict of the filter on a call of this architecture.
fn judge(number: u32, arguments: [u64; 3]) -> u32 {
    let data = data(calls::ARCHITECTURE, number, arguments);
    run(&filter(), &data)
        .expect("the program ends in a verdict")
        .0
}

/// The numbers the filter judges otherwise than "goes on".
fn special() -> Vec<u32> {
    judged().into_iter().map(|(number, _)| number).collect()
}

#[test]
fn the_program_is_one_the_kernel_takes() {
    let program = filter();
    // BPF_MAXINSNS
    assert!(program.len() <= 4096);
    assert_eq!(program.last().map(|i| i.code), Some(RETURN));
    for (at, instruction) in program.iter().enumerate() {
        match instruction.code {
            LOAD => assert!(
                instruction.k % 4 == 0 && instruction.k <= 60,
                "load at {at}"
            ),
            AND | RETURN => {}
            IF_EQUAL | IF_AT_LEAST | IF_ANY_BIT => {
                let target = at + 1 + usize::from(instruction.jt);
                assert!(target < program.len(), "jump at {at} leaves the program");
            }
            other => assert_eq!(other, RETURN, "unknown instruction at {at}"),
        }
        assert_eq!(instruction.jf, 0, "instruction {at}");
    }
}

#[test]
fn a_call_passes_a_dozen_instructions() {
    let program = filter();
    let mut longest = 0;
    for number in 0..=460 {
        for arguments in [[0, 0, 0], [u64::MAX; 3], [2, 1, 132], [16, 3, 15]] {
            let (_, taken) = run(&program, &data(calls::ARCHITECTURE, number, arguments))
                .expect("the program ends in a verdict");
            if !special().contains(&number) {
                assert!(taken <= 12, "call {number} takes {taken} instructions");
            }
            longest = longest.max(taken);
        }
    }
    // a call judged by its arguments
    assert!(longest <= 24, "{longest}");
    // and every judged number is in the program once (the small ones are also families,
    // protocols and operations of the checks by argument)
    for number in special().into_iter().filter(|n| *n > 17) {
        let compared = program
            .iter()
            .filter(|i| i.code == IF_EQUAL && i.k == number);
        assert_eq!(compared.count(), 1, "call {number}");
    }
}

#[test]
fn no_number_is_judged_twice() {
    let mut numbers = special();
    let all = numbers.len();
    numbers.dedup();
    assert_eq!(numbers.len(), all);
}

#[test]
fn an_ordinary_call_goes_on_whatever_its_arguments() {
    let judged = special();
    let mut ordinary = 0;
    for number in (0..=460).filter(|n| !judged.contains(n)) {
        assert_eq!(judge(number, [0, 0, 0]), ALLOW, "call {number}");
        assert_eq!(judge(number, [u64::MAX; 3]), ALLOW, "call {number}");
        ordinary += 1;
    }
    assert_eq!(ordinary, 461 - judged.len());
    // the calls of the ARM machine itself (cache flush, thread pointer) lie far above
    assert_eq!(judge(0x000f_0005, [0, 0, 0]), ALLOW);
}

#[test]
fn a_call_of_another_table_does_not_exist() {
    let program = filter();
    for architecture in [0, 0x4000_0003, calls::ARCHITECTURE ^ 0x8000_0000] {
        for number in [0, 1, calls::CLONE, calls::REFUSED[0]] {
            let data = data(architecture, number, [0, 0, 0]);
            assert_eq!(run(&program, &data).map(|r| r.0), Some(refuse(ENOSYS)));
        }
    }
    if let Some(from) = calls::FOREIGN_FROM {
        assert_eq!(judge(from, [0, 0, 0]), refuse(ENOSYS));
        assert_eq!(judge(from | 1, [0, 0, 0]), refuse(ENOSYS));
        assert_eq!(judge(u32::MAX, [0, 0, 0]), refuse(ENOSYS));
        assert_eq!(judge(from - 1, [0, 0, 0]), ALLOW);
    }
}

#[test]
fn calls_that_change_the_system_are_refused_whatever_their_arguments() {
    for number in calls::REFUSED {
        assert_eq!(judge(*number, [0, 0, 0]), refuse(EPERM), "call {number}");
        assert_eq!(
            judge(*number, [u64::MAX; 3]),
            refuse(EPERM),
            "call {number}"
        );
    }
    for number in IO_URING.iter().chain(&[CLONE3]) {
        assert_eq!(judge(*number, [0, 0, 0]), refuse(ENOSYS), "call {number}");
        assert_eq!(
            judge(*number, [u64::MAX; 3]),
            refuse(ENOSYS),
            "call {number}"
        );
    }
}

/// `SOCK_CLOEXEC`, `SOCK_NONBLOCK`.
const CLOEXEC: u64 = 0o2_000_000;
const NONBLOCK: u64 = 0o4_000;

#[test]
fn a_socket_of_unix_tcp_udp_and_route_netlink_opens() {
    let allowed = [
        // Unix: stream, datagram, sequenced packets
        [1, 1, 0],
        [1, 2 | CLOEXEC, 0],
        [1, 5 | CLOEXEC | NONBLOCK, 0],
        // TCP and UDP over IPv4 and IPv6
        [2, 1, 0],
        [2, 1 | CLOEXEC, 6],
        [2, 2, 0],
        [2, 2 | NONBLOCK, 17],
        [10, 1 | CLOEXEC | NONBLOCK, 0],
        [10, 1, 6],
        [10, 2 | CLOEXEC, 17],
        // route netlink
        [16, 3, 0],
        [16, 2 | CLOEXEC, 0],
        // the kernel reads the family as 32 bits
        [1 | 7 << 32, 1, 0],
    ];
    for call in calls::SOCKET {
        for arguments in allowed {
            assert_eq!(judge(call, arguments), ALLOW, "{call} {arguments:?}");
        }
    }
}

#[test]
fn every_other_socket_is_refused() {
    let refused = [
        // "ping" sockets, SCTP, UDP-Lite, MPTCP by protocol
        ([2, 2, 1], EPROTONOSUPPORT),
        ([10, 2 | CLOEXEC, 58], EPROTONOSUPPORT),
        ([2, 1, 132], EPROTONOSUPPORT),
        ([10, 2, 136], EPROTONOSUPPORT),
        ([2, 1, 262], EPROTONOSUPPORT),
        // raw, SCTP and DCCP by kind
        ([2, 3, 6], ESOCKTNOSUPPORT),
        ([10, 3 | CLOEXEC, 58], ESOCKTNOSUPPORT),
        ([2, 5, 0], ESOCKTNOSUPPORT),
        ([2, 6, 0], ESOCKTNOSUPPORT),
        ([10, 6 | NONBLOCK, 33], ESOCKTNOSUPPORT),
        ([2, 10, 0], ESOCKTNOSUPPORT),
        // device events, audit, netfilter and the other netlink protocols
        ([16, 3, 15], EPROTONOSUPPORT),
        ([16, 3 | CLOEXEC, 9], EPROTONOSUPPORT),
        ([16, 2, 12], EPROTONOSUPPORT),
        ([16, 3, 1 << 32 | 4], EPROTONOSUPPORT),
        // no family, packet, key management, Bluetooth, the kernel's ciphers, RDS, TIPC
        ([0, 1, 0], EAFNOSUPPORT),
        ([17, 3, 0x0300], EAFNOSUPPORT),
        ([15, 3, 2], EAFNOSUPPORT),
        ([31, 5, 0], EAFNOSUPPORT),
        ([38, 5, 0], EAFNOSUPPORT),
        ([21, 5, 0], EAFNOSUPPORT),
        ([30, 2, 0], EAFNOSUPPORT),
        ([17 | 1 << 32, 3, 0], EAFNOSUPPORT),
        ([u64::MAX, 1, 0], EAFNOSUPPORT),
    ];
    for call in calls::SOCKET {
        for (arguments, errno) in refused {
            assert_eq!(
                judge(call, arguments),
                refuse(errno),
                "{call} {arguments:?}"
            );
        }
    }
}

#[test]
fn futex_goes_on_without_the_requeue_pi_operations() {
    // FUTEX_PRIVATE_FLAG, FUTEX_CLOCK_REALTIME
    let flags = [0, 128, 256, 128 | 256];
    for call in calls::FUTEX {
        for operation in (0..=13).filter(|o| !REQUEUE_PI.contains(o)) {
            for flag in flags {
                let arguments = [0x1000, u64::from(operation | flag), 1];
                assert_eq!(judge(*call, arguments), ALLOW, "operation {operation}");
            }
        }
        for operation in REQUEUE_PI {
            for flag in flags {
                let arguments = [0x1000, u64::from(operation | flag), 1];
                assert_eq!(judge(*call, arguments), refuse(ENOSYS), "{operation}");
                let arguments = [0x1000, u64::from(operation | flag) | 1 << 32, 1];
                assert_eq!(judge(*call, arguments), refuse(ENOSYS), "{operation}");
            }
        }
    }
}

#[test]
fn clone_goes_on_without_a_new_namespace() {
    // what the C library passes for a thread, for `fork` and for `vfork`
    let thread = 0x003d_0f00;
    for flags in [thread, 0x0120_0011, 0x4111, 0] {
        assert_eq!(judge(calls::CLONE, [flags, 0, 0]), ALLOW, "{flags:#x}");
    }
    // mount, cgroup, UTS, IPC, user, pid, network
    let namespaces = [0x0002_0000u64, 0x0200_0000, 0x0400_0000, 0x0800_0000];
    let namespaces = namespaces
        .into_iter()
        .chain([0x1000_0000, 0x2000_0000, 0x4000_0000]);
    let mut all = 0;
    for namespace in namespaces {
        all |= namespace;
        assert_eq!(judge(calls::CLONE, [namespace, 0, 0]), refuse(EPERM));
        assert_eq!(judge(calls::CLONE, [namespace | 0x11, 0, 0]), refuse(EPERM));
        assert_eq!(
            judge(calls::CLONE, [namespace | thread, 0, 0]),
            refuse(EPERM)
        );
    }
    assert_eq!(all, u64::from(NAMESPACES));
}

/// What a thread under the filter saw of the kernel.
#[derive(Debug, PartialEq)]
struct Seen {
    unix: bool,
    udp: bool,
    route: bool,
    ping: Option<Errno>,
    device_events: Option<Errno>,
    packet: Option<Errno>,
    in_a_thread_started_later: Option<Errno>,
    a_program_ran: bool,
}

/// The error of opening such a socket, `None` when it opened.
fn refused(
    family: rustix::net::AddressFamily,
    kind: rustix::net::SocketType,
    protocol: Option<rustix::net::Protocol>,
) -> Option<Errno> {
    rustix::net::socket(family, kind, protocol)
        .err()
        .map(Errno::from)
}

fn look_around() -> Seen {
    use rustix::net::{ipproto, netlink, AddressFamily, SocketType};
    let device_events = || {
        let protocol = Some(netlink::KOBJECT_UEVENT);
        refused(AddressFamily::NETLINK, SocketType::RAW, protocol)
    };
    Seen {
        unix: refused(AddressFamily::UNIX, SocketType::STREAM, None).is_none(),
        udp: refused(AddressFamily::INET, SocketType::DGRAM, None).is_none(),
        route: refused(AddressFamily::NETLINK, SocketType::RAW, None).is_none(),
        ping: refused(AddressFamily::INET, SocketType::DGRAM, Some(ipproto::ICMP)),
        device_events: device_events(),
        packet: refused(AddressFamily::PACKET, SocketType::RAW, None),
        in_a_thread_started_later: std::thread::spawn(device_events).join().ok().flatten(),
        a_program_ran: std::process::Command::new("true")
            .status()
            .is_ok_and(|status| status.success()),
    }
}

#[test]
fn the_kernel_takes_the_filter_and_judges_by_it() {
    // its thread runs `true`: no other test may reap that child meanwhile
    let _only_one = crate::CHILDREN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // the filter stays on the thread that installs it: a thread of its own
    let seen = std::thread::spawn(|| {
        crate::set_no_new_privileges().expect("no new privileges");
        match refuse_dangerous_calls() {
            Ok(true) => Some(look_around()),
            // a kernel (or the emulator of the ARM tests) without seccomp filters
            Ok(false) => None,
            Err(error) => {
                assert_eq!(error, Errno(0), "the kernel refused the program");
                None
            }
        }
    });
    let Some(seen) = seen.join().expect("the filtered thread ended") else {
        assert!(!available());
        return;
    };
    let wanted = Seen {
        unix: true,
        udp: true,
        route: true,
        ping: Some(Errno(EPROTONOSUPPORT as i32)),
        device_events: Some(Errno(EPROTONOSUPPORT as i32)),
        packet: Some(Errno(EAFNOSUPPORT as i32)),
        in_a_thread_started_later: Some(Errno(EPROTONOSUPPORT as i32)),
        a_program_ran: true,
    };
    assert_eq!(seen, wanted);
}

#[test]
fn a_reader_starts_no_program() {
    let judge = |number: u32| {
        let data = data(calls::ARCHITECTURE, number, [0; 3]);
        run(&no_programs(), &data).expect("it ends in a verdict").0
    };
    for number in 0..500 {
        let wanted = if calls::PROGRAMS.contains(&number) {
            refuse(EPERM)
        } else {
            ALLOW
        };
        assert_eq!(judge(number), wanted, "{number}");
    }
    let _only_one = crate::CHILDREN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let ran = std::thread::spawn(|| {
        crate::set_no_new_privileges().expect("no new privileges");
        let on = refuse_programs().expect("the kernel takes the program");
        let ran = std::process::Command::new("true").status();
        on.then(|| ran.map_err(|e| e.kind()).map(|s| s.success()))
    });
    match ran.join().expect("the filtered thread ended") {
        Some(ran) => assert_eq!(ran, Err(std::io::ErrorKind::PermissionDenied)),
        None => assert!(!available()),
    }
}

#[test]
fn without_no_new_privileges_the_kernel_refuses_the_filter() {
    if !available() || crate::euid() == 0 {
        // nothing to refuse; root may filter without the promise
        return;
    }
    let answer = std::thread::spawn(refuse_dangerous_calls).join();
    assert_eq!(answer.ok(), Some(Err(Errno(13))));
}

/// What only computes: the calls of the list go on, every other number and every other table
/// is refused – judged by the program, then asked of the kernel.
#[cfg(target_arch = "x86_64")]
#[test]
fn who_only_computes_opens_nothing_and_starts_nothing() {
    let wanted = ultar_sysfilter::NUR_RECHNEN;
    let program = only(&wanted).expect("it fits");
    for number in (0..1024).chain([0x4000_0000, 0x4000_0001, u32::MAX]) {
        let verdict = match wanted.erlaubt(u64::from(number)) {
            true => ALLOW,
            false => refuse(EPERM),
        };
        let data = data(calls::ARCHITECTURE, number, [0; 3]);
        assert_eq!(run(&program, &data).map(|r| r.0), Some(verdict), "{number}");
    }
    let foreign = data(0x4000_0003, 1, [0; 3]);
    assert_eq!(run(&program, &foreign).map(|r| r.0), Some(refuse(ENOSYS)));

    let _only_one = crate::CHILDREN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let file = std::env::temp_dir().join(format!("ultar-sys-only-{}", std::process::id()));
    let made = file.clone();
    let seen = std::thread::spawn(move || {
        crate::set_no_new_privileges().expect("no new privileges");
        if allow_only(&ultar_sysfilter::NUR_RECHNEN).is_err() {
            return None;
        }
        let sum = std::thread::spawn(|| (1..=10u64).sum::<u64>());
        Some((
            std::fs::read("/proc/self/status")
                .map_err(|e| e.kind())
                .err(),
            std::fs::write(&made, "x").map_err(|e| e.kind()).err(),
            std::net::UdpSocket::bind("127.0.0.1:0")
                .map_err(|e| e.kind())
                .err(),
            std::process::Command::new("true")
                .status()
                .map_err(|e| e.kind())
                .err(),
            sum.join().ok(),
        ))
    });
    let no = Some(std::io::ErrorKind::PermissionDenied);
    match seen.join().expect("the narrowed thread ended") {
        Some(seen) => assert_eq!(seen, (no, no, no, no, Some(55))),
        None => assert!(!available()),
    }
    assert!(!file.exists());
}
