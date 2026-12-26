//! OFFEN-PLAN 5.1b: the words of an answer reach whoever asked while the model still writes
//! them. The whole way with the shipped bus policy and the real programs: `ultar-agentd`,
//! `ultar-llm-bus` and the model service `ultar-llm` with its test engine, which writes one word
//! every 100 ms. Only the settings are a stand-in.

mod log_sink;
mod office_bench;

use office_bench::{call, latest, serve_settings};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{AgentState, Ask, Brain, Cancel, Progress, Reach};
use ultar_bus::{Client, TextArg, TypedSubscription};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");
const STAND_IN: &str = r#"
[[rule]]
identity = "system.stand_in"
register = ["settings"]
"#;

/// The model service and its bus face, built next to this crate's own binary.
fn programs() -> PathBuf {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BUILT
        .get_or_init(|| {
            let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
            let build = |package: &[&str]| {
                let built = Command::new(env!("CARGO"))
                    .args(["build", "--quiet", "--locked", "--bins", "-p"])
                    .args(package)
                    .current_dir(&repo)
                    .status()
                    .unwrap();
                assert!(built.success(), "{package:?} must build");
            };
            // the test engine needs no llama.cpp
            build(&["ultar-llm", "--no-default-features"]);
            build(&["ultar-llm-bus"]);
            let own = Path::new(env!("CARGO_BIN_EXE_ultar-agentd"));
            own.parent().unwrap().to_owned()
        })
        .clone()
}

struct Bench {
    world: World,
    shell: Client,
    progress: TypedSubscription<Progress>,
    _programs: Vec<Daemon>,
}

fn bench(tag: &str) -> Bench {
    let ids = [
        "system.agentd",
        "system.stand_in",
        "system.shell",
        "system.llmbus",
        "app.settings",
    ];
    let world = World::new(tag, &format!("{SHIPPED}{STAND_IN}"), &ids);
    let bin = programs();
    serve_settings(&world);
    let socket = world.dir.join("llm.sock");
    let config = world.dir.join("llm.toml");
    std::fs::write(
        &config,
        "model = \"mock:say\"\nmin_battery = 0\nmax_temp_c = 0.0\n",
    )
    .unwrap();
    let model = Command::new(bin.join("ultar-llm"))
        .args(["serve", "--listen", ""])
        .arg("--config")
        .arg(&config)
        .arg("--socket")
        .arg(&socket)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let log = log_sink::LogSink::new(&world.dir);
    let args = ["--log-socket", &log.arg()];
    let face = bin.join("ultar-llm-bus");
    let programs = vec![
        Daemon(model),
        world.spawn(
            face.to_str().unwrap(),
            "system.llmbus",
            &["--socket", socket.to_str().unwrap()],
        ),
        world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &args),
    ];
    latest::<Reach>(&world.client("app.settings"), |r| r.acts);
    let shell = world.client("system.shell");
    latest::<AgentState>(&shell, |s| s.brain == Brain::Local);
    Bench {
        progress: shell.subscribe().unwrap(),
        shell,
        world,
        _programs: programs,
    }
}

/// (English, as what the helper adds: the test engine says all of it back, and an answer in
/// another language than the person's would be asked for once more)
const WORDS: &str = "what is one two three four five six seven eight nine ten مرحبا";

fn saying(b: &Bench) -> Option<String> {
    match b.progress.try_recv() {
        Ok(Some(Progress::Saying(words))) => Some(words),
        Ok(Some(other)) => panic!("{other:?}"),
        _ => None,
    }
}

#[test]
fn the_words_arrive_while_the_model_writes_and_the_answer_is_whole() {
    let b = bench("agent-stream");
    let asker = b.world.client("system.shell");
    let begun = Instant::now();
    let asked = std::thread::spawn(move || call(&asker, &Ask::new(WORDS)).unwrap());
    let mut seen: Vec<(Duration, String)> = Vec::new();
    while !asked.is_finished() {
        match saying(&b) {
            Some(words) => seen.push((begun.elapsed(), words)),
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    let (answer, took) = (asked.join().unwrap(), begun.elapsed());
    let [TextArg::Verbatim(whole)] = answer.text.args.as_slice() else {
        panic!("{answer:?}");
    };
    assert_eq!(answer.brain, Brain::Local);
    let after = whole.split_once(WORDS).map(|(_, after)| after);
    // (between them the time of the request, `workshop::Work::new`)
    let after = after.and_then(|after| after.strip_prefix("\n(It is now "));
    let language = after.and_then(|after| after.split_once(".)\n"));
    let language = language.map(|(_, language)| language);
    let wanted = "(What you say to them is in English.)";
    assert_eq!(language, Some(wanted), "{whole}");
    // several beginnings of exactly this answer, each longer than the one before
    assert!(seen.len() >= 4, "{seen:?}");
    for pair in seen.windows(2) {
        assert!(pair[0].1.len() < pair[1].1.len(), "{pair:?}");
    }
    for (_, words) in &seen {
        assert!(whole.starts_with(words.as_str()), "{words:?} of {whole:?}");
    }
    // the first of them long before the answer
    assert!(seen[0].0 * 2 < took, "{:?} of {took:?}", seen[0].0);
}

#[test]
fn after_stop_no_further_word_arrives_and_the_next_answer_comes() {
    let b = bench("agent-stream-stop");
    let asker = b.world.client("system.shell");
    let long = "wort ".repeat(300);
    let asked = std::thread::spawn(move || call(&asker, &Ask::new(long)).unwrap());
    assert!(wait_until(WAIT, || saying(&b).is_some()));
    assert_eq!(call(&b.shell, &Cancel {}).unwrap().stopped, 1);
    assert_eq!(asked.join().unwrap().text.key, "agent.stopped");
    // what was on its way, then silence
    std::thread::sleep(Duration::from_millis(300));
    while saying(&b).is_some() {}
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(saying(&b), None);
    // the model is free: 30 s of words nobody waits for are not written
    let begun = Instant::now();
    assert_eq!(
        call(&b.shell, &Ask::new("kurz")).unwrap().text.key,
        "agent.says"
    );
    assert!(begun.elapsed() < Duration::from_secs(8));
}
