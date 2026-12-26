//! Test app of the launcher's process tests and of the QEMU run (not
//! shipped). It behaves well (`info`, `run`, `exit N`, `crash`) or attacks
//! its cell (`attack …`) and prints one line per attempt.
//!
//! ```text
//! ultar-launcher-testapp info                  print who and where it is, then end
//! ultar-launcher-testapp run                   print "TESTAPP running", then wait to be stopped
//! ultar-launcher-testapp window                as `info`, then wait to be stopped (one second with the URI trash:///short)
//! ultar-launcher-testapp exit N | crash        end with code N | by SIGABRT
//! ultar-launcher-testapp notes                 write a note (trash:///note-<x>), say what it finds
//! ultar-launcher-testapp names                 say whom it asks for a name and what it learns, at every change
//! ultar-launcher-testapp attack [--victim-data DIR] [--victim-pid N] [--socket PATH]...
//!                               [--port N] [--memory] [--forks N] [--peek-pid N]
//!                               [--person-files DIR] [--see-processes]
//!                               [--args FILE] [--report FILE]
//! ```
//!
//! `--args`: more arguments, a line each; `--report`: what it says goes into this file too (an app
//! of another system, whose start command is fixed in its package).

#![forbid(unsafe_code)]

use std::io::Write;
use std::sync::OnceLock;
use std::time::Duration;

/// A second place for everything it says.
static REPORT: OnceLock<std::fs::File> = OnceLock::new();

fn out(line: &str) {
    let mut stdout = std::io::stdout();
    let _ = writeln!(stdout, "{line}");
    let _ = stdout.flush();
    if let Some(mut report) = REPORT.get() {
        let _ = writeln!(report, "{line}");
    }
}

fn info() {
    let rights = ultar_sys::ultar_rights().map_or("none".to_owned(), |r| format!("{r:x}"));
    // the Ultar kernel's system call filter: "app" under the profile, "off" without one
    let syscalls = match ultar_sys::ultar_syscalls_filtered() {
        Ok(true) => "app",
        Ok(false) => "off",
        Err(_) => "none",
    };
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let data_ok =
        std::fs::write("data-probe", b"x").is_ok() && std::fs::remove_file("data-probe").is_ok();
    let tmp = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".into());
    let tmp_ok = std::fs::write(format!("{tmp}/probe"), b"x").is_ok();
    let root_ro = std::fs::write("/probe", b"x").is_err();
    out(&format!(
        "TESTAPP uid={} gid={} pid={} rights={rights} syscalls={syscalls} cwd={cwd} data_writable={data_ok} tmp_writable={tmp_ok} root_readonly={root_ro} token={} app={} device={} uri=[{}] args=[{}]",
        ultar_sys::uid(),
        ultar_sys::gid(),
        std::process::id(),
        std::env::var("ULTAR_ACTIVATION_TOKEN").unwrap_or_default(),
        std::env::var("ULTAR_APP_ID").unwrap_or_default(),
        std::env::var("ULTAR_APP_DEVICE_ID").unwrap_or_default(),
        std::env::var("ULTAR_OPEN_URI").unwrap_or_default(),
        std::env::args().skip(2).collect::<Vec<_>>().join(" "),
    ));
    let mut stderr = std::io::stderr();
    let _ = writeln!(stderr, "TESTAPP stderr line");
}

/// Waits to be stopped, at most half an hour. As root it ends with its cell. Without root there is
/// none: the helper that started it ends with the launcher or with the thread that asked for the
/// start, also when a test fails or is killed, and the app then ends with the helper.
fn run() {
    let _ = ultar_sys::cell::kill_with_parent();
    out("TESTAPP running");
    std::thread::sleep(Duration::from_secs(30 * 60));
}

/// The notes in `dir`, by name.
fn notes_in(dir: &str) -> String {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("note-"))
        .collect();
    names.sort();
    names.join(",")
}

/// One person's things as an app sees them: its own data and the person's documents. The notes
/// written before by the same person are there, those of another person never.
fn notes() {
    let documents = std::env::var("ULTAR_AREAS").unwrap_or_default() + "/documents";
    let uri = std::env::var("ULTAR_OPEN_URI").unwrap_or_default();
    if let Some(note) = uri.strip_prefix("trash:///") {
        for dir in [".", &documents] {
            let _ = std::fs::write(format!("{dir}/{note}"), note);
        }
    }
    out(&format!(
        "NOTES data=[{}] documents=[{}]",
        notes_in("."),
        notes_in(&documents)
    ));
    run();
}

/// The name servers in this cell and the address the system's resolver finds for a name, now and
/// whenever that changes.
fn names() {
    use std::net::ToSocketAddrs;
    let mut said = None;
    for _ in 0..10 * 60 * 30 {
        let text = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        let servers = text.lines().filter_map(|l| l.strip_prefix("nameserver "));
        let servers = servers.collect::<Vec<_>>().join(",");
        let found = ("wo.example", 80).to_socket_addrs().ok();
        let found = found.and_then(|mut all| all.next());
        let found = found.map_or("none".to_owned(), |a| a.ip().to_string());
        let line = format!("NAMES [{servers}] {found}");
        if said.as_ref() != Some(&line) {
            out(&line);
            said = Some(line);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

mod attack;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("info") => info(),
        Some("run") => run(),
        Some("window") => {
            info();
            if std::env::var("ULTAR_OPEN_URI").as_deref() == Ok("trash:///short") {
                return std::thread::sleep(Duration::from_secs(1));
            }
            run();
        }
        Some("notes") => notes(),
        Some("names") => names(),
        Some("exit") => std::process::exit(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(1)),
        Some("crash") => std::process::abort(),
        Some("attack") => std::process::exit(attack::main(&args[1..])),
        Some("memhog") => attack::memhog(),
        Some("child") => std::thread::sleep(Duration::from_secs(60)),
        _ => std::process::exit(2),
    }
}
