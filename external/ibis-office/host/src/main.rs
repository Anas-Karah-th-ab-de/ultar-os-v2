//! `ultar-office-suite [files://<area>/<path> …]` – see the library.
#![forbid(unsafe_code)]

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use ultar_office_suite::{bundle_ok, plan, Place, Refusal};

fn var(name: &str, default: &str) -> String {
    std::env::var(name).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_owned())
}

fn refuse(refusal: Refusal) -> ExitCode {
    eprintln!("ultar-office-suite: {}", refusal.key());
    ExitCode::from(refusal.exit_code())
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
    let uris: Vec<String> = std::env::args().skip(1).collect();
    let start = match plan(&place, &uris) {
        Ok(start) => start,
        Err(refusal) => return refuse(refusal),
    };
    // The runtime directory of the bridge: private to this user.
    if let Err(e) = std::fs::create_dir_all("/tmp/run").and_then(|()| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions("/tmp/run", std::fs::Permissions::from_mode(0o700))
    }) {
        eprintln!("ultar-office-suite: /tmp/run: {e}");
        return ExitCode::from(73);
    }
    let mut command = Command::new(&start.program);
    command.args(&start.args);
    for (name, value) in &start.env {
        command.env(name, value);
    }
    // Only returns when the bridge could not be started.
    let error = command.exec();
    eprintln!("ultar-office-suite: {}: {error}", start.program.display());
    ExitCode::from(127)
}
