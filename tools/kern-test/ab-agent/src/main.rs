//! `ab-agent` – drives the real updater on the Ultar kernel for the A/B gate.
//!
//! ```text
//! ab-agent - <daemon> <cli> <config> [uupdate command words ...] [-- more commands ...]
//! ```
//! Starts a bus broker in this process with the sockets `system.updated` and
//! `system.settings` under `/tmp/ab-bus`, starts `<daemon> --config <config>` on the first one,
//! waits until the service answers, then runs `<cli> <command> --socket …/system.settings --lang en` for every command
//! group (groups separated by `--`). Every output line is printed with a prefix the test script
//! greps (`AGENT …`). The daemon is stopped at the end. The daemon runs as ultar-init starts it from
//! the shipped `updated.toml` (its user, only its kernel rights, its system call filter, its state
//! directory its own; init's launcher, `ab-agent --launch …`) and the agent reports what it got
//! (`AGENT DAEMON uid=… rights=… filter=…`).
//! `ab-agent rawcheck <running-slot-node> <other-slot-node> <table-node>` checks the raw
//! partition rules. Test tooling only.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::{Broker, FixedIdentity, Identity, Policy, SocketAccess};
use ultar_init::launch::Plan;

/// The shipped definition of the update service.
const UPDATED: &str = include_str!("../../../../rootfs/etc/ultar/services/updated.toml");

/// How ultar-init starts the daemon (SECURITY-AUDIT S-09, plan 5.6): the user, groups, kernel
/// rights and system call filter of the shipped file; with its private directories.
fn confined(daemon: &str, args: Vec<String>) -> Option<(Plan, Vec<PathBuf>)> {
    let spec = ultar_init::spec::ServiceSpec::parse(UPDATED, "updated").ok()?;
    let c = spec.confinement;
    let uid = c.uid?;
    let identity = ultar_sys::Identity {
        uid,
        gid: c.gid.unwrap_or(uid),
        groups: c.groups,
    };
    // rights and the filter exist on the Ultar kernel only (as init decides it)
    let kernel = ultar_sys::ultar_rights().is_ok();
    let plan = Plan {
        exec: daemon.to_owned(),
        args,
        identity: Some(identity),
        drop_rights: kernel.then_some(!(c.rights & ultar_init::spec::ALL_RIGHTS)),
        syscalls: c.syscalls.filter(|_| kernel),
        ..Plan::default()
    };
    Some((plan, c.dirs))
}

/// The service's private directory as init prepares it: its own (also what earlier runs left
/// there), mode 0700.
fn own_dir(dir: &Path, uid: u32, gid: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)?;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        std::os::unix::fs::lchown(&current, Some(uid), Some(gid))?;
        if std::fs::symlink_metadata(&current)?.is_dir() {
            for entry in std::fs::read_dir(&current)? {
                pending.push(entry?.path());
            }
        }
    }
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// The broker; the daemon's socket belongs to the daemon's user alone (`owner`).
fn broker(dir: &Path, owner: Option<(u32, u32)>) -> Option<Broker> {
    std::fs::create_dir_all(dir).ok()?;
    let mut builder = Broker::builder(Policy::allow_all());
    for name in ["system.updated", "system.settings"] {
        let identity = Arc::new(FixedIdentity::new(Identity::new(name).ok()?));
        builder = match owner.filter(|_| name == "system.updated") {
            Some((uid, gid)) => {
                let access = SocketAccess {
                    mode: Some(0o600),
                    owner: Some(uid),
                    group: Some(gid),
                    connections: None,
                };
                builder.listen_with_access(&dir.join(name), identity, access)
            }
            None => builder.listen(&dir.join(name), identity),
        };
    }
    builder.start().ok()
}

/// What the daemon runs with, from the kernel's rights table (`/proc/ultar/rechte`): effective
/// user, kernel rights (hexadecimal), system call filter (the profile with that many calls, `-` none).
fn report_confinement(pid: u32) {
    let table = ultar_hal_system::SystemSource::running()
        .kernel_rights_table()
        .unwrap_or_default();
    println!("AGENT DAEMON {}", confinement(&table, pid));
}

