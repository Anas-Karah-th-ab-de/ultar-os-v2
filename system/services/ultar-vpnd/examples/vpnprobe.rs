//! A full WireGuard tunnel of this service under the Ultar kernel against a real far side
//! (`tools/kern-test/vpn-e2e.sh`): `vpnprobe server <port>` runs on the host of the QEMU machine, answers
//! the handshake and sends every UDP datagram that comes through the tunnel back; `vpnprobe client <ip>
//! <port>` runs in the guest and drives [`VpnService`] as the network service does. Verdict line of the
//! client: `VPNPROBE: ALLES OK`. The keys are made up for this test and stand here.

use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::vpn::{ImportOutcome, VpnOutcome, VpnStatus};
use ultar_vpnd::ultar::control;
use ultar_vpnd::VpnService;

const SERVER: [u8; 32] = [0x11; 32];
const CLIENT: [u8; 32] = [0x22; 32];
/// Somewhere in the internet: only the tunnel can bring an answer from there.
const FAR: &str = "93.184.216.34:7";

fn public(secret: [u8; 32]) -> [u8; 32] {
    PublicKey::from(&StaticSecret::from(secret)).to_bytes()
}

/// The answer to an IPv4 UDP packet: addresses and ports changed over (both checksums stay right).
fn turned(p: &[u8]) -> Option<Vec<u8>> {
    let head = usize::from(p.first()? & 15) * 4;
    if p[0] >> 4 != 4 || p.len() < head + 8 || p[9] != 17 {
        return None;
    }
    let mut a = p.to_vec();
    a[12..16].copy_from_slice(&p[16..20]);
    a[16..20].copy_from_slice(&p[12..16]);
    a[head..head + 2].copy_from_slice(&p[head + 2..head + 4]);
    a[head + 2..head + 4].copy_from_slice(&p[head..head + 2]);
    Some(a)
}

fn server(port: u16) -> std::io::Result<()> {
    let udp = UdpSocket::bind(("127.0.0.1", port))?;
    let mut tunn = Tunn::new(
        StaticSecret::from(SERVER),
        PublicKey::from(public(CLIENT)),
        None,
        None,
        1,
        None,
    );
    let (mut a, mut b, mut c) = (vec![0; 65536], vec![0; 65536], vec![0; 65536]);
    println!("server on {port}");
    loop {
        let (n, from) = udp.recv_from(&mut a)?;
        let mut data = &a[..n];
        loop {
            match tunn.decapsulate(Some(from.ip()), data, &mut b) {
                TunnResult::WriteToNetwork(p) => {
                    udp.send_to(p, from)?;
                    data = &[];
                }
                TunnResult::WriteToTunnelV4(p, _) => {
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

/// A datagram to [`FAR`] and back within `wait`.
fn far_answers(wait: Duration) -> bool {
    let Ok(s) = UdpSocket::bind("0.0.0.0:0") else {
        return false;
    };
    let end = Instant::now() + wait;
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    let mut b = [0; 32];
    while Instant::now() < end {
        let sent = s.send_to(b"durch den tunnel", FAR).is_ok();
        if sent && matches!(s.recv_from(&mut b), Ok((16, from)) if from.to_string() == FAR) {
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

fn refused() -> bool {
    let sent = UdpSocket::bind("0.0.0.0:0").and_then(|s| s.send_to(b"x", FAR));
    sent.is_err_and(|e| e.raw_os_error() == Some(101))
}

fn client(ip: &str, port: &str) -> u32 {
    use base64::Engine;
    let text = |k: [u8; 32]| base64::engine::general_purpose::STANDARD.encode(k);
    let conf = format!(
        "[Interface]\nPrivateKey = {}\nAddress = 10.9.0.2/32\nDNS = 10.9.0.1\n[Peer]\nPublicKey = {}\n\
         Endpoint = {ip}:{port}\nAllowedIPs = 0.0.0.0/0, ::/0\nPersistentKeepalive = 5\n",
        text(CLIENT),
        text(public(SERVER))
    );
    let mut c = Checks(0);
    let state = PathBuf::from("/tmp/vpnprobe");
    let mut s = VpnService::new("/".into(), state);
    c.check(s.state().available, "the VPN is available");
    c.check(
        s.import("probe", &conf) == ImportOutcome::Done,
        "a tunnel from a .conf file",
    );
    // the lease of the card
    std::thread::sleep(Duration::from_secs(4));
    c.check(s.set(true, None) == VpnOutcome::Done, "switched on");
    c.check(
        lock() == format!("nur {ip} {port}"),
        &format!("the lock holds ({})", lock()),
    );
    c.check(
        far_answers(Duration::from_secs(20)),
        "the internet answers through the tunnel",
    );
    // (the numbers of the tunnel are read four times a second)
    let end = Instant::now() + Duration::from_secs(3);
    while s.state().status != VpnStatus::Up && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    c.check(
        s.state().status == VpnStatus::Up,
        &format!("state {:?}", s.state().status),
    );
    // the service ends without switching off (crash): the lock stays, the next one restores the tunnel
    drop(s);
    std::thread::sleep(Duration::from_millis(500));
    c.check(refused(), "without the service nothing leaves");
    let mut s = VpnService::new("/".into(), PathBuf::from("/tmp/vpnprobe"));
    c.check(
        s.set(true, Some("probe".into())) == VpnOutcome::Done,
        "the next service brings it back",
    );
    c.check(far_answers(Duration::from_secs(20)), "and it carries again");
    c.check(s.set(false, None) == VpnOutcome::Done, "switched off");
    std::thread::sleep(Duration::from_millis(500));
    c.check(lock() == "aus" && !refused(), "the lock is open");
    c.0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["server", port] => {
            if let Err(e) = server(port.parse().unwrap_or(0)) {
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
        _ => std::process::exit(2),
    }
}
