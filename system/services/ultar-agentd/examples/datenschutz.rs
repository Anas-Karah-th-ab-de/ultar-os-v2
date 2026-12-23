//! Does the helper open any connection while no cloud model is set up? Started by
//! `tools/helfer/datenschutz.sh` in a network of its own (a network namespace whose default
//! route ends in the loopback device), so the kernel's own counters answer: every attempt to
//! open a TCP connection or to send a UDP packet (a name lookup) in that network counts – also
//! one that fails, also one that a program would keep quiet about.
//!
//! Real programs beside this one's folder: `ultar-agentd`, `ultar-llm-bus`, `ultar-llm-cloud`, and
//! `ultar-llm serve` when it is there; shipped bus policy; the other services are missing, as on
//! a device that is just starting. First without a cloud model (nothing may leave), then the
//! counter-check: the person enters a key, and the same counters move.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use ultar_bus::messages::agent::{AgentState, Ask, AskMode};
use ultar_bus::messages::llm_cloud::{CloudState, Configure, SetKey};
use ultar_bus::Client;
use ultar_hal_linux::net_counters::{self, Attempts};
use ultar_svckit::testkit::{Daemon, World, WAIT};

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");
/// A day of questions: answered by the small model, the handbook, a fixed command, a look.
const QUESTIONS: &str = include_str!("datenschutz/fragen.tsv");

/// What this network has sent out so far.
fn attempts() -> Result<Attempts, String> {
    net_counters::attempts().ok_or_else(|| "the kernel has no counters".to_owned())
}

fn text(path: &Path) -> Result<String, String> {
    let text = path.to_str().map(str::to_owned);
    text.ok_or_else(|| format!("{}: not a readable path", path.display()))
}

fn start(world: &World, programs: &Path) -> Result<Vec<Daemon>, String> {
    let at = |name: &str| -> PathBuf { programs.join(name) };
    let (state, seal) = (world.subdir("cloud"), world.subdir("seal"));
    let kept = world.subdir("agent");
    let socket = world.subdir("llm").join("llm.sock");
    let mut daemons = Vec::new();
    if at("ultar-llm").exists() {
        let mut model = std::process::Command::new(at("ultar-llm"));
        model.args(["serve", "--model", "mock:", "--listen", "", "--socket"]);
        let model = model.arg(&socket).spawn();
        daemons.push(Daemon(model.map_err(|e| format!("ultar-llm: {e}"))?));
    } else {
        println!("ultar-llm fehlt: Lauf ohne Modell-Dienst");
    }
    let bus = [String::from("--socket"), text(&socket)?];
    let cloud = [
        String::from("--state"),
        text(&state)?,
        String::from("--seal"),
        text(&seal)?,
    ];
    let agent = [String::from("--state"), text(&kept)?];
    for (program, identity, args) in [
        ("ultar-llm-bus", "system.llmbus", &bus[..]),
        ("ultar-llm-cloud", "system.llmcloud", &cloud[..]),
        ("ultar-agentd", "system.agentd", &agent[..]),
    ] {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        daemons.push(world.spawn(&text(&at(program))?, identity, &args));
    }
    Ok(daemons)
}

/// One line of [`QUESTIONS`].
fn question(line: &str) -> Result<Ask, String> {
    let mut part = line.split('\t');
    let (Some(mode), Some(words)) = (part.next(), part.next()) else {
        return Err(format!("fragen.tsv: {line}"));
    };
    let mut ask = Ask::new(words);
    ask.mode = match mode {
        "auto" => AskMode::Auto,
        "act" => AskMode::Act,
        "general" => AskMode::General,
        "clip" => AskMode::Clip,
        _ => return Err(format!("fragen.tsv: mode {mode}")),
    };
    ask.attach = part.next().unwrap_or_default().to_owned();
    Ok(ask)
}

