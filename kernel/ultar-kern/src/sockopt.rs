//! Which `setsockopt` options are taken without doing anything, and which are refused (OFFEN-PLAN 7.33,
//! PROD-1 K-4). Pure, tested on the host (`tools/fuzz/kern`).
//!
//! Before 23.12.2026 every option the kernel does not know was answered with success. For a wish
//! ("keep the buffer small", "no delay") that is right: nothing the program relies on is missing. For an
//! option that changes what is sent or to whom it is dangerous: a program that hands its TLS keys to the
//! kernel (`TCP_ULP` "tls") and is told "done" sends its records in the clear; one that binds itself to
//! its VPN's interface (`SO_BINDTODEVICE`) sends around it; one that filters what it receives
//! (`SO_ATTACH_FILTER`) sees everything. Those are refused with `ENOPROTOOPT`, as a Linux built without
//! them does, and programs take their other way.
//!
//! The two timeouts (`SO_RCVTIMEO`, `SO_SNDTIMEO`) are not in these lists: the kernel acts on them, on
//! every kind of socket (`uds::setsockopt`, `socket::set_timeout`), and a call that gets here with one of
//! them is refused rather than told a limit that does not hold. A list that says no to something programs
//! of the system need stops the whole system (23.12.2026: every connection to the bus sets both), so what
//! they and the libraries below them set stands in `sockopt_tests.rs`, name by name. The same goes for the
//! keep-alive times and the user timeout of a TCP connection (`socket/alive.rs`).

const ENOPROTOOPT: i64 = 92;

/// The family of the socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// TCP or UDP over IPv4 (`stream`: TCP).
    Inet { stream: bool },
    /// The same over IPv6 (and mapped IPv4).
    Inet6 { stream: bool },
    Unix,
    /// Netlink and other kernel sockets.
    Kernel,
}

/// `SOL_SOCKET`: wishes about buffers, priority, time stamps (63 to 65: their numbers with 64-bit
/// time), keeping a connection alive or reusing an address, `SO_PASSCRED` (acted on where credentials
/// exist, on Unix and netlink sockets: `uds::setsockopt`).
const SOCKET: [u64; 27] = [1, 2, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 16, 18, 29, 32, 33, 35, 37, 40, 45, 46, 47, 49, 63, 64, 65];
/// `IPPROTO_IP`: type of service, time to live, errors, path MTU, packet information, multicast (its
/// packets come in without a membership).
const IP: [u64; 16] = [1, 2, 6, 7, 8, 10, 11, 12, 13, 15, 24, 32, 33, 34, 35, 36];
/// `IPPROTO_TCP`: no delay, segment size, cork, retries, window, quick ACK, low-water mark.
const TCP: [u64; 10] = [1, 2, 3, 7, 8, 9, 10, 12, 25, 37];

/// `IPPROTO_IPV6`: hop limits, multicast, path MTU, errors, packet information, traffic class, address
/// choice (`IPV6_V6ONLY` is acted on: `socket::set_only_v6`).
const IPV6: [u64; 17] = [16, 17, 18, 19, 20, 21, 23, 24, 25, 33, 49, 51, 62, 66, 67, 70, 72];

/// The answer to an option nothing in the kernel acts on: `Ok` for a wish, else `ENOPROTOOPT`.
pub fn ignored(family: Family, level: u64, opt: u64) -> Result<(), i64> {
    let wish = match (level, family) {
        // a socket of the kernel: a filter there (libudev) only saves work, the reader looks again
        (1, Family::Kernel) => SOCKET.contains(&opt) || matches!(opt, 26 | 27),
        (1, _) => SOCKET.contains(&opt),
        (0, Family::Inet { .. } | Family::Inet6 { .. }) => IP.contains(&opt),
        (41, Family::Inet6 { .. }) => IPV6.contains(&opt),
        (6, Family::Inet { stream: true } | Family::Inet6 { stream: true }) => TCP.contains(&opt),
        // netlink's own: extended acknowledgements, strict checks, packet information, broadcast errors
        (270, Family::Kernel) => matches!(opt, 1..=5 | 8..=12),
        _ => false,
    };
    if wish { Ok(()) } else { Err(-ENOPROTOOPT) }
}
