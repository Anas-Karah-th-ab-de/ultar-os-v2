//! `ultar-codewerk-zelle <program> [arguments]` – becomes a test program of the Code-Werkstatt that
//! may only compute (see `ultar_codewerk::cell`). `ultar-codewerk-zelle check` says what is left to
//! such a program; `look` says it without giving anything up, to be started in the cell itself.
//!
//! Exit: that of the program; 64 without one, 70 when the cell cannot be closed (nothing is
//! started then), 71 when the program does not start.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::io::ErrorKind;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

/// Tries what no test may: read a file, make one, reach the network, start a program.
fn look() -> ExitCode {
    let me = std::env::args_os().next().unwrap_or_default();
    let tried = [
        ("read", std::fs::read(&me).err()),
        ("list", std::fs::read_dir("/").err()),
        (
            "make",
            std::fs::write("ultar-codewerk-zelle.probe", "x").err(),
        ),
        ("net", std::net::TcpStream::connect(("127.0.0.1", 9)).err()),
        ("program", Command::new(me).status().err()),
    ];
    let mut closed = true;
    for (what, error) in tried {
        let kind = error.map(|e| e.kind());
        closed &= kind == Some(ErrorKind::PermissionDenied);
        println!("{what} {kind:?}");
    }
    println!("codewerk-zelle: {}", if closed { "closed" } else { "OPEN" });
    ExitCode::from(u8::from(!closed))
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(program) = args.next() else {
        eprintln!("ultar-codewerk-zelle <program> [arguments] | check | look");
        return ExitCode::from(64);
    };
    if program == "look" {
        return look();
    }
    if let Err(error) = ultar_codewerk::cell::confine() {
        eprintln!("ultar-codewerk-zelle: not closed: {error}");
        return ExitCode::from(70);
    }
    if program == "check" {
        return look();
    }
    let error = Command::new(&program).args(args).exec();
    eprintln!("ultar-codewerk-zelle: {}: {error}", program.display());
    ExitCode::from(71)
}
