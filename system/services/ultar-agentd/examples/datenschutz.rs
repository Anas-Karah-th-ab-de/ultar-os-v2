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
use ultar_svckit::testkit::{Daemon, World, WAIT};

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");

/// TCP connections opened and UDP packets sent in this network so far (IPv4 and IPv6; the kernel
/// counts TCP for both together).
fn attempts() -> (u64, u64) {
    let read = |file: &str| std::fs::read_to_string(file).unwrap_or_default();
    let snmp = read("/proc/self/net/snmp");
    let of = |group: &str, name: &str| -> u64 {
        let mut lines = snmp
            .lines()
            .filter(|l| l.starts_with(&format!("{group}: ")));
        let (Some(names), Some(values)) = (lines.next(), lines.next()) else {
            panic!("no counters for {group}");
        };
        let at = names.split_whitespace().position(|n| n == name);
        let value = at.and_then(|i| values.split_whitespace().nth(i));
        value.and_then(|v| v.parse().ok()).unwrap()
    };
    let six = read("/proc/self/net/snmp6");
    let six = six
        .lines()
        .find_map(|l| l.strip_prefix("Udp6OutDatagrams"))
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(0);
    (of("Tcp", "ActiveOpens"), of("Udp", "OutDatagrams") + six)
}

fn start(world: &World, programs: &Path) -> Vec<Daemon> {
    let at = |name: &str| -> PathBuf { programs.join(name) };
    let (state, seal) = (world.subdir("cloud"), world.subdir("seal"));
    let kept = world.subdir("agent");
    let socket = world.subdir("llm").join("llm.sock");
    let mut daemons = Vec::new();
    if at("ultar-llm").exists() {
        let mut model = std::process::Command::new(at("ultar-llm"));
        model.args(["serve", "--model", "mock:", "--listen", "", "--socket"]);
        daemons.push(Daemon(model.arg(&socket).spawn().unwrap()));
    } else {
        println!("ultar-llm fehlt: ohne Modell-Dienst geprüft");
    }
    let path = |p: &Path| p.to_str().unwrap().to_owned();
    let bus = [String::from("--socket"), path(&socket)];
    let cloud = [
        String::from("--state"),
        path(&state),
        String::from("--seal"),
        path(&seal),
    ];
    let agent = [String::from("--state"), path(&kept)];
    for (program, identity, args) in [
        ("ultar-llm-bus", "system.llmbus", &bus[..]),
        ("ultar-llm-cloud", "system.llmcloud", &cloud[..]),
        ("ultar-agentd", "system.agentd", &agent[..]),
    ] {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        daemons.push(world.spawn(&path(&at(program)), identity, &args));
    }
    daemons
}

/// A day of questions: answered by the small model, the handbook, a fixed command, a look.
fn use_it(shell: &Client) -> usize {
    let mut answered = 0;
    for (words, mode) in [
        ("Wie wird das Wetter morgen in Berlin?", AskMode::Auto),
        ("ابحث في الإنترنت عن أخبار اليوم", AskMode::Auto),
        (
            "open https://example.org and tell me what it says",
            AskMode::Act,
        ),
        ("mute", AskMode::Auto),
        ("Mein WLAN verbindet nicht", AskMode::General),
        ("Gibt es ein Update?", AskMode::Auto),
        ("translate this", AskMode::Clip),
        ("battery", AskMode::Auto),
    ] {
        let mut ask = Ask::new(words);
        ask.mode = mode;
        if mode == AskMode::Clip {
            ask.attach = "http://203.0.113.7/login http://example.org".to_owned();
        }
        match shell.call(&ask, Duration::from_secs(60)) {
            Ok(_) => answered += 1,
            Err(error) => println!("ohne Antwort: {words} | {error}"),
        }
    }
    answered
}

fn main() -> ExitCode {
    let own = std::env::current_exe().unwrap();
    let programs = own.parent().and_then(|p| p.parent()).unwrap().to_owned();
    let ids = [
        "system.agentd",
        "system.llmbus",
        "system.llmcloud",
        "system.shell",
        "app.settings",
    ];
    let before = attempts();
    let world = World::new("datenschutz", SHIPPED, &ids);
    let _daemons = start(&world, &programs);
    let shell = world.client("system.shell");
    let settings = world.client("app.settings");
    let states = settings.subscribe::<CloudState>().unwrap();
    let state = states.recv_timeout(WAIT).unwrap();
    assert!(!state.configured, "a fresh device has no cloud model");
    // the helper is on the bus (it takes calls once it told where it thinks)
    let helper = shell.subscribe::<AgentState>().unwrap();
    helper.recv_timeout(WAIT).unwrap();
    let answered = use_it(&shell);
    // the services' own regular work (they look around every 5 and 10 s)
    std::thread::sleep(Duration::from_secs(25));
    let quiet = attempts();
    println!(
        "DATENSCHUTZ ohne Cloud: {answered} Fragen beantwortet, TCP-Verbindungsversuche {}, UDP-Pakete {}",
        quiet.0 - before.0,
        quiet.1 - before.1
    );
    // the counter-check: a cloud model is set up; checking the key goes out (and fails here)
    let own_server = Configure {
        provider: "openai-compatible".to_owned(),
        endpoint: "https://192.0.2.1".to_owned(),
        model: "x".to_owned(),
    };
    let provider = state.providers.iter().find(|p| p.needs_endpoint);
    let own_server = Configure {
        provider: provider.map_or(own_server.provider.clone(), |p| p.id.clone()),
        ..own_server
    };
    let wait = Duration::from_secs(40);
    let _ = settings.call(&own_server, wait);
    // a made-up key for a made-up server (documentation address, never reached)
    let _ = settings.call(
        &SetKey {
            key: "not-a-key-0000000000".to_owned(),
        },
        wait,
    );
    let after = attempts();
    let seen = (after.0 - quiet.0) + (after.1 - quiet.1);
    println!("DATENSCHUTZ Gegenprobe mit eingetragener Cloud: {seen} Versuche gezählt");
    let dense = quiet == before && answered == 8;
    println!(
        "DATENSCHUTZ: {}",
        match (dense, seen > 0) {
            (true, true) => "ALLES OK",
            (false, _) => "VERBINDUNG ODER FEHLENDE ANTWORT OHNE CLOUD",
            (true, false) => "GEGENPROBE SAH NICHTS (Prüfung wertlos)",
        }
    );
    ExitCode::from(u8::from(!(dense && seen > 0)))
}
