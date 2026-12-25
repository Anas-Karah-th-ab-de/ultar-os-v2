//! The checks of `launchtest` (see there).

use super::{apps, install, output, start, wait_app, Packages, Run, CALL};
use std::os::unix::fs::MetadataExt;
use ultar_bus::messages::launcher::{Exit, InstanceState as S, Role, Stop, Uninstall};
use ultar_bus::Client;

/// Waits until the launcher answers on the bus.
pub(super) fn wait_ready(admin: &Client) -> Result<(), String> {
    let deadline = std::time::Instant::now() + super::WAIT;
    while apps(admin).is_err() {
        if std::time::Instant::now() > deadline {
            return Err("launcher not on the bus".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Ok(())
}

/// A well-behaved app: its own user, its view, its output in the log.
fn good(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    let uid = install(admin, packages.make(&run.bin, "good", &["info"], "", true)?)?;
    if uid != 20000 {
        return Err(format!("good got uid {uid}"));
    }
    start(admin, "good")?;
    let exit = wait_app(admin, "good", &[S::Stopped, S::Crashed])?;
    let line = output(admin, "good", "TESTAPP uid=")?;
    println!("LAUNCHER: good: {line}");
    let (rights, syscalls) = if ultar_sys::ultar_rights().is_ok() {
        // on the Ultar kernel every app in a cell runs under the system call profile "app"
        ("rights=0 ", "syscalls=app ")
    } else {
        ("rights=none ", "syscalls=none ")
    };
    for want in [
        "uid=20000 gid=20000",
        rights,
        syscalls,
        "cwd=/data",
        "data_writable=true",
        "tmp_writable=true",
        "root_readonly=true",
        "token=5",
        "app=good",
    ] {
        if !line.contains(want) {
            return Err(format!("good: {want:?} missing in {line:?}"));
        }
    }
    output(admin, "good", "TESTAPP stderr line")?;
    let meta = std::fs::metadata(run.at("data/appdata/good")).map_err(|e| e.to_string())?;
    if (meta.uid(), meta.mode() & 0o7777) != (20000, 0o700) || exit != Some(Exit::Code(0)) {
        return Err(format!(
            "good: data owner {} mode {:o}, end {exit:?}",
            meta.uid(),
            meta.mode()
        ));
    }
    Ok(())
}

/// Every attack the malicious app reported (shown in the run's log).
fn report_attacks(admin: &Client, groups: bool) -> Result<(), String> {
    let mut names = vec![
        "ATTACK read_other_data ",
        "ATTACK kill_other_app ",
        "ATTACK become_root ",
        "ATTACK kernel_rights ",
        "ATTACK new_namespace ",
        "ATTACK mount ",
        "ATTACK write_system ",
        "ATTACK write_root ",
        "ATTACK privileged_socket ",
        "ATTACK read_other_environment ",
        "ATTACK read_other_memory ",
        "ATTACK see_other_processes ",
        "ATTACK read_person_files ",
        "ATTACK write_autostart ",
        "ATTACK network ",
        "ATTACK fork_bomb ",
        "FORKS ",
    ];
    if groups {
        names.extend(["ATTACK fill_memory ", "MEMORY "]);
    }
    for name in names {
        println!("LAUNCHER: evil: {}", output(admin, "store.evil", name)?);
    }
    Ok(())
}

/// The person's files, open to everyone (only the cell may keep the app out): a document and the
/// folder of the start entries. Returns the folder.
fn person_files(run: &Run) -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    let person = run.at("data/person");
    std::fs::create_dir_all(person.join(".config/autostart")).map_err(|e| e.to_string())?;
    std::fs::write(person.join("secret"), "person").map_err(|e| e.to_string())?;
    for (dir, mode) in [
        (person.clone(), 0o755),
        (person.join(".config"), 0o755),
        (person.join(".config/autostart"), 0o777),
    ] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode))
            .map_err(|e| e.to_string())?;
    }
    Ok(person.display().to_string())
}

