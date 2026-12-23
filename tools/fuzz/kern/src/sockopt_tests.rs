use crate::sockopt::{ignored, Family};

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
    // TCP_NODELAY, TCP_KEEPIDLE, TCP_QUICKACK, TCP_USER_TIMEOUT; IP_TOS, IP_ADD_MEMBERSHIP
    for (level, opt) in [(6, 1), (6, 4), (6, 12), (6, 18), (0, 1), (0, 35)] {
        assert_eq!(ignored(TCP, level, opt), Ok(()), "{level} {opt}");
    }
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
