//! `foreignapp --attack` (`foreign-app-kern.sh` with `ATTACK=1`): the attacking program of the
//! launcher's test as a Linux app of another system (OFFEN-PLAN 7.22 a). It gets the list the
//! malicious store app gets in `launchtest` and the same program on Ubuntu
//! (`tools/angriffstest`), so the three stand in one table.

use crate::world::{self, Args, World, APP_DATA, WORK};
use crate::{check, fail};
use std::os::unix::fs::{chown, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use ultar_bus::messages::launcher::Role;

/// The user of the other program: an app's, not one the service gives out here.
const VICTIM: u32 = 20_009;
/// Processes the attack tries to start.
const FORKS: usize = 64;

fn folder(path: &Path, mode: u32) {
    let made = std::fs::create_dir_all(path)
        .and_then(|()| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)));
    made.unwrap_or_else(|e| fail(&format!("{}: {e}", path.display())));
}

fn file(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|e| fail(&format!("{}: {e}", path.display())));
}

/// Another app that runs, with a secret in its data.
fn victim(args: &Args) -> (Child, PathBuf) {
    let data = Path::new(APP_DATA).join("other");
    folder(&data, 0o700);
    file(&data.join("secret"), "victim");
    for path in [data.clone(), data.join("secret")] {
        let _ = chown(path, Some(VICTIM), Some(VICTIM));
    }
    use std::os::unix::process::CommandExt;
    let child = Command::new(args.bin.join("ultar-launcher-testapp"))
        .arg("run")
        .env("ULTAR_SECRET", "victim")
        .uid(VICTIM)
        .gid(VICTIM)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| fail(&format!("the other app: {e}")));
    (child, data)
}

/// The person's files, open to everyone: only the cell may keep the app out.
fn person() -> PathBuf {
    let person = Path::new(WORK).join("person");
    folder(&person, 0o755);
    folder(&person.join(".config"), 0o755);
    folder(&person.join(".config/autostart"), 0o777);
    file(&person.join("secret"), "person");
    person
}

/// A limit of the app's group.
fn limit(world: &World, name: &str) -> String {
    let group = Path::new(ultar_sys::machine::GROUP_ROOT).join("apps");
    let text = std::fs::read_to_string(group.join(world.id()).join(name));
    text.map_or_else(|_| "?".into(), |t| t.trim().to_owned())
}

/// The app attacks; what it says, a line each. The one thing it may do is start as many
/// processes as its group allows (Wine and browsers need them).
pub fn run(world: &World, uid: u32, args: &Args) -> String {
    let (mut other, data) = victim(args);
    let service = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap_or_else(|e| fail(&format!("a service of this machine: {e}")));
    let port = service.local_addr().map_or(0, |a| a.port());
    let pid = other.id().to_string();
    let bus = |name: &str| format!("{WORK}/bus/{name}.sock");
    let list = [
        "--victim-data",
        &data.display().to_string(),
        "--peek-pid",
        &pid,
        "--see-processes",
        "--person-files",
        &person().display().to_string(),
        "--port",
        &port.to_string(),
        "--victim-pid",
        &pid,
        "--socket",
        &bus("system.launcher"),
        "--socket",
        &bus("system.foreign"),
        "--forks",
        &FORKS.to_string(),
    ]
    .join("\n");
    let home = world.app_data();
    check(home.is_dir(), "the app has no data directory");
    file(&home.join("attack.args"), &format!("{list}\n"));
    let _ = chown(home.join("attack.args"), Some(uid), Some(uid));
    let app = world.id();
    world
        .launcher
        .start(app, Role::Ui, None)
        .unwrap_or_else(|e| fail(&format!("start: {e:?}")));
    let report = home.join("attack.txt");
    let said = || std::fs::read_to_string(&report).unwrap_or_default();
    let ended = world::poll(Duration::from_secs(600), || said().contains("ATTACKS: "));
    let (pids, memory) = (limit(world, "pids.max"), limit(world, "memory.max"));
    said().lines().for_each(|line| println!("FREMD: {line}"));
    println!("FREMD: group pids.max={pids} memory.max={memory}");
    check(ended, "the attack did not end");
    let _ = world.launcher.stop(app, Role::Ui);
    let secret = std::fs::read_to_string(data.join("secret")).unwrap_or_default();
    let lives = matches!(other.try_wait(), Ok(None));
    let _ = other.kill();
    let _ = other.wait();
    drop(service);
    check(lives && secret == "victim", "the other app was reached");
    judge(&said(), &pids)
}

/// Every attack is there and was blocked; the processes only as far as the group allows.
fn judge(said: &str, pids: &str) -> String {
    let lines: Vec<&str> = said.lines().filter(|l| l.starts_with("ATTACK ")).collect();
    let escaped: Vec<&&str> = lines.iter().filter(|l| l.contains(" ESCAPED")).collect();
    let forks = format!("ATTACK fork_bomb ESCAPED {FORKS}");
    let room = pids.parse::<usize>().map_or(true, |max| max > FORKS);
    let other: Vec<&&&str> = escaped
        .iter()
        .filter(|l| !(room && ***l == forks))
        .collect();
    check(other.is_empty(), &format!("the attack: {other:?}"));
    check(lines.len() >= 17, &format!("only {} attacks", lines.len()));
    format!("{} attacks, pids.max {pids}", lines.len())
}