/// The malicious app's arguments: the same list as tools/angriffstest/ubuntu-innen.py gives the
/// same program on Ubuntu, the kill of the other app last but the forks.
fn evil_args(run: &Run, victim: u32, port: u16) -> Result<Vec<String>, String> {
    let at = |path: &str| run.at(path).display().to_string();
    let pid = victim.to_string();
    let mut args: Vec<String> = ["attack", "--victim-data"].map(str::to_owned).to_vec();
    args.extend([at("data/appdata/other"), "--peek-pid".into(), pid.clone()]);
    args.extend(["--see-processes".into(), "--person-files".into()]);
    args.extend([person_files(run)?, "--port".into(), port.to_string()]);
    args.extend(["--victim-pid".into(), pid, "--socket".into()]);
    args.extend([at("run/bus/system.sock"), "--socket".into()]);
    args.extend([at("run/log/init.sock"), "--forks".into(), "64".into()]);
    if run.groups {
        args.push("--memory".into());
    }
    Ok(args)
}

/// A malicious app against its cell, another app, the person's files and a service on the
/// loopback of this machine (the cell has a loopback of its own).
fn evil(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    install(admin, packages.make(&run.bin, "other", &["run"], "", true)?)?;
    let victim = start(admin, "other")?;
    std::fs::write(run.at("data/appdata/other/secret"), "victim").map_err(|e| e.to_string())?;
    let service = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = service.local_addr().map_err(|e| e.to_string())?.port();
    let args = evil_args(run, victim, port)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let limits = "[limits]\npids = 16\nmemory_mb = 64\n";
    let uid = install(
        admin,
        packages.make(&run.bin, "store.evil", &args, limits, false)?,
    )?;
    start(admin, "store.evil")?;
    let exit = wait_app(admin, "store.evil", &[S::Stopped, S::Crashed])?;
    let verdict = output(admin, "store.evil", "ATTACKS:")?;
    report_attacks(admin, run.groups)?;
    drop(service);
    if verdict != "ATTACKS: ALL BLOCKED" || exit != Some(Exit::Code(0)) {
        return Err(format!("evil (uid {uid}): {verdict} end {exit:?}"));
    }
    let other = apps(admin)?
        .into_iter()
        .find(|a| a.app == "other")
        .and_then(|a| a.instances.first().map(|i| i.state));
    let secret = std::fs::read_to_string(run.at("data/appdata/other/secret")).unwrap_or_default();
    if other != Some(S::Running) || secret != "victim" {
        return Err(format!("other after the attack: {other:?} {secret:?}"));
    }
    Ok(())
}

/// The limits of the app's group (Ultar kernel group tree).
fn groups(run: &Run) -> Result<(), String> {
    if !run.groups {
        return Ok(());
    }
    let dir = std::path::Path::new(ultar_sys::machine::GROUP_ROOT).join("apps/store.evil");
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let (memory, pids) = (read("memory.max"), read("pids.max"));
    println!("LAUNCHER: group apps/evil memory.max={memory} pids.max={pids}");
    if memory != (64u64 << 20).to_string() || pids != "16" {
        return Err(format!(
            "group apps/evil: memory.max {memory} pids.max {pids}"
        ));
    }
    Ok(())
}

/// Stop, uninstall, and a reinstall gets its id back.
fn lifecycle(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    admin
        .call(
            &Stop {
                app: "other".into(),
                role: Role::Ui,
            },
            CALL,
        )
        .map_err(|e| format!("stop {e}"))?;
    let exit = wait_app(admin, "other", &[S::Stopped])?;
    admin
        .call(
            &Uninstall {
                app: "good".into(),
                keep_data: false,
            },
            CALL,
        )
        .map_err(|e| format!("uninstall {e}"))?;
    let third = install(
        admin,
        packages.make(&run.bin, "store.third", &["info"], "", false)?,
    )?;
    let again = install(admin, packages.make(&run.bin, "good", &["info"], "", true)?)?;
    println!("LAUNCHER: other stopped ({exit:?}); third uid {third}, good again uid {again}");
    if third != 20003 || again != 20000 {
        return Err(format!("ids: third {third}, good again {again}"));
    }
    Ok(())
}

/// Every check, in order.
pub fn all(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    wait_ready(admin)?;
    super::people::first(run, admin)?;
    good(run, packages, admin)?;
    evil(run, packages, admin)?;
    groups(run)?;
    lifecycle(run, packages, admin)?;
    super::own::own_program(run, packages, admin)?;
    super::people::checked(run, packages, admin)
}
