//! What this process's network has sent out so far, by the kernel's own counters
//! (`/proc/self/net/snmp`, `snmp6`): every attempt counts, also one that fails.

/// Attempts to reach somebody.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Attempts {
    /// TCP connections opened (`ActiveOpens`; the kernel counts IPv4 and IPv6 together).
    pub tcp: u64,
    /// UDP packets sent (IPv4 and IPv6).
    pub udp: u64,
}

/// The counters now; `None` when the kernel does not offer them.
pub fn attempts() -> Option<Attempts> {
    let snmp = std::fs::read_to_string("/proc/self/net/snmp").ok()?;
    // without IPv6 there is no such file
    let snmp6 = std::fs::read_to_string("/proc/self/net/snmp6").unwrap_or_default();
    parse(&snmp, &snmp6)
}

fn parse(snmp: &str, snmp6: &str) -> Option<Attempts> {
    // two lines a group: the names, then the values
    let of = |group: &str, name: &str| -> Option<u64> {
        let mut lines = snmp.lines().filter_map(|l| l.strip_prefix(group));
        let at = lines.next()?.split_whitespace().position(|n| n == name)?;
        lines.next()?.split_whitespace().nth(at)?.parse().ok()
    };
    let six = snmp6
        .lines()
        .find_map(|l| l.strip_prefix("Udp6OutDatagrams"))
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0);
    Some(Attempts {
        tcp: of("Tcp:", "ActiveOpens")?,
        udp: of("Udp:", "OutDatagrams")? + six,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNMP: &str = "Ip: Forwarding\nIp: 1\nTcp: RtoAlgorithm ActiveOpens PassiveOpens\n\
        Tcp: 1 7 3\nUdp: InDatagrams NoPorts InErrors OutDatagrams\nUdp: 9 0 0 5\n";

    #[test]
    fn the_columns_are_found_by_name_and_both_protocols_count() {
        let six = "Ip6InReceives 4\nUdp6OutDatagrams                \t2\n";
        assert_eq!(parse(SNMP, six), Some(Attempts { tcp: 7, udp: 7 }));
        assert_eq!(parse(SNMP, ""), Some(Attempts { tcp: 7, udp: 5 }));
        assert_eq!(parse("", six), None);
        assert_eq!(parse("Tcp: ActiveOpens\n", six), None);
    }
}
