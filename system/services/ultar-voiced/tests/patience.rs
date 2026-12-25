//! A helper whose model has to load first (OFFEN-PLAN 11.24 a): the person who asked by voice
//! hears after a while that it is still thinking, and then the answer – once each.

use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::agent::{Answer, AskVoice, Brain};
use ultar_bus::messages::llm::{think_time, LOAD_TIME};
use ultar_bus::messages::voice::{AudioDone, Play};
use ultar_bus::Text;
use ultar_svckit::testkit::World;
use ultar_voiced::engine::{EngineError, Speaker, Transcriber};
use ultar_voiced::job::{self, End, Setup, Work};

const POLICY: &str = r#"
[[rule]]
identity = "system.voiced"
call = ["audio.play", "agent.ask_voice"]

[[rule]]
identity = "system.agentd"
register = ["agent"]

[[rule]]
identity = "system.audiod"
register = ["audio"]
"#;

/// Understands "open the settings" and writes down what it has to say.
#[derive(Default)]
struct Voice(Mutex<Vec<String>>);

impl Transcriber for Voice {
    fn installed(&self, _: &str) -> bool {
        true
    }

    fn transcribe(&self, _: &[i16], _: u32, _: &str, _: &str) -> Result<String, EngineError> {
        Ok("open the settings".into())
    }
}

impl Speaker for Voice {
    fn installed(&self) -> bool {
        true
    }

    fn synthesize(&self, text: &str, _: &str) -> Result<Play, EngineError> {
        self.0.lock().unwrap().push(text.to_owned());
        Ok(Play::default())
    }
}

/// What is said when the helper needs `takes` and the person is told after `patience`.
fn said(tag: &str, takes: Duration, patience: Duration) -> Vec<String> {
    let world = World::new(
        tag,
        POLICY,
        &["system.voiced", "system.agentd", "system.audiod"],
    );
    world.serve("system.agentd", "agent", move |request| {
        assert_eq!(
            request.decode::<AskVoice>().unwrap().text,
            "open the settings"
        );
        std::thread::sleep(takes);
        let _ = request.reply(&Answer {
            text: Text::key("agent.stopped"),
            brain: Brain::Local,
            steps: Vec::new(),
        });
    });
    world.serve("system.audiod", "audio", |request| {
        let _ = request.reply(&AudioDone { ok: true });
    });
    let voice = Arc::new(Voice::default());
    let client = world.client("system.voiced");
    let setup = Setup {
        language: "en",
        model: "",
        client: &client,
        stt: voice.as_ref(),
        tts: voice.as_ref(),
        patience,
    };
    let work = Work::Request {
        pcm: vec![0; 16],
        locked: false,
    };
    assert_eq!(job::run(&setup, work, &|| {}), End::default());
    let said = voice.0.lock().unwrap().clone();
    said
}

#[test]
fn a_helper_that_takes_long_says_so_and_then_answers() {
    let tr = ultar_voiced::speech::translator("en");
    let text = |key: &str| ultar_voiced::speech::say(&tr, &Text::key(key));
    let (answer, wait) = (text("agent.stopped"), text("voice.say.still_thinking"));
    assert!(!wait.is_empty() && wait != "voice.say.still_thinking");
    let (short, long) = (Duration::from_millis(50), Duration::from_millis(1500));
    assert_eq!(said("voice-slow", long, short), [wait, answer.clone()]);
    assert_eq!(said("voice-quick", short, 20 * long), [answer]);
}

/// The time a model needs to load does not count as thinking.
#[test]
fn the_helper_may_load_its_model_first() {
    assert!(job::ASK_TIME >= think_time(1024) + LOAD_TIME);
    assert!(job::PATIENCE < Duration::from_secs(15));
}