/// Asks everything; how many questions there were, and how many got an answer.
fn use_it(shell: &Client) -> Result<(usize, usize), String> {
    let (mut asked, mut answered) = (0, 0);
    for line in QUESTIONS.lines().filter(|l| !l.starts_with('#')) {
        let ask = question(line)?;
        asked += 1;
        match shell.call(&ask, Duration::from_secs(60)) {
            Ok(_) => answered += 1,
            Err(error) => println!("ohne Antwort: {} | {error}", ask.text),
        }
    }
    Ok((asked, answered))
}

/// The person sets up a cloud model; checking the key goes out (and fails here).
fn set_up_cloud(settings: &Client, state: &CloudState) {
    let provider = state.providers.iter().find(|p| p.needs_endpoint);
    let own_server = Configure {
        provider: provider.map_or("openai-compatible".to_owned(), |p| p.id.clone()),
        endpoint: "https://192.0.2.1".to_owned(),
        model: "x".to_owned(),
    };
    let wait = Duration::from_secs(40);
    let _ = settings.call(&own_server, wait);
    // a made-up key for a made-up server (documentation address, never reached)
    let key = "not-a-key-0000000000".to_owned();
    let _ = settings.call(&SetKey { key }, wait);
}

/// The whole check; `true` when nothing left without a cloud model and the counter-check saw
/// something.
fn check() -> Result<bool, String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let programs = own.parent().and_then(Path::parent);
    let programs = programs.ok_or("no folder with the programs")?;
    let ids = [
        "system.agentd",
        "system.llmbus",
        "system.llmcloud",
        "system.shell",
        "app.settings",
    ];
    let before = attempts()?;
    let world = World::new("datenschutz", SHIPPED, &ids);
    let _daemons = start(&world, programs)?;
    let shell = world.client("system.shell");
    let settings = world.client("app.settings");
    let states = settings.subscribe::<CloudState>();
    let states = states.map_err(|e| format!("llmcloud.state: {e}"))?;
    let state = states.recv_timeout(WAIT);
    let state = state.map_err(|e| format!("llmcloud.state: {e}"))?;
    assert!(!state.configured, "a fresh device has no cloud model");
    // the helper is on the bus (it takes calls once it told where it thinks)
    let helper = shell.subscribe::<AgentState>();
    let helper = helper.map_err(|e| format!("agent.state: {e}"))?;
    let there = helper.recv_timeout(WAIT);
    there.map_err(|e| format!("agent.state: {e}"))?;
    let (asked, answered) = use_it(&shell)?;
    // the services' own regular work (they look around every 5 and 10 s)
    std::thread::sleep(Duration::from_secs(25));
    let quiet = attempts()?;
    let (tcp, udp) = (quiet.tcp - before.tcp, quiet.udp - before.udp);
    println!(
        "DATENSCHUTZ ohne Cloud: {answered} von {asked} Fragen beantwortet, \
         TCP-Verbindungsversuche {tcp}, UDP-Pakete {udp}"
    );
    set_up_cloud(&settings, &state);
    let after = attempts()?;
    let seen = (after.tcp - quiet.tcp) + (after.udp - quiet.udp);
    println!("DATENSCHUTZ Gegenprobe mit eingetragener Cloud: {seen} Versuche");
    let dense = quiet == before && asked == 8 && answered == asked;
    println!(
        "DATENSCHUTZ: {}",
        match (dense, seen > 0) {
            (true, true) => "ALLES OK",
            (false, _) => "VERBINDUNG ODER FEHLENDE ANTWORT OHNE CLOUD",
            (true, false) => "GEGENPROBE SAH NICHTS (Nachweis wertlos)",
        }
    );
    Ok(dense && seen > 0)
}

fn main() -> ExitCode {
    match check() {
        Ok(held) => ExitCode::from(u8::from(!held)),
        Err(error) => {
            println!("DATENSCHUTZ: FEHLER {error}");
            ExitCode::FAILURE
        }
    }
}
