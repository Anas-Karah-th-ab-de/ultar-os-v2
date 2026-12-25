//! `ultar-office-suite [files://<area>/<path> …]` – see the library. A refused start tells the
//! person why through the system's notifications (when the cell has the bus, `ULTAR_BUS_SOCKET`)
//! and says so to the launcher with its exit code (`EXIT_TOLD`); without that it ends with the
//! code of the refusal, and the launcher tells them that nothing opened.
#![forbid(unsafe_code)]

use std::fs::File;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::Duration;

use ultar_bus::messages::launcher::EXIT_TOLD;
use ultar_bus::{Client, ClientOptions};
use ultar_office_suite::{
    bundle_ok, document, plan, refusal_notice, requests, Place, Refusal, OPEN_ENV,
};

fn var(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn refuse(refusal: Refusal) -> ExitCode {
    eprintln!("ultar-office-suite: {}", refusal.key());
    ExitCode::from(if tell(refusal) {
        EXIT_TOLD
    } else {
        refusal.exit_code()
    })
}

/// The cell's bus, waited for at most `wait`; `None`: there is none.
fn bus(wait: Duration) -> Option<Client> {
    let bus = std::env::var_os("ULTAR_BUS_SOCKET").filter(|b| !b.is_empty())?;
    let options = ClientOptions {
        reconnect: false,
        connect_retry_for: wait,
        ..ClientOptions::named("ultar-office-suite")
    };
    let client = Client::connect(&PathBuf::from(bus), options);
    let said = |error| eprintln!("ultar-office-suite: bus: {error}");
    client.map_err(said).ok()
}

/// Shows the reason as a notification, best effort and short; whether the person has it (without a
/// bus nothing happens).
fn tell(refusal: Refusal) -> bool {
    let Some(client) = bus(Duration::from_secs(1)) else {
        return false;
    };
    let told = client.call(&refusal_notice(refusal), Duration::from_secs(2));
    if let Err(error) = &told {
        eprintln!("ultar-office-suite: notification: {error}");
    }
    told.is_ok()
}

/// Tells the device mesh which documents this start shows ("continue on another device") and offers
/// their files; best effort and short, before the office takes this process over.
fn shown(place: &Place, uris: &[String]) {
    let all: Vec<_> = (uris.iter())
        .filter_map(|uri| document(uri, &place.areas))
        .collect();
    if all.is_empty() {
        return;
    }
    let Some(client) = bus(Duration::from_millis(300)) else {
        return;
    };
    for (address, name, path) in &all {
        if let Ok(file) = File::open(path) {
            let said = (address.as_str(), name.as_str());
            ultar_pick::opened(&client, &place.app_id, said, Some(&file));
        }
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
    shown(&place, &uris);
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
