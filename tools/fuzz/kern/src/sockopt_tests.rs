use crate::sockopt::{ignored, Family};
use ultar_tcp::alive::Wish;

const TCP: Family = Family::Inet { stream: true };
const UDP: Family = Family::Inet { stream: false };
const REFUSED: Result<(), i64> = Err(-92);

#[test]
fn wishes_are_taken() {
    // SO_REUSEADDR, SO_BROADCAST, SO_SNDBUF, SO_RCVBUF, SO_KEEPALIVE, SO_LINGER, SO_REUSEPORT
    for opt in [2, 6, 7, 8, 9, 13, 15] {
        for f in [TCP, UDP, Family::Unix, Family::Kernel] {
            assert_eq!(ignored(f, 1, opt), Ok(()), "{f:?} {opt}");
        }
    }
    // TCP_NODELAY, TCP_QUICKACK; IP_TOS, IP_ADD_MEMBERSHIP
    for (level, opt) in [(6, 1), (6, 12), (0, 1), (0, 35)] {
        assert_eq!(ignored(TCP, level, opt), Ok(()), "{level} {opt}");
    }
}

/// What the programs of the system and the libraries below them set (Rust's std, socket2, rustix, glibc,
/// GLib, GStreamer, libcurl, NSS, libudev, Wine): each one that is refused may end the program.
#[test]
fn what_the_system_sets_is_taken() {
    let every = [
        ("SO_REUSEADDR", 2),
        ("SO_BROADCAST", 6),
        ("SO_SNDBUF", 7),
        ("SO_RCVBUF", 8),
        ("SO_KEEPALIVE", 9),
        ("SO_OOBINLINE", 10),
        ("SO_PRIORITY", 12),
        ("SO_LINGER", 13),
        ("SO_REUSEPORT", 15),
        ("SO_PASSCRED", 16),
        ("SO_RCVLOWAT", 18),
        ("SO_TIMESTAMP", 29),
        ("SO_SNDBUFFORCE", 32),
        ("SO_RCVBUFFORCE", 33),
        ("SO_TIMESTAMPNS", 35),
        ("SO_TIMESTAMP_NEW", 63),
    ];
    for (name, opt) in every {
        for f in [TCP, UDP, Family::Unix, Family::Kernel] {
            assert_eq!(ignored(f, 1, opt), Ok(()), "{f:?} {name}");
        }
    }
}

#[test]
fn what_the_system_sets_on_internet_sockets_is_taken() {
    let ip = [
        ("IP_TOS", 1),
        ("IP_TTL", 2),
        ("IP_PKTINFO", 8),
        ("IP_MTU_DISCOVER", 10),
        ("IP_RECVERR", 11),
        ("IP_RECVTTL", 12),
        ("IP_BIND_ADDRESS_NO_PORT", 24),
        ("IP_MULTICAST_IF", 32),
        ("IP_MULTICAST_TTL", 33),
        ("IP_MULTICAST_LOOP", 34),
        ("IP_ADD_MEMBERSHIP", 35),
        ("IP_DROP_MEMBERSHIP", 36),
    ];
    for (name, opt) in ip {
        for f in [TCP, UDP] {
            assert_eq!(ignored(f, 0, opt), Ok(()), "{f:?} {name}");
        }
    }
    let tcp = [
        ("TCP_NODELAY", 1),
        ("TCP_MAXSEG", 2),
        ("TCP_CORK", 3),
        ("TCP_KEEPIDLE", 4),
        ("TCP_KEEPINTVL", 5),
        ("TCP_KEEPCNT", 6),
        ("TCP_DEFER_ACCEPT", 9),
        ("TCP_QUICKACK", 12),
        ("TCP_USER_TIMEOUT", 18),
        ("TCP_NOTSENT_LOWAT", 25),
    ];
    // (acted on in `socket/alive.rs`, or taken here: one of the two)
    for (name, opt) in tcp {
        let acted_on = Wish::of(6, opt).is_some();
        assert_eq!(ignored(TCP, 6, opt).is_ok(), !acted_on, "{name}");
    }
    // the filter of a device event socket (libudev), NETLINK_EXT_ACK, NETLINK_GET_STRICT_CHK
    for (level, opt) in [(1, 26), (270, 11), (270, 12)] {
        assert_eq!(ignored(Family::Kernel, level, opt), Ok(()), "{level} {opt}");
    }
}

/// Timeouts are acted on, never only taken: one that gets as far as these lists is refused.
#[test]
fn a_timeout_is_never_only_taken() {
    for f in [TCP, UDP, Family::Unix, Family::Kernel] {
        for opt in [20, 21] {
            assert_eq!(ignored(f, 1, opt), REFUSED, "{f:?} {opt}");
        }
    }
}

/// Neither are the times of keep-alive and the user timeout of a connection (TCP_KEEPIDLE, TCP_KEEPINTVL,
/// TCP_KEEPCNT, TCP_USER_TIMEOUT).
#[test]
fn whether_anybody_is_there_is_never_only_taken() {
    for opt in [4, 5, 6, 18] {
        assert!(Wish::of(6, opt).is_some(), "{opt}");
        assert_eq!(ignored(TCP, 6, opt), REFUSED, "{opt}");
    }
    assert_eq!(Wish::of(1, 9), Some(Wish::On), "SO_KEEPALIVE");
}

/// Options a program relies on for what it sends, to whom, or what it lets in.
#[test]
fn what_a_program_relies_on_is_refused() {
    // TCP_ULP (kernel TLS), TCP_MD5SIG, TCP_FASTOPEN, TCP_AO; SOL_TLS TLS_TX
    for (level, opt) in [(6, 31), (6, 14), (6, 23), (6, 30), (6, 38), (282, 1)] {
        assert_eq!(ignored(TCP, level, opt), REFUSED, "{level} {opt}");
    }
    // SO_BINDTODEVICE, SO_ATTACH_FILTER, SO_ATTACH_BPF, SO_MARK, SO_ZEROCOPY, SO_BINDTOIFINDEX
    for opt in [25, 26, 50, 36, 60, 62] {
        assert_eq!(ignored(TCP, 1, opt), REFUSED, "{opt}");
        assert_eq!(ignored(Family::Unix, 1, opt), REFUSED, "{opt}");
    }
    // IP_TRANSPARENT, IP_HDRINCL, IP_IPSEC_POLICY; IPv6 options on an IPv4 socket; TCP options on UDP
    for (f, level, opt) in [(TCP, 0, 19), (UDP, 0, 3), (UDP, 0, 16), (TCP, 41, 26), (UDP, 6, 1)] {
        assert_eq!(ignored(f, level, opt), REFUSED, "{level} {opt}");
    }
    // numbers nobody assigned
    for (level, opt) in [(1, 9999), (0, 9999), (6, 9999), (9999, 1), (u64::MAX, u64::MAX)] {
        assert_eq!(ignored(TCP, level, opt), REFUSED);
    }
}
