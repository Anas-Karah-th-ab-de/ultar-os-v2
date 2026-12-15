//! Who is at the other end of a TCP connection on this device: the user id the kernel lists
//! for each local socket in its table of IPv4 TCP connections (`/proc/net/tcp`).
//!
//! The browser's gate for its full engine (`apps/ultar-web`, `privacy::gate`) listens on
//! 127.0.0.1 and serves only connections of its own user: a TCP connection carries no
//! credentials of its own (there is no `SO_PEERCRED` for TCP), but both of its ends are rows of
//! this table, each with the user id of the process that opened it. The format is the same on
//! the kernel 3.10 of the TV box and on current kernels.

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};

/// The kernel's table of IPv4 TCP connections.
const TCP_TABLE: &str = "/proc/net/tcp";
/// State of an established connection in the table.
const ESTABLISHED: &str = "01";

/// The user ids of both ends of the established local connection from `client` to `server`,
/// as `(client's, server's)`; `None` when the table does not list both ends.
pub fn loopback_users(
    client: SocketAddrV4,
    server: SocketAddrV4,
) -> io::Result<Option<(u32, u32)>> {
    let table = std::fs::read_to_string(TCP_TABLE)?;
    Ok(users_in(&table, client, server))
}

/// [`loopback_users`] on the text of a table.
pub fn users_in(table: &str, client: SocketAddrV4, server: SocketAddrV4) -> Option<(u32, u32)> {
    let mut client_uid = None;
    let mut server_uid = None;
    for row in table.lines().skip(1) {
        let Some((local, remote, uid)) = established(row) else {
            continue;
        };
        if local == client && remote == server {
            client_uid = Some(uid);
        } else if local == server && remote == client {
            server_uid = Some(uid);
        }
    }
    Some((client_uid?, server_uid?))
}

/// Local address, remote address and user id of an established connection in one row.
fn established(row: &str) -> Option<(SocketAddrV4, SocketAddrV4, u32)> {
    // sl local_address rem_address st tx_queue:rx_queue tr:tm->when retrnsmt uid timeout inode
    let f: Vec<&str> = row.split_whitespace().collect();
    if f.len() < 8 || f[3] != ESTABLISHED {
        return None;
    }
    Some((address(f[1])?, address(f[2])?, f[7].parse().ok()?))
}

/// `0100007F:1F90` – the address as the kernel keeps it in memory (network order), printed
/// as a number of this machine, then the port in hex.
fn address(text: &str) -> Option<SocketAddrV4> {
    let (ip, port) = text.split_once(':')?;
    if ip.len() != 8 || port.len() != 4 {
        return None;
    }
    let ip = u32::from_str_radix(ip, 16).ok()?;
    let port = u16::from_str_radix(port, 16).ok()?;
    Some(SocketAddrV4::new(Ipv4Addr::from(ip.to_ne_bytes()), port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::{TcpListener, TcpStream};

    fn v4(text: &str) -> SocketAddrV4 {
        text.parse().unwrap()
    }

    /// Kernel 3.10 (the TV box): a browser (uid 10012) listening on 127.0.0.1:41000, the
    /// engine (same uid) and another app (uid 10020) connected to it, and a connection out.
    #[cfg(target_endian = "little")]
    const TABLE: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:A028 00000000:0000 0A 00000000:00000000 00:00000000 00000000 10012        0 4410 1 d6b1c000 100 0 0 10 0
   1: 0100007F:A028 0100007F:C350 01 00000000:00000000 00:00000000 00000000 10012        0 4415 1 d6b1c400 20 4 30 10 -1
   2: 0100007F:C350 0100007F:A028 01 00000000:00000000 00:00000000 00000000 10012        0 4414 1 d6b1c800 20 4 30 10 -1
   3: 0100007F:A028 0100007F:D431 01 00000000:00000000 00:00000000 00000000 10012        0 4420 1 d6b1cc00 20 4 30 10 -1
   4: 0100007F:D431 0100007F:A028 01 00000000:00000000 00:00000000 00000000 10020        0 4419 1 d6b1d000 20 4 30 10 -1
   5: 0F02000A:B1C2 0E25B85D:01BB 01 00000000:00000000 00:00000000 00000000 10012        0 4500 1 d6b1d400 20 4 30 10 -1
   6: 0100007F:E000 0100007F:A028 06 00000000:00000000 00:00000000 00000000 10012        0 0 3 d6b1d800
";

    #[test]
    #[cfg(target_endian = "little")]
    fn both_ends_of_a_local_connection_are_found_with_their_users() {
        let server = v4("127.0.0.1:41000");
        assert_eq!(
            users_in(TABLE, v4("127.0.0.1:50000"), server),
            Some((10012, 10012))
        );
        assert_eq!(
            users_in(TABLE, v4("127.0.0.1:54321"), server),
            Some((10020, 10012))
        );
        // a connection in another state (time wait) or not listed is nobody's
        assert_eq!(users_in(TABLE, v4("127.0.0.1:57344"), server), None);
        assert_eq!(users_in(TABLE, v4("127.0.0.1:50001"), server), None);
        // the way out is no local connection of the server
        assert_eq!(users_in(TABLE, v4("10.0.2.15:45506"), server), None);
        assert_eq!(address("0E25B85D:01BB"), Some(v4("93.184.37.14:443")));
        assert_eq!(address("0100007F:A0"), None);
        assert_eq!(address("XX00007F:A028"), None);
    }

    #[test]
    fn the_kernel_lists_a_connection_of_this_process_under_its_own_user() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(server) = listener.local_addr().unwrap() else {
            unreachable!()
        };
        let client = TcpStream::connect(server).unwrap();
        let (mut accepted, _) = listener.accept().unwrap();
        let std::net::SocketAddr::V4(from) = client.local_addr().unwrap() else {
            unreachable!()
        };
        let (a, b) = loopback_users(from, server)
            .unwrap()
            .expect("both ends listed");
        let own = std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m));
        assert_eq!(a, b);
        assert_eq!(Ok(a), own.map_err(|e| e.kind()));
        drop(client);
        let _ = accepted.read(&mut [0u8; 1]);
    }
}
