//! The helper of `tests/apart.rs`: does what the first byte of a question says.

use std::process::ExitCode;
use std::time::Duration;
use ultar_apart::{serve, Limits};

/// The address space the helper allows itself.
const SPACE: usize = 1 << 30;

/// What the helper may still do, one letter each: `f` open a file, `s` a socket to the
/// network, `p` start a program, `a` take more memory than it allows itself, `e` it has an
/// environment.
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
    let mut room = Vec::<u8>::new();
    let taken = room.try_reserve_exact(SPACE).is_ok();
    // (seen from outside, so that the allocation is not left out)
    if taken && std::hint::black_box(&room).capacity() >= SPACE {
        can.push(b'a');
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
        space: SPACE as u64,
        time,
    };
    serve(&limits, answer)
}
