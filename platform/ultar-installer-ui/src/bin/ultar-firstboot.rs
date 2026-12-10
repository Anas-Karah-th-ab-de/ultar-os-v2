//! `ultar-firstboot` – the first start of an installed system applies the installer's answers.
//!
//! ```text
//! ultar-firstboot --bootctl PATH [--auth-dir DIR] [--owner UID]
//!                 [--settings-dir DIR] [--settings-user NAME] [--install-dir DIR]
//!                 [--developer-dir DIR] [--developer-owner UID]
//!                                                                  apply the record once
//! ultar-firstboot --list [--auth-dir DIR]                          print the accounts
//! ```
//! The service file names the raw node of `ULTAR-BOOTCTL` (`firstboot.toml`); `--auth-dir`
//! defaults to `/data/ultar/auth`. With `--settings-dir` the other choices (language,
//! keyboard, time zone, accessibility, device name) go into the settings service's store
//! (`user-<--settings-user, default "default">.toml` / `system.toml`) and edition and
//! components into `<--install-dir, default /data/ultar/install>/selection.toml`, the SSH key of
//! the PC into `<--developer-dir, default /data/ultar/entwickler>/authorized_keys`, owned by
//! `--developer-owner` (default 850, the one owner `ultar-sshd` and the kernel accept); the server
//! edition with a key also gets the switch `an` there. Lines go to standard error
//! (`[firstboot] …`, never a hash). Exit status: 0 done or nothing to do, 1 failure, 2 usage.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::ExitCode;
use ultar_installer_ui::firstboot::{accounts, apply_all, Extras, Outcome};
use ultar_installer_ui::firstboot_settings::SettingsReport;

/// One console line with a single `write` (`eprintln!` writes the line end apart, and a line of
/// the service manager could land in between; the end-to-end test reads whole lines).
macro_rules! say {
    ($($arg:tt)*) => {{
        let mut line = format!($($arg)*);
        line.push('\n');
        let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
    }};
}

/// `--list`: the accounts of the account file, one line each.
fn list_accounts(auth: &std::path::Path) -> ExitCode {
    match accounts(auth) {
        Ok(names) => {
            for n in names {
                say!("[firstboot] account {n}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            say!("[firstboot] no accounts: {e}");
            ExitCode::FAILURE
        }
    }
}

/// One line of what part 2 did (key names only, never a value).
fn report_settings(r: &SettingsReport) {
    say!(
        "[firstboot] settings stored={} kept={} refused=[{}] damaged=[{}] selection={} ssh_key={:?} ssh_on={}",
        r.stored.len(),
        r.kept.len(),
        r.refused.join(","),
        r.damaged.join(","),
        r.selection,
        r.ssh_key,
        r.ssh_on
    );
}

const USAGE: &str = "[firstboot] usage: ultar-firstboot --bootctl PATH [--auth-dir DIR] [--owner UID] [--settings-dir DIR] [--settings-user NAME] [--install-dir DIR] [--developer-dir DIR] [--developer-owner UID] | --list";

/// The command line.
struct Args {
    bootctl: Option<PathBuf>,
    auth: PathBuf,
    owner: Option<u32>,
    list: bool,
    settings: Option<PathBuf>,
    settings_user: String,
    install: PathBuf,
    developer: PathBuf,
    developer_owner: u32,
}

/// Reads the command line; `None` on a usage error.
fn parse(mut args: impl Iterator<Item = String>) -> Option<Args> {
    let mut out = Args {
        bootctl: None,
        auth: PathBuf::from("/data/ultar/auth"),
        owner: None,
        list: false,
        settings: None,
        settings_user: String::from("default"),
        install: PathBuf::from("/data/ultar/install"),
        developer: PathBuf::from("/data/ultar/entwickler"),
        developer_owner: ultar_installer_ui::firstboot_ssh::OWNER,
    };
    while let Some(a) = args.next() {
        if a == "--list" {
            out.list = true;
            continue;
        }
        let value = args.next()?;
        match a.as_str() {
            "--bootctl" => out.bootctl = Some(value.into()),
            "--auth-dir" => out.auth = value.into(),
            "--owner" => out.owner = Some(value.parse::<u32>().ok()?),
            "--settings-dir" => out.settings = Some(value.into()),
            "--settings-user" => out.settings_user = value,
            "--install-dir" => out.install = value.into(),
            "--developer-dir" => out.developer = value.into(),
            "--developer-owner" => out.developer_owner = value.parse::<u32>().ok()?,
            _ => return None,
        }
    }
    Some(out)
}

fn main() -> ExitCode {
    let Some(args) = parse(std::env::args().skip(1)) else {
        say!("{USAGE}");
        return ExitCode::from(2);
    };
    if args.list {
        return list_accounts(&args.auth);
    }
    let Some(bootctl) = args.bootctl else {
        say!("[firstboot] usage: --bootctl PATH is needed");
        return ExitCode::from(2);
    };
    let extras = args.settings.map(|settings_dir| Extras {
        settings_dir,
        settings_user: args.settings_user,
        install_dir: args.install,
        developer_dir: args.developer,
        developer_owner: Some(args.developer_owner),
    });
    let result = apply_all(&bootctl, &args.auth, args.owner, extras.as_ref());
    match result {
        Ok((Outcome::Nothing, _)) => say!("[firstboot] nothing to apply"),
        Ok((outcome, report)) => {
            if extras.is_some() {
                report_settings(&report);
            }
            match outcome {
                Outcome::Created(user) => {
                    say!("[firstboot] account {user} created, answers record wiped")
                }
                _ => say!("[firstboot] account file exists, kept; answers record wiped"),
            }
        }
        Err(e) => {
            say!("[firstboot] failed: {e}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
