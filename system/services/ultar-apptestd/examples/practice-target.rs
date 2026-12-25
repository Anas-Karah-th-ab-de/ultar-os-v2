//! The practice target of the test mode, to try it on a device (`tools/pruefmodus`): a web
//! server with made-up mistakes at 127.0.0.1:8095 (or the port named), a greeting like a
//! database's one port above it. Not part of the image.

#[path = "../tests/common/target.rs"]
mod target;

use std::net::{IpAddr, Ipv4Addr};
use target::{Kind, Target};

fn main() {
    let port = std::env::args()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(8095u16);
    let own = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let web = Target::start((own, port), Kind::Weak);
    let greeting = b"\x4a\0\0\0\x0a8.0.36-practice";
    let store = Target::start((own, port + 1), Kind::Greets(greeting));
    println!("practice target: {} and {}", web.url(), store.addr);
    loop {
        std::thread::park();
    }
}
