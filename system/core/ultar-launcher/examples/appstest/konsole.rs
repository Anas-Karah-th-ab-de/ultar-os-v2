//! `appstest --konsole`: the host drives (`tools/kern-test/apps-funktion.py`). Instead of taking the
//! apps one after the other, the driver reads one command per console line and answers it; the host
//! types into the windows through the emulated keyboard and asks here what really happened to the
//! files, processes and mounts (from outside the apps' cells, as root).
//!
//! ```text
//! @<n> start <id> [uri]    launcher.start, as the shell does for a tile or a double click
//! @<n> stop <id>           launcher.stop, waits until the instance has ended
//! @<n> stand <id>          version, state, pid, restarts and last exit of the instance
//! @<n> setze <key> <text>  settings.set as the administrator (a text setting; `true`, `false`: a switch)
//! @<n> ausgabe <id>        the last lines the app wrote (log service)
//! @<n> protokoll <service> the last records of a service in the log service
//! @<n> modem <command>     to the stand-in modem (`modemdoppel`, started with the first one)
//! @<n> verbund <command>   to the device mesh, as the shell (`verbund.rs`)
//! @<n> sh <command>        a shell line as root (the busybox of `--shell`); its output line by line
//! @<n> ende                stops everything
//! ```
//!
//! Each answer is any number of lines `K<n>| <text>` and one last line `K<n>= <ok|fehler> <text>`:
//! the number keeps answers apart from the kernel's and the services' own lines on the console.

use super::{app, exit_word, output, ui, verbund, CALL, RUN, WAIT};
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Role, Start, Stop};
use ultar_bus::messages::log::Query;
use ultar_bus::messages::settings::{Set, SettingValue};
use ultar_bus::{Client, ClientOptions};

/// Does `what` with a connection of the shell (its socket on the bus).
fn as_shell<T>(what: impl FnOnce(&Client) -> Result<T, String>) -> Result<T, String> {
    static SHELL: Mutex<Option<Client>> = Mutex::new(None);
    let mut shell = SHELL.lock().map_err(|e| e.to_string())?;
    let shell = match &mut *shell {
        Some(shell) => shell,
        none => {
            let socket = format!("{RUN}/bus/desktop.sock");
            let options = ClientOptions::named("appstest");
            let client = Client::connect(Path::new(&socket), options);
            none.insert(client.map_err(|e| format!("{socket}: {e}"))?)
        }
    };
    what(shell)
}

