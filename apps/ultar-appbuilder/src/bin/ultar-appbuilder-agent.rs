//! `ultar-appbuilder-agent` – the `[service]` program of the App-Builder: the bus service
//! `appbuilder` for the local helper ([`ultar_appbuilder::agent`]). It runs in the app's cell
//! with the app's bus identity, answers one call at a time, and leaves by itself after a while
//! without a call; the helper asks the launcher to start it when it is needed again (as the
//! office suite's `ultar-office-agent`).
//!
//! `--bus PATH` (default `$ULTAR_BUS_SOCKET`); `--token-file FILE` only where the bus knows
//! its clients by token (tests); `--allow-root` is accepted and means nothing here.
//! Environment: `ULTAR_AREAS` (default `/areas`), `ULTAR_APP_DATA` (default `/data`),
//! `ULTAR_APPBUILDER_IDLE_S` (seconds of quiet before it leaves, 1 to 86400; default 120),
//! `ULTAR_APPKIT_RUNTIME` (the kit's runtime; default `/app/ultar-appkit-run`), `ULTAR_LANG`
//! (the language the tables and fields of a new app from a template are named in).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use ultar_appbuilder::agent::{self, Place};
use ultar_appbuilder::{devkey, package, AppError};
use ultar_bus::messages::appbuilder::SERVICE;
use ultar_bus::{BusError, Client, ClientOptions};

/// Seconds without a call after which the service leaves.
const IDLE_S: u64 = 120;
/// How long calls already on their way are waited for after the name is given back.
const DRAIN: Duration = Duration::from_millis(150);

struct Options {
    bus: PathBuf,
    token: Option<String>,
}

fn options(mut args: impl Iterator<Item = String>) -> Option<Options> {
    let mut bus = std::env::var_os("ULTAR_BUS_SOCKET").map(PathBuf::from);
    let mut token = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bus" => bus = Some(PathBuf::from(args.next()?)),
            "--token-file" => {
                let text = std::fs::read_to_string(args.next()?).ok()?;
                token = Some(text.trim().to_owned());
            }
            "--allow-root" => {}
            _ => return None,
        }
    }
    Some(Options { bus: bus?, token })
}

fn path_var(name: &str, default: &str) -> PathBuf {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from(default), PathBuf::from)
}

fn idle() -> Duration {
    let given = std::env::var("ULTAR_APPBUILDER_IDLE_S").ok();
    let seconds = given.and_then(|v| v.parse::<u64>().ok());
    Duration::from_secs(
        seconds
            .filter(|s| (1..=86_400).contains(s))
            .unwrap_or(IDLE_S),
    )
}

fn main() -> ExitCode {
    let Some(options) = options(std::env::args().skip(1)) else {
        eprintln!("ultar-appbuilder-agent [--bus PATH] [--token-file FILE]");
        return ExitCode::from(64);
    };
    let place = Place {
        areas: path_var("ULTAR_AREAS", "/areas"),
        data: path_var("ULTAR_APP_DATA", "/data"),
        runtime: path_var("ULTAR_APPKIT_RUNTIME", "/app/ultar-appkit-run"),
    };
    // No reconnecting: a service without its bus has nobody to serve; it ends, and the next
    // caller has it started again.
    let client_options = ClientOptions {
        token: options.token,
        reconnect: false,
        connect_retry_for: Duration::from_secs(5),
        ..ClientOptions::named("ultar-appbuilder-agent")
    };
    let client = match Client::connect(&options.bus, client_options) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("ultar-appbuilder-agent: bus: {error}");
            return ExitCode::from(69);
        }
    };
    let endpoint = match client.register(SERVICE) {
        Ok(endpoint) => endpoint,
        Err(error) => {
            eprintln!("ultar-appbuilder-agent: register: {error}");
            return ExitCode::from(77);
        }
    };
    let installer = |path: &Path| -> Result<String, AppError> {
        package::install(&client, path, &devkey::load_or_create(&place.data)?)
    };
    let idle = idle();
    loop {
        match endpoint.recv_timeout(idle) {
            Ok(request) => agent::serve(&place, request, &installer),
            Err(BusError::Timeout) => {
                // Nobody needed the service: give the name back, answer what was already on
                // its way, and end. The next caller has it started again.
                if client.release(SERVICE).is_err() {
                    return ExitCode::FAILURE;
                }
                while let Ok(request) = endpoint.recv_timeout(DRAIN) {
                    agent::serve(&place, request, &installer);
                }
                return ExitCode::SUCCESS;
            }
            Err(_) => return ExitCode::FAILURE,
        }
    }
}
