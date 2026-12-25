//! The helper of `tests/apart.rs` and `tests/once.rs`: does what the first byte of a question (or
//! of the file) says.

use std::fs::File;
use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;
use ultar_apart::{serve, serve_once, Limits};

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

/// Takes memory until there is no more, as a decoder does that believes a file's sizes. (Without
/// the bound it is held to it stops by itself: the machine of the tests is not to run out.)
fn take_all() -> Vec<u8> {
    let mut all = Vec::new();
    while all.len() < (2 * SPACE) >> 24 {
        all.push(std::hint::black_box(vec![1u8; 16 << 20]));
    }
    Vec::new()
}

/// The helper for one file.
fn read(file: &[u8], out: &mut File) -> Vec<u8> {
    match file.split_first() {
        // the file backwards, and how long it is; a library that prints does not disturb it
        Some((b'b', rest)) => {
            println!("a word on the way");
            eprintln!("and another one");
            let back: Vec<u8> = rest.iter().rev().copied().collect();
            let written = out.write_all(&back).is_ok();
            let long = if written { rest.len() as u64 } else { 0 };
            long.to_le_bytes().to_vec()
        }
        // half an answer, then it breaks off
        Some((b'x', rest)) => {
            let _ = out.write_all(&rest[..rest.len() / 2]);
            std::process::abort()
        }
        Some((b'o', _)) => take_all(),
        // more than there is room for
        Some((b'm', _)) => {
            let mut wrote = 0u64;
            while wrote < 32 << 20 && out.write_all(&[7; 4096]).is_ok() {
                wrote += 4096;
            }
            wrote.to_le_bytes().to_vec()
        }
        _ => answer(file),
    }
}

fn main() -> ExitCode {
    let time = match std::env::args().nth(1).as_deref() {
        Some("--helper" | "--once") => Duration::from_secs(600),
        Some("--short") => Duration::from_millis(700),
        _ => return ExitCode::from(64),
    };
    let limits = Limits {
        question: 1 << 20,
        space: SPACE as u64,
        time,
    };
    if std::env::args().nth(1).as_deref() == Some("--once") {
        return serve_once(&limits, read);
    }
    serve(&limits, answer)
}
