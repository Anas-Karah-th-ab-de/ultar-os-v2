//! A full WireGuard tunnel of this service under the Ultar kernel against a real far side
//! (`tools/kern-test/vpn-e2e.sh`): `vpnprobe server <port>` runs on the host of the QEMU machine, answers
//! the handshake and sends every UDP datagram that comes through the tunnel back; `vpnprobe client <ip>
//! <port>` runs in the guest and drives [`VpnService`] as the network service does. Verdict line of the
//! client: `VPNPROBE: ALLES OK`. The keys are made up for this test and stand here.
//!
//! On a device (`tools/geraet-oberflaeche/ablaeufe/vpn.txt`) the far side runs beside the real service, `vpnprobe
//! server <port> <address of the device>` (the kernel takes no loopback address for a server); `vpnprobe conf <ip>
//! <port>` prints the file of the tunnel, `vpnprobe ask <address:port>` says whether one datagram is answered
//! (`TUNNEL: antwortet`), not let out (`TUNNEL: gesperrt`) or gets nothing (`TUNNEL: schweigt`).

use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::vpn::{ImportOutcome, VpnOutcome, VpnStatus};
use ultar_vpnd::ultar::control;
use ultar_vpnd::VpnService;

const SERVER: [u8; 32] = [0x11; 32];
const CLIENT: [u8; 32] = [0x22; 32];
/// Somewhere in the internet: only the tunnel can bring an answer from there.
const FAR: &str = "93.184.216.34:7";
const FAR6: &str = "[2606:4700::1111]:7";
/// The device in QEMU's network, its router (behind it the other side) and an address nobody has.
const OWN: &str = "10.0.2.15";
const ROUTER: &str = "10.0.2.2";
const NOBODY: u8 = 77;
/// The name server of the network: not the device itself, so a question to it has to get past the lock.
const NAMES: &str = "10.0.2.3:53";

fn public(secret: [u8; 32]) -> [u8; 32] {
    PublicKey::from(&StaticSecret::from(secret)).to_bytes()
}

/// The answer to a UDP packet: addresses and ports changed over (the checksums stay right).
fn turned(p: &[u8]) -> Option<Vec<u8>> {
    let first = p.first()?;
    // where the header ends, where the addresses begin, how long one is, the next protocol
    let (head, at, len, proto) = match first >> 4 {
        4 => (usize::from(first & 15) * 4, 12, 4, p.get(9)?),
        6 => (40, 8, 16, p.get(6)?),
        _ => return None,
    };
    if p.len() < head + 8 || *proto != 17 {
        return None;
    }
    let mut a = p.to_vec();
    a[at..at + len].copy_from_slice(&p[at + len..at + 2 * len]);
    a[at + len..at + 2 * len].copy_from_slice(&p[at..at + len]);
    a[head..head + 2].copy_from_slice(&p[head + 2..head + 4]);
    a[head + 2..head + 4].copy_from_slice(&p[head..head + 2]);
    Some(a)
}

fn server(ip: &str, port: u16) -> std::io::Result<()> {
    let udp = UdpSocket::bind((ip, port))?;
    let mut tunn = Tunn::new(
        StaticSecret::from(SERVER),
        PublicKey::from(public(CLIENT)),
        None,
        None,
        1,
        None,
    );
    let (mut a, mut b, mut c) = (vec![0; 65536], vec![0; 65536], vec![0; 65536]);
    println!("server on {ip} {port}");
    loop {
        let (n, from) = udp.recv_from(&mut a)?;
        let mut data = &a[..n];
        loop {
            match tunn.decapsulate(Some(from.ip()), data, &mut b) {
                TunnResult::WriteToNetwork(p) => {
                    udp.send_to(p, from)?;
                    data = &[];
                }
                TunnResult::WriteToTunnelV4(p, _) | TunnResult::WriteToTunnelV6(p, _) => {
                    if let Some(back) = turned(p) {
                        if let TunnResult::WriteToNetwork(p) = tunn.encapsulate(&back, &mut c) {
                            udp.send_to(p, from)?;
                        }
                    }
                    break;
                }
                _ => break,
            }
        }
    }
}

struct Checks(u32);

impl Checks {
    fn check(&mut self, ok: bool, what: &str) {
        println!("{} {what}", if ok { "ok   " } else { "FEHLER" });
        self.0 += u32::from(!ok);
    }
}

