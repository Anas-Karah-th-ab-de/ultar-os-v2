//! The mesh port and the kernel's firewall (SECURITY-AUDIT S-10, plan 5.7). The shipped rule
//! opens port 47810 only to sockets of the mesh's own user (`offen 47810 nutzer 833` in
//! rootfs/etc/ultar/firewall): from outside the port is reachable exactly while this service
//! listens on it. The service needs no right over the firewall for that, and nothing is left
//! open when it is switched off or ends – its sockets end with it. These tests hold the two
//! halves together.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use ultar_mesh::net::{Announcing, Net, PORT};
use ultar_mesh::secure::Keys;

fn repo(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

/// A port free for TCP and UDP right now.
fn free_port() -> u16 {
    for _ in 0..50 {
        let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let port = tcp.local_addr().unwrap().port();
        if UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).is_ok() {
            return port;
        }
    }
    panic!("no free port");
}

/// Whether nothing holds `port` any more (TCP listener and UDP socket).
fn free(port: u16) -> bool {
    TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).is_ok()
        && UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).is_ok()
}

#[test]
fn switched_off_the_mesh_holds_no_socket_on_its_port() {
    let port = free_port();
    let (events, _arrived) = mpsc::channel();
    let announce = Announcing {
        port,
        to: SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
    };
    let net = Net::start(
        Keys::generate().unwrap(),
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
        Some(announce),
        events,
    )
    .unwrap();
    assert_eq!(net.port(), port);
    assert!(
        TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).is_err(),
        "on: the service listens on the port"
    );
    assert!(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).is_err());
    // what the service does when the person switches the mesh off (service.rs set_enabled)
    net.stop();
    drop(net);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !free(port) {
        assert!(
            Instant::now() < deadline,
            "off: a socket of the mesh is still on port {port}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// `key = <number>` of a TOML line without indentation.
fn number(text: &str, key: &str) -> Option<u32> {
    text.lines().find_map(|line| {
        let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
        rest.trim().parse().ok()
    })
}

#[test]
fn the_firewall_opens_the_mesh_port_to_the_mesh_user_only() {
    let service = repo("rootfs/etc/ultar/services/mesh.toml");
    let user = number(&service, "user").expect("mesh.toml: user");
    assert_ne!(user, 0, "the mesh runs as a user of its own");
    // it opens nothing itself: no kernel right (net_admin would let it change the firewall)
    assert!(
        !service
            .lines()
            .any(|l| l.trim_start().starts_with("rights")),
        "mesh.toml keeps no kernel right"
    );
    let rules = repo("rootfs/etc/ultar/firewall");
    let rules: Vec<&str> = rules
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();
    let tcp = format!("offen {PORT} nutzer {user}");
    let udp = format!("offen udp {PORT} nutzer {user}");
    assert!(rules.contains(&tcp.as_str()), "{tcp}");
    assert!(rules.contains(&udp.as_str()), "{udp}");
    // never open for everybody
    let port = PORT.to_string();
    for rule in rules.iter().filter(|r| r.starts_with("offen ")) {
        let words: Vec<&str> = rule.split_whitespace().collect();
        if words.contains(&port.as_str()) {
            assert!(
                words.ends_with(&["nutzer", user.to_string().as_str()]),
                "{rule}"
            );
        }
    }
}
