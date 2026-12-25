//! `foreigninstall` – files of a person installed on a device as Files does it (`foreign.inspect`,
//! `foreign.install`, nothing allowed), one after the other: `tools/foreign/geraet-einbau.sh`. The
//! administrator's question comes as always; a person answers it in the system dialog, never this
//! program.
//!
//! ```text
//! foreigninstall [--as UID:GID] [--bus SOCKET] FILE…
//! ```
//!
//! `--as`: a shell of root starts it again as the user of Files, by which the bus and the service
//! know the caller. A line per step, last line `EINBAU: ALLES OK (<apps>)` or `EINBAU: FEHLER (…)`.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::foreign::{
    Inspect, InspectOutcome, Install, InstallFrom, InstallOutcome, Progress, Step,
};
use ultar_bus::{BusError, Client, ClientOptions, TypedSubscription};

/// The bus of the apps (`rootfs/etc/ultar/services/bus.toml`).
const APPS_BUS: &str = "/run/ultar/appbus/bus.sock";
/// The service reads a package in its cell before it answers.
const ANSWER: Duration = Duration::from_secs(180);
/// Somebody types the password, then the package manager works.
const JOB: Duration = Duration::from_secs(1800);
/// The service does one thing at a time: a program just removed still leaves the Linux area.
const BUSY: Duration = Duration::from_secs(300);

/// The word after `name`, both taken out of `words`.
fn take(words: &mut Vec<String>, name: &str) -> Option<String> {
    let at = words.iter().position(|w| w == name)?;
    words.remove(at);
    (at < words.len()).then(|| words.remove(at))
}

fn said(e: BusError) -> String {
    format!("bus: {e:?}")
}

/// The same work again as `user` (`UID:GID`); its exit code.
fn again_as(user: &str, socket: &str, files: &[String]) -> Result<i32, String> {
    let ids = user.split_once(':');
    let ids = ids.and_then(|(u, g)| Some((u.parse().ok()?, g.parse().ok()?)));
    let (uid, gid): (u32, u32) = ids.ok_or("--as UID:GID")?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut again = std::process::Command::new(me);
    again.args(["--bus", socket]).args(files).uid(uid).gid(gid);
    let ended = again.status().map_err(|e| e.to_string())?;
    Ok(ended.code().unwrap_or(1))
}

/// Follows the job to its end: the apps it made.
fn end_of(steps: &TypedSubscription<Progress>, job: u64) -> Result<Vec<String>, String> {
    let until = Instant::now() + JOB;
    let mut asked = false;
    while Instant::now() < until {
        let step = match steps.recv_timeout(Duration::from_secs(5)) {
            Ok(step) if step.job == job => step,
            Ok(_) | Err(BusError::Timeout) => continue,
            Err(e) => return Err(said(e)),
        };
        match step.step {
            Step::Confirm if !asked => {
                asked = true;
                println!("  wartet auf das Kennwort im Systemdialog");
            }
            Step::Done => return Ok(step.apps),
            Step::Cancelled => return Err("nicht bestaetigt".into()),
            Step::Failed(why) => return Err(format!("{why:?}")),
            _ => {}
        }
    }
    Err("kein Ende".into())
}

/// Installs one file; the apps it made.
fn install(bus: &Client, path: &str) -> Result<Vec<String>, String> {
    let steps = bus.subscribe::<Progress>().map_err(said)?;
    let ask = Inspect { path: path.into() };
    let found = match bus.call(&ask, ANSWER).map_err(said)?.outcome {
        InspectOutcome::Found(found) => found,
        other => return Err(format!("{other:?}")),
    };
    println!(
        "  {:?} {} {}, {} KiB, installierbar: {} {}",
        found.source,
        found.name,
        found.version,
        found.size_bytes >> 10,
        found.installable,
        found.refusal.map(|r| format!("{r:?}")).unwrap_or_default(),
    );
    let install = Install {
        from: InstallFrom::File(path.into()),
        choices: found.suggested,
    };
    let until = Instant::now() + BUSY;
    loop {
        match bus.call(&install, ANSWER).map_err(said)?.outcome {
            InstallOutcome::Started(job) => return end_of(&steps, job),
            InstallOutcome::Busy if Instant::now() < until => {
                std::thread::sleep(Duration::from_secs(2));
            }
            other => return Err(format!("{other:?}")),
        }
    }
}

/// All files, one after the other; the apps.
fn run(socket: &str, files: &[String]) -> Result<Vec<String>, String> {
    let options = ClientOptions::named("org.ultar.files");
    let bus = Client::connect(Path::new(socket), options).map_err(said)?;
    let mut apps = Vec::new();
    for path in files {
        println!("EINBAU {path}");
        let made = install(&bus, path).map_err(|e| format!("{path}: {e}"))?;
        println!("  eingebaut: {}", made.join(" "));
        apps.extend(made);
    }
    Ok(apps)
}

fn main() {
    let mut words: Vec<String> = std::env::args().skip(1).collect();
    let user = take(&mut words, "--as");
    let socket = take(&mut words, "--bus").unwrap_or_else(|| APPS_BUS.into());
    let ended = match user {
        Some(user) => again_as(&user, &socket, &words),
        None => run(&socket, &words).map(|apps| {
            println!("EINBAU: ALLES OK ({})", apps.join(" "));
            0
        }),
    };
    std::process::exit(ended.unwrap_or_else(|e| {
        println!("EINBAU: FEHLER ({e})");
        1
    }));
}
