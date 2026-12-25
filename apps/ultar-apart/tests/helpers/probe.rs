//! The helper of `tests/apart.rs`: does what the first byte of a question says.

use std::process::ExitCode;
use std::time::Duration;
use ultar_apart::{serve, Limits};

/// What the helper may still do, one letter each: `f` open a file, `s` a socket to the
/// network, `p` start a program, `e` it has an environment.
fn may() -> Vec<u8> {
    let mut can = Vec::new();
    if std::fs::File::open("/etc/hostname").is_ok() {
        can.push(b'f');
    }
    if std::net::TcpListener::bind(("127.0.0.1", 0)).is_ok() {
        can.push(b's');
    }
    if std::process::Command::new("/bin/true").status().is_ok() {
        can.push(b'p');
    }
    if std::env::vars_os().next().is_some() {
        can.push(b'e');
    }
    can
}

fn answer(question: &[u8]) -> Vec<u8> {
    match question.split_first() {
        Some((b'b', rest)) => rest.iter().rev().copied().collect(),
        Some((b'm', _)) => may(),
        Some((b'l', _)) => vec![7; 100_000],
        Some((b'x', _)) => std::process::abort(),
        // for ever
        _ => loop {
            std::thread::sleep(Duration::from_millis(50));
        },
    }
}

fn main() -> ExitCode {
    let time = match std::env::args().nth(1).as_deref() {
        Some("--helper") => Duration::from_secs(600),
        Some("--short") => Duration::from_millis(700),
        _ => return ExitCode::from(64),
    };
    let limits = Limits {
        question: 1 << 20,
        space: 1 << 30,
        time,
    };
    serve(&limits, answer)
}
