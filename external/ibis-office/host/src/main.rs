//! `ultar-office-suite [files://<area>/<path> …]` – see the library. A refused start ends
//! with its exit code and tells the person why through the system's notifications (when the
//! cell has the bus, `ULTAR_BUS_SOCKET`).
#![forbid(unsafe_code)]

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::Duration;

use ultar_bus::{Client, ClientOptions};
use ultar_office_suite::{bundle_ok, plan, refusal_notice, requests, Place, Refusal, OPEN_ENV};

fn var(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn refuse(refusal: Refusal) -> ExitCode {
    eprintln!("ultar-office-suite: {}", refusal.key());
    tell(refusal);
    ExitCode::from(refusal.exit_code())
}

/// Shows the reason as a notification; best effort and short (without a bus nothing happens).
fn tell(refusal: Refusal) {
    let Some(bus) = std::env::var_os("ULTAR_BUS_SOCKET").filter(|b| !b.is_empty()) else {
        return;
    };
    let options = ClientOptions {
        reconnect: false,
        connect_retry_for: Duration::from_secs(1),
        ..ClientOptions::named("ultar-office-suite")
    };
    let told = Client::connect(&PathBuf::from(bus), options)
        .and_then(|client| client.call(&refusal_notice(refusal), Duration::from_secs(2)));
    if let Err(error) = told {
        eprintln!("ultar-office-suite: notification: {error}");
    }
}

fn main() -> ExitCode {
    let place = Place {
        app: PathBuf::from(var("ULTAR_OFFICE_APP", "/app")),
        data: PathBuf::from(var("ULTAR_OFFICE_DATA", "/data")),
        areas: PathBuf::from(var("ULTAR_AREAS", "/areas")),
        app_id: var("ULTAR_APP_ID", "office-suite"),
        language: var("ULTAR_LANG", "ar"),
    };
    if !bundle_ok(&place.app) {
        return refuse(Refusal::Bundle);
    }
    let uris = requests(std::env::var(OPEN_ENV).ok(), std::env::args().skip(1));
    let start = match plan(&place, &uris) {
        Ok(start) => start,
        Err(refusal) => return refuse(refusal),
    };
    let mut command = Command::new(&start.program);
    command.args(&start.args).env_remove(OPEN_ENV);
    for (name, value) in &start.env {
        command.env(name, value);
    }
    // Only returns when the program could not be started.
    let error = command.exec();
    eprintln!("ultar-office-suite: {}: {error}", start.program.display());
    ExitCode::from(127)
}
