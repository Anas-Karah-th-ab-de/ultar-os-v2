//! The real `ultar-llm-bus` between a test bus and a stand-in for the model service's
//! socket: the state follows the model service, a call is passed on, and without the model
//! service there is simply no model.

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::llm::{Complete, CompleteStream, LlmState, ModelClass, Piece};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.llm"
register = ["llm"]
publish = ["llm.state", "llm.piece"]
call = ["settings.get", "init.switch"]
subscribe = ["settings.changed"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]

[[rule]]
identity = "system.init"
register = ["init"]

[[rule]]
identity = "system.agentd"
call = ["llm.complete", "llm.complete_stream"]
subscribe = ["llm.state", "llm.piece"]
"#;

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(20));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

fn reply(path: &str, request: &str, seen_model: &std::sync::Mutex<Option<String>>) -> String {
    let body = match path {
        "/health" => r#"{"status":"ok","engine":"idle","model":null}"#.to_owned(),
        "/v1/models" => r#"{"object":"list","data":[
            {"id":"tiny","meta":{"bytes":400000000}},
            {"id":"qwen-4b","meta":{"bytes":2500000000}},
            {"id":"big","meta":{"bytes":20000000000}}]}"#
            .to_owned(),
        _ if request.contains("\"stream\":true") => {
            // An event stream: the user's words in capitals, one character a line; "fail" in
            // the words breaks the stream in the middle.
            let json: serde_json::Value =
                serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
            let said = json["messages"][1]["content"]
                .as_str()
                .unwrap()
                .to_uppercase();
            let mut events = String::from(
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\n\n",
            );
            for c in said.chars() {
                let line =
                    serde_json::json!({"choices":[{"index":0,"delta":{"content": c.to_string()}}]});
                events.push_str(&format!("data: {line}\n\n"));
            }
            if said.contains("FAIL") {
                events.push_str(
                    "data: {\"error\":{\"message\":\"gone\",\"code\":500}}\n\ndata: [DONE]\n\n",
                );
            } else {
                events.push_str(
                    "data: {\"choices\":[],\"usage\":{\"total_tokens\":1}}\n\ndata: [DONE]\n\n",
                );
            }
            return format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{events}"
            );
        }
        _ => {
            // Answers with the user's words in capitals, so the test sees they arrived.
            let json: serde_json::Value =
                serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
            let said = json["messages"][1]["content"]
                .as_str()
                .unwrap()
                .to_uppercase();
            // The model the bridge asked for (the person's choice), for the test to read.
            *seen_model.lock().unwrap() = json["model"].as_str().map(str::to_owned);
            serde_json::json!({"choices":[{"message":{"content": said}}]}).to_string()
        }
    };
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

/// Reads head and body: the bridge writes them in two steps.
fn whole_request(stream: &mut impl Read) -> String {
    let mut got = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let text = String::from_utf8_lossy(&got).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .find_map(|l| l.strip_prefix("Content-Length: "))
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(0);
            if body.len() >= length {
                return text;
            }
        }
        let n = stream.read(&mut buffer).unwrap();
        if n == 0 {
            return String::from_utf8_lossy(&got).into_owned();
        }
        got.extend_from_slice(&buffer[..n]);
    }
}

/// The model service's socket: answers the requests the bridge makes and keeps the model
/// of the last completion in `seen_model`.
fn model_service(socket: &Path, seen_model: std::sync::Arc<std::sync::Mutex<Option<String>>>) {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let request = whole_request(&mut stream);
            let path = request.split_whitespace().nth(1).unwrap_or("");
            let answer = reply(path, &request, &seen_model);
            stream.write_all(answer.as_bytes()).unwrap();
        }
    });
}

fn state_of(client: &Client, ready: bool) -> LlmState {
    let states = client.subscribe::<LlmState>().unwrap();
    let mut found = None;
    assert!(wait_until(WAIT, || {
        while let Ok(Some(state)) = states.try_recv() {
            if state.ready == ready {
                found = Some(state);
            }
        }
        found.is_some()
    }));
    found.unwrap()
}

#[test]
fn the_model_of_the_device_is_on_the_bus() {
    let world = World::new("llmbus", POLICY, &["system.llm", "system.agentd"]);
    let socket = world.subdir("llm").join("llm.sock");
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    model_service(&socket, seen.clone());
    let args = ["--socket", socket.to_str().unwrap()];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-llm-bus"), "system.llm", &args);
    let helper = world.client("system.agentd");
    // Without the settings service the schema's default counts: the largest small model.
    let state = state_of(&helper, true);
    assert_eq!(
        (state.model.as_str(), state.class),
        ("tiny", ModelClass::Small)
    );
    let ask = Complete {
        system: "rules".into(),
        prompt: "hello".into(),
        max_tokens: 16,
    };
    let answer = call(&helper, &ask).unwrap();
    assert!(answer.ok);
    assert_eq!(answer.text, "HELLO");
    assert_eq!(seen.lock().unwrap().as_deref(), Some("tiny"));
}