fn confinement(table: &str, pid: u32) -> String {
    let row: Vec<&str> = table
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .find(|f| f.len() == 8 && f[0] == pid.to_string())
        .unwrap_or_default();
    let (uid, rights, filter) = match row[..] {
        [_, uid, _, rights, _, filter, _, _] => (uid, rights, filter),
        _ => ("?", "?", "?"),
    };
    let profile = ultar_sys::sysfilter::Profil::ALLE
        .into_iter()
        .find(|p| p.filter().anzahl().to_string() == filter)
        .map_or(filter, |p| p.wort());
    format!("uid={uid} rights={rights} filter={profile}")
}

fn run_cli(cli: &str, words: &[String], socket: &Path) -> i32 {
    println!("AGENT RUN {}", words.join(" "));
    let status = Command::new(cli)
        .args(words)
        .arg("--socket")
        .arg(socket)
        .args(["--lang", "en"])
        .status();
    let code = status.map_or(-1, |s| s.code().unwrap_or(-1));
    println!("AGENT EXIT {} {code}", words.join(" "));
    code
}

/// Raw partition rules as the kernel enforces them: the running slot's partition cannot be
/// opened for writing, the other slot's can, the slot table reads back with its magic.
fn rawcheck(running: &Path, other: &Path, table: &Path) {
    let open_rw = |p: &Path| std::fs::OpenOptions::new().read(true).write(true).open(p);
    match open_rw(running) {
        Ok(_) => println!("AGENT RAW running-write allowed"),
        Err(e) => println!(
            "AGENT RAW running-write refused {}",
            e.raw_os_error().unwrap_or(0)
        ),
    }
    match open_rw(other) {
        Ok(f) => {
            use std::io::{Seek, SeekFrom};
            let mut f = f;
            let size = f.seek(SeekFrom::End(0)).unwrap_or(0);
            let synced = f.sync_all().is_ok();
            println!("AGENT RAW other-write ok size {size} fsync {synced}");
        }
        Err(e) => println!(
            "AGENT RAW other-write refused {}",
            e.raw_os_error().unwrap_or(0)
        ),
    }
    let mut magic = [0u8; 4];
    let read = std::fs::File::open(table).and_then(|f| {
        use std::os::unix::fs::FileExt;
        f.read_exact_at(&mut magic, 0)
    });
    println!(
        "AGENT RAW table {}",
        if read.is_ok() && &magic == b"USLT" {
            "USLT"
        } else {
            "unreadable"
        }
    );
}

/// Why the daemon may not have started: owner, mode and readability of every path the
/// configuration names (state, keys, partitions, running slot file) and of their parents.
fn diagnose(config: &str) {
    use std::os::unix::fs::MetadataExt;
    let text = std::fs::read_to_string(config).unwrap_or_default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if ![
            "state_dir",
            "keys_dir",
            "partition_dir",
            "running_slot_file",
            "boot_dir",
        ]
        .contains(&key)
        {
            continue;
        }
        let mut path = PathBuf::from(value.trim());
        loop {
            match std::fs::symlink_metadata(&path) {
                Ok(m) => println!(
                    "AGENT DIAG {key} {} uid={} gid={} mode={:o}",
                    path.display(),
                    m.uid(),
                    m.gid(),
                    m.mode()
                ),
                Err(e) => println!("AGENT DIAG {key} {} missing ({e})", path.display()),
            }
            if !path.pop() || path.as_os_str().is_empty() || path == Path::new("/") {
                break;
            }
        }
        if let Ok(entries) = std::fs::read_dir(value.trim()) {
            for entry in entries.flatten() {
                let open = std::fs::File::open(entry.path()).map(|_| "readable".to_string());
                println!(
                    "AGENT DIAG {key} entry {} {}",
                    entry.path().display(),
                    open.unwrap_or_else(|e| e.to_string())
                );
            }
        }
    }
}