/// `start` with the sign of the person, for whom the driver acts – asked for as the shell, like
/// the remote control of the developer access does (`ultar-sshd oeffne`).
fn signed(start: Start) -> Result<Start, String> {
    let deadline = Instant::now() + WAIT;
    loop {
        // (the stand-in for the shell may still be starting)
        let start = as_shell(|shell| Ok(start.clone().signed(shell)))?;
        if start.activation_token.is_some() {
            return Ok(start);
        }
        if Instant::now() > deadline {
            return Err("the shell gives no sign".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn start(admin: &Client, id: &str, uri: Option<&str>) -> Result<String, String> {
    let start = signed(Start {
        app: id.into(),
        role: Role::Ui,
        activation_token: None,
        uri: uri.map(str::to_owned),
        new_window: false,
    })?;
    let reply = admin.call(&start, CALL).map_err(|e| e.to_string())?;
    Ok(format!("pid={}", reply.pid))
}

fn stop(admin: &Client, id: &str) -> Result<String, String> {
    let stop = Stop {
        app: id.into(),
        role: Role::Ui,
    };
    admin.call(&stop, CALL).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + WAIT;
    while ui(&app(admin, id)?).is_some_and(|i| i.state.is_active()) {
        if Instant::now() > deadline {
            return Err("did not stop".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(String::new())
}

fn state(admin: &Client, id: &str) -> Result<String, String> {
    let status = app(admin, id)?;
    Ok(match ui(&status) {
        Some(i) => format!(
            "version={} state={} pid={} uid={} restarts={} {}",
            status.version,
            i.state.word(),
            i.pid,
            status.uid,
            i.restarts,
            exit_word(i.last_exit)
        ),
        None => format!(
            "version={} state=none pid=0 uid={}",
            status.version, status.uid
        ),
    })
}

/// A text setting or a switch, as the administrator's tool sets it.
fn set(admin: &Client, key: &str, value: &str) -> Result<String, String> {
    let request = Set {
        key: key.into(),
        value: match value {
            "true" => SettingValue::Flag(true),
            "false" => SettingValue::Flag(false),
            text => SettingValue::Text(text.into()),
        },
    };
    let reply = admin.call(&request, CALL).map_err(|e| e.to_string())?;
    Ok(format!("changed={}", reply.changed))
}

/// A command to the stand-in modem on the bus; its answers appear on the console (`MODEM: …`).
fn modem(command: &str) -> Result<String, String> {
    static INPUT: Mutex<Option<ChildStdin>> = Mutex::new(None);
    let mut input = INPUT.lock().map_err(|e| e.to_string())?;
    if input.is_none() {
        // (ends with the machine; its console lines are the host's)
        *input = Command::new(Path::new("/bin").join("modemdoppel"))
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("modemdoppel {e}"))?
            .stdin;
    }
    let pipe = input.as_mut().ok_or("modemdoppel without stdin")?;
    writeln!(pipe, "{command}").map_err(|e| e.to_string())?;
    Ok(String::new())
}

/// A shell line as root, outside every cell.
fn shell(program: Option<&Path>, n: &str, line: &str) -> Result<String, String> {
    let program = program.ok_or("no --shell given")?;
    let out = Command::new(program)
        .args(["sh", "-c", line])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    for text in [&out.stdout, &out.stderr] {
        for line in String::from_utf8_lossy(text).lines() {
            println!("K{n}| {line}");
        }
    }
    match out.status.code() {
        Some(0) => Ok("0".into()),
        code => Err(format!("{code:?}")),
    }
}

fn answer(admin: &Client, sh: Option<&Path>, n: &str, line: &str) -> Result<String, String> {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let (id, more) = rest.split_once(' ').unwrap_or((rest, ""));
    match word {
        "start" => start(admin, id, Some(more).filter(|u| !u.is_empty())),
        "stop" => stop(admin, id),
        "stand" => state(admin, id),
        "setze" => set(admin, id, more),
        "ausgabe" => {
            let lines = output(admin, id)?;
            for line in lines.iter().rev().take(200).rev() {
                println!("K{n}| {line}");
            }
            Ok(lines.len().to_string())
        }
        "protokoll" => {
            let query = Query {
                service: Some(id.into()),
                ..Query::default()
            };
            let reply = admin.call(&query, CALL).map_err(|e| e.to_string())?;
            for record in reply.records.iter().rev().take(20).rev() {
                println!("K{n}| {} {:?}", record.key, record.fields);
            }
            Ok(reply.records.len().to_string())
        }
        "modem" => modem(rest),
        "verbund" => as_shell(|shell| verbund::run(shell, id, more)),
        "sh" => shell(sh, n, rest),
        _ => Err("unknown command".into()),
    }
}

/// Reads commands until `ende` (or the end of the console).
pub fn run(admin: &Client, sh: Option<&Path>) -> Result<(), String> {
    println!("APPTEST: KONSOLE");
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| format!("console {e}"))?;
        // whatever else reached the console line stays in front of the last `@`
        let Some((_, command)) = line.rsplit_once('@') else {
            continue;
        };
        let (n, command) = command.trim().split_once(' ').unwrap_or((command, ""));
        if command == "ende" {
            println!("K{n}= ok");
            return Ok(());
        }
        match answer(admin, sh, n, command) {
            Ok(text) => println!("K{n}= ok {text}"),
            Err(what) => println!("K{n}= fehler {what}"),
        }
    }
    Err("the console ended".into())
}