/// A socket for the family of `far`.
fn socket(far: &str) -> std::io::Result<UdpSocket> {
    let any = if far.starts_with('[') {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    UdpSocket::bind(any)
}

/// A datagram to `far` and back within `wait`.
fn answers(far: &str, wait: Duration) -> bool {
    let Ok(s) = socket(far) else {
        return false;
    };
    let end = Instant::now() + wait;
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    let mut b = [0; 32];
    while Instant::now() < end {
        let sent = s.send_to(b"durch den tunnel", far).is_ok();
        if sent && matches!(s.recv_from(&mut b), Ok((16, from)) if from.to_string() == far) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn lock() -> String {
    let text = std::fs::read_to_string(control(Path::new("/"))).unwrap_or_default();
    text.lines().next().unwrap_or("?").to_owned()
}

fn refused(far: &str) -> bool {
    let sent = socket(far).and_then(|s| s.send_to(b"x", far));
    sent.is_err_and(|e| e.raw_os_error() == Some(101))
}

/// IPv6 of the whole device, as the setting `network.ipv6` switches it.
fn ipv6(on: bool) -> bool {
    let line = if on { "ipv6 an" } else { "ipv6 aus" };
    std::fs::write(std::path::Path::new("/").join("proc/ultar/firewall"), line).is_ok()
}

/// Whether `f` holds within three seconds (the numbers of the tunnel are read four times a second).
fn soon(f: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(3);
    while !f() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// The file of the tunnel to the other side.
fn conf(ip: &str, port: &str) -> String {
    use base64::Engine;
    let text = |k: [u8; 32]| base64::engine::general_purpose::STANDARD.encode(k);
    format!(
        "[Interface]\nPrivateKey = {}\nAddress = 10.9.0.2/32, fd00:9::2/128\nDNS = 10.9.0.1, fd00:9::1\n\
         [Peer]\nPublicKey = {}\n\
         Endpoint = {ip}:{port}\nAllowedIPs = 0.0.0.0/0, ::/0\nPersistentKeepalive = 5\n",
        text(CLIENT),
        text(public(SERVER))
    )
}

/// A name server on this device: every name has the address 10.0.2.`last`.
fn name_server(last: Arc<AtomicU8>) -> std::io::Result<()> {
    let udp = UdpSocket::bind("0.0.0.0:53")?;
    std::thread::spawn(move || {
        let mut b = [0u8; 600];
        while let Ok((n, from)) = udp.recv_from(&mut b[..512]) {
            // (an IPv6 address: none; the question ends with its kind and class)
            let four = n > 16 && b[n - 4..n - 2] == [0, 1];
            let mut a = b[..n].to_vec();
            (a[2], a[3], a[7]) = (0x81, 0x80, u8::from(four));
            if four {
                a.extend([0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 5, 0, 4, 10, 0, 2]);
                a.push(last.load(Ordering::Relaxed));
            }
            let _ = udp.send_to(&a, from);
        }
    });
    Ok(())
}

/// The server's name gets another address while the tunnel is on: it is found again, and nobody's
/// question for a name gets around the tunnel meanwhile.
fn moved(c: &mut Checks, port: &str) {
    let last = Arc::new(AtomicU8::new(NOBODY));
    let ready = name_server(last.clone()).and_then(|()| {
        std::fs::create_dir_all("/etc")?;
        std::fs::write("/etc/resolv.conf", format!("nameserver {OWN}\n"))?;
        let network = format!("static {OWN}/24 {ROUTER} {OWN}");
        std::fs::write("/sys/class/net/eth0/ultar_ipv4", network)
    });
    c.check(ready.is_ok(), &format!("a network with names ({ready:?})"));
    let mut s = VpnService::new("/".into(), PathBuf::from("/tmp/vpnprobe-name"));
    let imported = s.import("name", &conf("vpn.example", port)) == ImportOutcome::Done;
    let on = imported && s.set(true, None) == VpnOutcome::Done;
    let locked = |last: u8| lock() == format!("nur 10.0.2.{last} {port}");
    c.check(
        on && locked(NOBODY),
        &format!("a server with a name ({})", lock()),
    );
    c.check(
        !answers(FAR, Duration::from_secs(3)),
        "nobody is at its address",
    );
    last.store(2, Ordering::Relaxed);
    let leaks = Arc::new(AtomicU32::new(0));
    let (counted, begun) = (leaks.clone(), Instant::now());
    let others = std::thread::spawn(move || {
        while begun.elapsed() < Duration::from_secs(45) {
            let sent = socket(NAMES).and_then(|s| s.send_to(b"x", NAMES)).is_ok();
            counted.fetch_add(u32::from(sent), Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let mut back = false;
    while !back && begun.elapsed() < Duration::from_secs(90) {
        s.look_again();
        back = answers(FAR, Duration::from_millis(600));
    }
    let took = begun.elapsed().as_secs();
    c.check(
        back && locked(2),
        &format!("the server moved: found again after {took} s ({})", lock()),
    );
    let _ = others.join();
    let leaks = leaks.load(Ordering::Relaxed);
    c.check(
        leaks == 0,
        &format!("no other question got around the tunnel ({leaks})"),
    );
    c.check(s.set(false, None) == VpnOutcome::Done, "and off");
}

fn client(ip: &str, port: &str) -> u32 {
    let mut c = Checks(0);
    let state = PathBuf::from("/tmp/vpnprobe");
    let mut s = VpnService::new("/".into(), state);
    c.check(s.state().available, "the VPN is available");
    c.check(
        s.import("probe", &conf(ip, port)) == ImportOutcome::Done,
        "a tunnel from a .conf file",
    );
    // the lease of the card
    std::thread::sleep(Duration::from_secs(4));
    c.check(s.set(true, None) == VpnOutcome::Done, "switched on");
    c.check(
        lock() == format!("nur {ip} {port}"),
        &format!("the lock holds ({})", lock()),
    );
    let wait = Duration::from_secs(20);
    c.check(
        answers(FAR, wait),
        "the internet answers through the tunnel",
    );
    c.check(
        s.state().dns == ["10.9.0.1"],
        "IPv6 is off: no name server with an IPv6 address",
    );
    c.check(ipv6(true), "IPv6 on");
    c.check(
        answers(FAR6, wait),
        "and answers over IPv6 through the tunnel",
    );
    c.check(soon(|| s.state().dns.len() == 2), "both name servers");
    c.check(
        soon(|| s.state().status == VpnStatus::Up),
        &format!("state {:?}", s.state().status),
    );
    // the service ends without switching off (crash): the lock stays, the next one restores the tunnel
    drop(s);
    std::thread::sleep(Duration::from_millis(500));
    c.check(
        refused(FAR) && refused(FAR6),
        "without the service nothing leaves, over IPv6 neither",
    );
    let mut s = VpnService::new("/".into(), PathBuf::from("/tmp/vpnprobe"));
    c.check(
        s.set(true, Some("probe".into())) == VpnOutcome::Done,
        "the next service brings it back",
    );
    c.check(
        answers(FAR, wait) && answers(FAR6, wait),
        "and it carries again",
    );
    c.check(ipv6(false), "IPv6 off");
    c.check(s.set(false, None) == VpnOutcome::Done, "switched off");
    std::thread::sleep(Duration::from_millis(500));
    c.check(lock() == "aus" && !refused(FAR), "the lock is open");
    drop(s);
    moved(&mut c, port);
    c.0
}

/// What becomes of a datagram to `far` now.
fn ask(far: &str) -> &'static str {
    if refused(far) {
        "gesperrt"
    } else if answers(far, Duration::from_secs(8)) {
        "antwortet"
    } else {
        "schweigt"
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["server", port] | ["server", port, _] => {
            let ip = args.get(2).copied().unwrap_or("127.0.0.1");
            if let Err(e) = server(ip, port.parse().unwrap_or(0)) {
                eprintln!("server: {e}");
                std::process::exit(1);
            }
        }
        ["client", ip, port] => {
            let wrong = client(ip, port);
            println!(
                "VPNPROBE: {}",
                if wrong == 0 { "ALLES OK" } else { "FEHLER" }
            );
            std::process::exit(i32::from(wrong != 0));
        }
        ["conf", ip, port] => print!("{}", conf(ip, port)),
        ["ask", far] => println!("TUNNEL: {}", ask(far)),
        _ => std::process::exit(2),
    }
}
