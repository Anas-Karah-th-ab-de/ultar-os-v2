//! The helper on a real machine, asked as the shell asks it: every request goes through
//! `agent.ask` of the running service – with the model the machine has, its tools and the
//! person's settings. Prints where it thought, what it did and what it said.
//!
//! `fragtest [--socket PATH] [REQUEST ...]` (default socket: the shell's bus; without requests:
//! the ones of `modelltest-cases.tsv` that only look, so nothing on the machine is changed).
//! Run as root on a developer machine. Last line: `HELFER: n requests, m by a model, k failed`.

use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{AgentState, Answer, Ask, AskMode, Brain};
use ultar_bus::{Client, ClientOptions, TextArg};

/// A model on a processor may take long for the rules and the request.
const WAIT: Duration = Duration::from_secs(240);
const CASES: &str = include_str!("modelltest-cases.tsv");
/// Tools that only look (the default requests are the ones that expect one of them, or none).
const LOOKS: [&str; 8] = [
    "",
    "battery",
    "storage",
    "list_apps",
    "network_status",
    "notifications",
    "help",
    "sound_status",
];

/// Requests that keep, list, run and delete a flow (argument `flows`; needs `assistant.act`).
const FLOWS: [&str; 4] = [
    "Keep a flow named quiet that sets the volume to 20 percent and then mutes the sound. It runs only when I ask.",
    "Which flows do I have?",
    "Run the flow quiet.",
    "Delete the flow quiet.",
];

/// One answer as a line: where it thought, the request, what it said, what it did.
fn line(text: &str, a: &Answer) -> String {
    let said: Vec<String> = a
        .text
        .args
        .iter()
        .map(|x| match x {
            TextArg::Verbatim(t) | TextArg::Key(t) => t.clone(),
            TextArg::Number(n) => n.to_string(),
        })
        .collect();
    let steps: Vec<String> = a
        .steps
        .iter()
        .map(|s| format!("{} {:?} [{}]", s.tool, s.outcome, s.detail))
        .collect();
    format!(
        "{:?} | {text} | {} {:?} | steps: {}",
        a.brain,
        a.text.key,
        said,
        steps.join("; ")
    )
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut socket = String::from("/run/ultar/bus/desktop.sock");
    if args.first().map(String::as_str) == Some("--socket") && args.len() >= 2 {
        socket = args.remove(1);
        args.remove(0);
    }
    if args.first().map(String::as_str) == Some("flows") {
        args = FLOWS.iter().map(|t| (*t).to_owned()).collect();
    }
    if args.is_empty() {
        args = CASES
            .lines()
            .filter_map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                (c.len() == 3 && LOOKS.contains(&c[1])).then(|| c[0].to_owned())
            })
            .collect();
    }
    let bus = match Client::connect(Path::new(&socket), ClientOptions::named("fragtest")) {
        Ok(bus) => bus,
        Err(e) => return println!("HELFER: FEHLER no bus at {socket}: {e:?}"),
    };
    if let Ok(sub) = bus.subscribe::<AgentState>() {
        match sub.recv_timeout(Duration::from_secs(3)) {
            Ok(s) => println!("state: brain {:?} lender {:?}", s.brain, s.lender),
            Err(_) => println!("state: none published"),
        }
    }
    let (mut by_model, mut failed) = (0, 0);
    for text in &args {
        let start = Instant::now();
        let ask = Ask {
            text: text.clone(),
            mode: AskMode::Auto,
            attach: String::new(),
        };
        match bus.call(&ask, WAIT) {
            Ok(a) => {
                by_model += usize::from(a.brain != Brain::Minimal);
                println!("{} ms | {}", start.elapsed().as_millis(), line(text, &a));
            }
            Err(e) => {
                failed += 1;
                println!(
                    "{} ms | FEHLER | {text} | {e:?}",
                    start.elapsed().as_millis()
                );
            }
        }
    }
    println!(
        "HELFER: {} requests, {by_model} by a model, {failed} failed",
        args.len()
    );
}