/// Starts the daemon confined (`plan`, through this program as init's launcher) and waits until
/// the service answers `status` (at most 60 s); the daemon prints its own state on the console.
fn start_daemon(plan: &Plan, cli: &str, config: &str, dir: &Path) -> Option<Child> {
    let launcher = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/bin/ab-agent"));
    let mut child = ultar_init::launch::command(&launcher, plan).spawn().ok()?;
    let mut ready = false;
    for _ in 0..120 {
        if let Ok(Some(code)) = child.try_wait() {
            println!("AGENT DAEMON exited {code}");
            break;
        }
        let answered = Command::new(cli)
            .arg("status")
            .arg("--socket")
            .arg(dir.join("system.settings"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if answered.is_ok_and(|s| s.success()) {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("AGENT DAEMON {}", if ready { "ready" } else { "not-ready" });
    if ready {
        report_confinement(child.id());
    } else {
        diagnose(config);
    }
    Some(child)
}

/// The daemon's plan, its directories prepared and the broker started; `None` after a line
/// that says what failed.
fn prepare(daemon: &str, config: &str, dir: &Path) -> Option<(Plan, Broker)> {
    let args = ["--config", config, "--lang", "en", "--socket"]
        .into_iter()
        .map(str::to_owned)
        .chain([dir.join("system.updated").display().to_string()])
        .collect();
    let Some((plan, dirs)) = confined(daemon, args) else {
        println!("AGENT CONFINE FAILED (shipped updated.toml)");
        return None;
    };
    let (uid, gid) = plan.identity.as_ref().map(|i| (i.uid, i.gid))?;
    for state in &dirs {
        if let Err(e) = own_dir(state, uid, gid) {
            println!("AGENT DIR FAILED {} {e}", state.display());
            return None;
        }
    }
    let Some(broker) = broker(dir, Some((uid, gid))) else {
        println!("AGENT BROKER FAILED");
        return None;
    };
    Some((plan, broker))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(ultar_init::launch::LAUNCH_ARG) {
        let code = ultar_init::launch::launch(args.get(1..).unwrap_or_default());
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    if let [cmd, running, other, table] = &args[..] {
        if cmd == "rawcheck" {
            rawcheck(Path::new(running), Path::new(other), Path::new(table));
            return ExitCode::SUCCESS;
        }
    }
    let [_broker_kind, daemon, cli, config, rest @ ..] = &args[..] else {
        println!("AGENT USAGE ab-agent - <daemon> <cli> <config> [commands]");
        return ExitCode::from(2);
    };
    let dir = PathBuf::from("/tmp/ab-bus");
    let Some((plan, _broker)) = prepare(daemon, config, &dir) else {
        return ExitCode::from(1);
    };
    let Some(mut child) = start_daemon(&plan, cli, config, &dir) else {
        println!("AGENT DAEMON SPAWN FAILED");
        return ExitCode::from(1);
    };
    let mut failed = false;
    for group in rest.split(|w| w == "--").filter(|g| !g.is_empty()) {
        failed |= run_cli(cli, group, &dir.join("system.settings")) != 0;
    }
    let _ = child.kill();
    let _ = child.wait();
    println!("AGENT DONE {}", if failed { "with-failures" } else { "ok" });
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_names_user_rights_and_profile() {
        let app = ultar_sys::sysfilter::Profil::App.filter().anzahl();
        let table = format!(
            "     pid    uid    gid rechte gruppe filter netz name\n\
             7 0 0 1ffff 2 - an ab-agent\n\
             9 841 841 20 2 {app} aus ultar-updated\n"
        );
        assert_eq!(confinement(&table, 9), "uid=841 rights=20 filter=app");
        assert_eq!(confinement(&table, 7), "uid=0 rights=1ffff filter=-");
        assert_eq!(confinement("", 9), "uid=? rights=? filter=?");
    }
}
