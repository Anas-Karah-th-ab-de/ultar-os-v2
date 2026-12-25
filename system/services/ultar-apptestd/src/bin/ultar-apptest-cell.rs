//! `ultar-apptest-cell` – the tool of the test mode in a process of its own (see
//! `ultar_apptestd::cell`). Standard input is the socket to `ultar-apptestd`; it takes nothing
//! else from outside. `ultar-apptest-cell check` gives up its rights and says what it has left
//! (for the device test).
//!
//! Exit: 0 when everything was looked at, 1 when the test ended before, 2 for a wrong start.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use ultar_apptestd::cell;

/// What is left after [`cell::harden`]: no kernel right, no internet socket, no program (it asks
/// for itself once more, with nothing to read).
fn check() -> ExitCode {
    let rights = ultar_sys::ultar_rights();
    let net = std::net::TcpStream::connect(("127.0.0.1", 9)).map_err(|e| e.kind());
    let me = std::env::args_os().next().unwrap_or_default();
    let mut again = std::process::Command::new(me);
    let program = again
        .stdin(std::process::Stdio::null())
        .status()
        .map_err(|e| e.kind());
    println!("rights {rights:?} net {net:?} program {program:?}");
    let closed = matches!(net, Err(std::io::ErrorKind::PermissionDenied));
    let bare = rights.is_ok_and(|left| left == 0);
    println!(
        "{}",
        if closed && bare {
            "apptest-cell: closed"
        } else {
            "apptest-cell: OPEN"
        }
    );
    ExitCode::from(u8::from(!(closed && bare)))
}

fn main() -> ExitCode {
    if cell::harden().is_err() {
        return ExitCode::from(2);
    }
    if std::env::args().nth(1).as_deref() == Some("check") {
        return check();
    }
    let Ok(socket) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return ExitCode::from(2);
    };
    match cell::run(UnixStream::from(socket)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