#[test]
fn without_the_model_service_there_is_no_model() {
    let world = World::new("llmbus-none", POLICY, &["system.llm", "system.agentd"]);
    let socket = world.subdir("llm").join("llm.sock");
    let args = ["--socket", socket.to_str().unwrap()];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-llm-bus"), "system.llm", &args);
    let helper = world.client("system.agentd");
    assert_eq!(state_of(&helper, false), LlmState::default());
    let ask = Complete {
        system: "s".into(),
        prompt: "p".into(),
        max_tokens: 8,
    };
    assert!(!call(&helper, &ask).unwrap().ok);
}

#[test]
fn the_model_service_runs_while_the_person_has_the_assistant_switched_on() {
    use std::sync::{Arc, Mutex};
    use ultar_bus::messages::init::{ControlReply, ServiceState, Switch};
    use ultar_bus::messages::settings::{Changed, Get, GetReply, SettingValue};
    let ids = [
        "system.llm",
        "system.agentd",
        "system.settingsd",
        "system.init",
    ];
    let world = World::new("llmbus-switch", POLICY, &ids);
    world.serve("system.settingsd", "settings", |request| {
        let asked = request.decode::<Get>().map(|g| g.key).unwrap_or_default();
        let value = match asked.as_str() {
            "assistant.enabled" => Some(SettingValue::Flag(true)),
            "assistant.model" => Some(SettingValue::Text("small".into())),
            other => panic!("unexpected setting {other}"),
        };
        let _ = request.reply(&GetReply { value });
    });
    let switched = Arc::new(Mutex::new(Vec::new()));
    let seen = switched.clone();
    world.serve("system.init", "init", move |request| {
        if let Ok(switch) = request.decode::<Switch>() {
            seen.lock().unwrap().push((switch.service, switch.on));
        }
        let state = ServiceState::Running;
        let _ = request.reply(&ControlReply { state });
    });
    let socket = world.subdir("llm").join("llm.sock");
    model_service(&socket, std::sync::Arc::new(std::sync::Mutex::new(None)));
    let args = ["--socket", socket.to_str().unwrap()];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-llm-bus"), "system.llm", &args);
    let is = |wanted: &[(&str, bool)]| {
        let got = switched.lock().unwrap().clone();
        got.iter()
            .map(|(s, on)| (s.as_str(), *on))
            .eq(wanted.iter().copied())
    };
    // at start it reads the setting: on
    assert!(wait_until(WAIT, || is(&[("llm", true)])));
    // the person switches the assistant off, then on again; another key is not its business
    let settings = world.client("system.settingsd");
    let say = |key: &str, on: bool| {
        let changed = Changed {
            key: key.into(),
            value: SettingValue::Flag(on),
        };
        settings.publish(&changed).unwrap();
    };
    say("assistant.wake_word", false);
    say("assistant.enabled", false);
    assert!(wait_until(WAIT, || is(&[("llm", true), ("llm", false)])));
    say("assistant.enabled", true);
    assert!(wait_until(WAIT, || is(&[
        ("llm", true),
        ("llm", false),
        ("llm", true)
    ])));
}

/// The settings service of the test: the assistant is on, `assistant.model` is `size`.
fn serve_model_setting(world: &World, size: &str) {
    use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
    let size = size.to_owned();
    world.serve("system.settingsd", "settings", move |request| {
        let key = request.decode::<Get>().map(|g| g.key).unwrap_or_default();
        let value = match key.as_str() {
            "assistant.enabled" => Some(SettingValue::Flag(true)),
            "assistant.model" => Some(SettingValue::Text(size.clone())),
            other => panic!("unexpected setting {other}"),
        };
        let _ = request.reply(&GetReply { value });
    });
}

