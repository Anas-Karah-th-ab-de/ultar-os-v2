//! The tests' authentication server as a program: EAPOL frames as lines of hex digits in and out,
//! for a script that is the cable (`tools/kern-test/eap-partner.py`,
//! `tools/kern-test/eap-kabel.py`).
//!
//! `eap-partner <tls|peap|ttls> <1.2|1.3> <folder> [--wrong]`: writes its certificates into the
//! folder (`ca.pem`, `device.pem`, `device.key`; `other.pem`: an authority that signed nothing),
//! then answers. `ANGEMELDET <key>` and `ABGELEHNT` are lines too. `--wrong`: the server expects
//! another password.

#[path = "../tests/partner/mod.rs"]
mod partner;

use partner::{Certificates, Server, Wish, TLS12, TLS13};
use std::io::{BufRead, Write};
use ultar_eap::packet::{eapol, kind};

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes(line: &str) -> Vec<u8> {
    let digit = |i: usize| {
        line.get(i..i + 2)
            .and_then(|d| u8::from_str_radix(d, 16).ok())
    };
    (0..line.trim().len() / 2)
        .map_while(|i| digit(2 * i))
        .collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [method, version, folder, ..] = &a[..] else {
        eprintln!("eap-partner <tls|peap|ttls> <1.2|1.3> <folder> [--wrong]");
        std::process::exit(2);
    };
    let mut wish = Wish::new(match method.as_str() {
        "tls" => kind::TLS,
        "ttls" => kind::TTLS,
        _ => kind::PEAP,
    });
    wish.versions = if version == "1.2" { TLS12 } else { TLS13 };
    if a.iter().any(|a| a == "--wrong") {
        wish.password = "ein anderes".into();
    }
    let c = Certificates::make("radius.firma.example", false);
    let other = Certificates::make("radius.firma.example", false);
    for (name, text) in [
        ("ca.pem", &c.authority),
        ("other.pem", &other.authority),
        ("device.pem", &c.device),
        ("device.key", &c.device_key),
    ] {
        if let Err(e) = std::fs::write(format!("{folder}/{name}"), text) {
            eprintln!("eap-partner: {folder}/{name}: {e}");
            std::process::exit(1);
        }
    }
    let say = |line: String| {
        println!("{line}");
        let _ = std::io::stdout().flush();
    };
    say("BEREIT".into());
    let mut server: Option<Server> = None;
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let frame = bytes(&line);
        match eapol::parse(&frame) {
            Some((eapol::START, _)) => {
                let s = Server::new(wish.clone(), &c);
                say(hex(&eapol::frame(eapol::EAP, &s.begin())));
                server = Some(s);
            }
            Some((eapol::EAP, p)) => {
                let Some(s) = server.as_mut() else { continue };
                let Some(next) = s.receive(p) else { continue };
                say(hex(&eapol::frame(eapol::EAP, &next)));
                if let Some(k) = &s.key {
                    say(format!("ANGEMELDET {}", hex(k)));
                }
                if s.refused {
                    say("ABGELEHNT".into());
                }
            }
            _ => {}
        }
    }
}