#[test]
fn the_model_size_the_person_chose_answers_and_is_reported() {
    use std::sync::{Arc, Mutex};
    use ultar_bus::messages::settings::{Changed, SettingValue};
    let ids = ["system.llm", "system.agentd", "system.settingsd"];
    let world = World::new("llmbus-model", POLICY, &ids);
    serve_model_setting(&world, "medium");
    let socket = world.subdir("llm").join("llm.sock");
    let seen = Arc::new(Mutex::new(None));
    model_service(&socket, seen.clone());
    let args = ["--socket", socket.to_str().unwrap()];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-llm-bus"), "system.llm", &args);
    let helper = world.client("system.agentd");
    let states = helper.subscribe::<LlmState>().unwrap();
    let wait_model = |model: &str, class: ModelClass| {
        assert!(
            wait_until(WAIT, || {
                while let Ok(Some(s)) = states.try_recv() {
                    if s.ready && s.model == model && s.class == class {
                        return true;
                    }
                }
                false
            }),
            "{model} ({class:?})"
        );
    };
    // At start the setting is read: the medium model answers and is reported.
    wait_model("qwen-4b", ModelClass::Medium);
    let ask = Complete {
        system: "rules".into(),
        prompt: "hello".into(),
        max_tokens: 16,
    };
    assert!(call(&helper, &ask).unwrap().ok);
    assert_eq!(seen.lock().unwrap().as_deref(), Some("qwen-4b"));
    // The person chooses large at runtime: the state and the next answer follow.
    let settings = world.client("system.settingsd");
    let say = |word: &str| {
        let changed = Changed {
            key: "assistant.model".into(),
            value: SettingValue::Text(word.into()),
        };
        settings.publish(&changed).unwrap();
    };
    say("large");
    wait_model("big", ModelClass::Large);
    assert!(call(&helper, &ask).unwrap().ok);
    assert_eq!(seen.lock().unwrap().as_deref(), Some("big"));
    // A value of the wrong type changes nothing; the next valid choice still works.
    let bad = Changed {
        key: "assistant.model".into(),
        value: SettingValue::Flag(true),
    };
    settings.publish(&bad).unwrap();
    say("small");
    wait_model("tiny", ModelClass::Small);
    assert!(call(&helper, &ask).unwrap().ok);
    assert_eq!(seen.lock().unwrap().as_deref(), Some("tiny"));
}

#[test]
fn the_model_place_is_passed_on_only_when_checked() {
    use ultar_bus::messages::settings::{Changed, Get, GetReply, SettingValue};
    let ids = ["system.llm", "system.settingsd"];
    let world = World::new("llmbus-place", POLICY, &ids);
    world.serve("system.settingsd", "settings", |request| {
        let key = request.decode::<Get>().map(|g| g.key).unwrap_or_default();
        let value = match key.as_str() {
            "assistant.enabled" => SettingValue::Flag(false),
            "assistant.model" => SettingValue::Text("small".into()),
            "assistant.model_place" => SettingValue::Text("/data/ultar/models/mine".into()),
            other => panic!("unexpected setting {other}"),
        };
        let _ = request.reply(&GetReply { value: Some(value) });
    });
    let socket = world.subdir("llm").join("llm.sock");
    let place = world.subdir("llmbus").join("model-place");
    let args = [
        "--socket",
        socket.to_str().unwrap(),
        "--place-file",
        place.to_str().unwrap(),
    ];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-llm-bus"), "system.llm", &args);
    let reads = |want: &str| {
        wait_until(WAIT, || {
            std::fs::read_to_string(&place).is_ok_and(|text| text == want)
        })
    };
    // At start the setting is read and passed on.
    assert!(reads("/data/ultar/models/mine"));
    let settings = world.client("system.settingsd");
    let say = |text: &str| {
        let changed = Changed {
            key: "assistant.model_place".into(),
            value: SettingValue::Text(text.into()),
        };
        settings.publish(&changed).unwrap();
    };
    // A stick at runtime; then a path that leads out of the roots empties the place.
    say("/run/ultar/media/stick/models");
    assert!(reads("/run/ultar/media/stick/models"));
    say("/data/ultar/models/../../etc");
    assert!(reads(""));
}

/// OFFEN-PLAN 5.1b: `llm.complete_stream` answers with the whole text, and meanwhile the words
/// arrive in order as `llm.piece` under the caller's number; a stream that breaks in the middle
/// is no answer.
#[test]
fn an_answer_arrives_piece_by_piece_and_whole() {
    let world = World::new("llmbus-stream", POLICY, &["system.llm", "system.agentd"]);
    let socket = world.subdir("llm").join("llm.sock");
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    model_service(&socket, seen);
    let args = ["--socket", socket.to_str().unwrap()];
    let _daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-llm-bus"), "system.llm", &args);
    let helper = world.client("system.agentd");
    state_of(&helper, true);
    let pieces = helper.subscribe::<Piece>().unwrap();
    let ask = CompleteStream {
        system: "rules".into(),
        prompt: "مرحبا hello".into(),
        max_tokens: 16,
        stream: 42,
    };
    let answer = call(&helper, &ask).unwrap();
    assert!(answer.ok);
    assert_eq!(answer.text, "مرحبا HELLO");
    let mut got = Vec::new();
    while let Ok(piece) = pieces.recv_timeout(Duration::from_millis(500)) {
        got.push(piece);
    }
    assert!(!got.is_empty());
    assert!(got.iter().all(|p| p.stream == 42));
    let order: Vec<u32> = got.iter().map(|p| p.seq).collect();
    assert_eq!(
        order,
        (0..u32::try_from(got.len()).unwrap()).collect::<Vec<_>>()
    );
    let joined: String = got.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(joined, answer.text);
    // broken in the middle: no answer, even though some words came
    let broken = CompleteStream {
        prompt: "fail now".into(),
        stream: 43,
        ..ask
    };
    let answer = call(&helper, &broken).unwrap();
    assert!(!answer.ok && answer.text.is_empty());
}
