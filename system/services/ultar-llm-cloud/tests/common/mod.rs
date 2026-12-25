//! The bench of the real `ultar-llm-cloud`: a bus, and stand-ins for the provider and the account
//! server at `127.0.0.1` that write down what reached them.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::llm_cloud::{
    CloudComplete, CloudState, Configure, Refusal, Saved, SetKey,
};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, World, WAIT};

pub const POLICY: &str = r#"
[[rule]]
identity = "system.llmcloud"
register = ["llmcloud"]
publish = ["llmcloud.state"]
subscribe = ["account.features", "session.state", "account.removed"]
call = ["account.helper_ticket"]

[[rule]]
identity = "system.agentd"
call = ["llmcloud.complete"]
subscribe = ["llmcloud.state"]

[[rule]]
identity = "app.settings"
call = ["llmcloud.set_key", "llmcloud.clear_key", "llmcloud.configure", "llmcloud.set_limits"]
subscribe = ["llmcloud.state"]

[[rule]]
identity = "system.accountd"
register = ["account"]
publish = ["account.features", "account.removed"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

pub type Seen = Arc<Mutex<Vec<String>>>;

pub fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(30));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

pub fn whole_request(stream: &mut impl Read) -> String {
    let mut got = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let text = String::from_utf8_lossy(&got).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let head = head.to_lowercase();
            let length = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "));
            if body.len() >= length.and_then(|n| n.parse().ok()).unwrap_or(0) {
                return text;
            }
        }
        match stream.read(&mut buffer) {
            Ok(n) if n > 0 => got.extend_from_slice(&buffer[..n]),
            _ => return String::from_utf8_lossy(&got).into_owned(),
        }
    }
}

pub fn answer(request: &str) -> (&'static str, &'static str) {
    if !request
        .to_lowercase()
        .contains("authorization: bearer sk-good")
    {
        return (
            "401 Unauthorized",
            r#"{"type":"error","error":{"type":"authentication_error"}}"#,
        );
    }
    let path = request.split_whitespace().nth(1).unwrap_or("");
    let body = if path.starts_with("/v1/models") {
        r#"{"data":[{"type":"model","id":"claude-opus-5-5","display_name":"Claude Opus 5.5"},
            {"type":"model","id":"claude-haiku-5-5","display_name":"Claude Haiku 5.5"}],"has_more":false}"#
    } else if path == "/v1/messages" {
        r#"{"type":"message","content":[{"type":"text","text":"from messages"}],
            "usage":{"input_tokens":12,"output_tokens":3}}"#
    } else {
        r#"{"choices":[{"message":{"role":"assistant","content":"from chat"}}]}"#
    };
    ("200 OK", body)
}

/// A provider that accepts the key `sk-good` and writes down every request it got.
pub fn provider(seen: &Seen) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    serve(listener, seen);
    address
}

/// The stand-in of [`provider`] on a socket already bound.
pub fn serve(listener: TcpListener, seen: &Seen) {
    serve_with(listener, seen, answer);
}

/// The account server's helper path: answers only the ticket `t-good`.
pub fn helper_answer(request: &str) -> (&'static str, &'static str) {
    let path = request.split_whitespace().nth(1).unwrap_or("");
    if path != "/v1/helper/complete" {
        return ("404 Not Found", r#"{"error":"not_found"}"#);
    }
    if !request
        .to_lowercase()
        .contains("authorization: bearer t-good")
    {
        return ("401 Unauthorized", r#"{"error":"auth_required"}"#);
    }
    ("200 OK", r#"{"text":"from the helper"}"#)
}

/// A stand-in at `127.0.0.1` answering with `answer`, writing down every request it got.
pub fn serve_with(
    listener: TcpListener,
    seen: &Seen,
    answer: fn(&str) -> (&'static str, &'static str),
) {
    let seen = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let request = whole_request(&mut stream);
            let (status, body) = answer(&request);
            seen.lock().unwrap().push(request);
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
}

pub fn state(client: &Client, wanted: impl Fn(&CloudState) -> bool) -> CloudState {
    let states = client.subscribe::<CloudState>().unwrap();
    let mut found = None;
    assert!(wait_until(WAIT, || {
        while let Ok(Some(state)) = states.try_recv() {
            if wanted(&state) {
                found = Some(state);
            }
        }
        found.is_some()
    }));
    found.unwrap()
}

pub fn ask() -> CloudComplete {
    CloudComplete {
        system: "rules".into(),
        prompt: "hello".into(),
        max_tokens: 64,
    }
}

pub fn set(key: &str) -> SetKey {
    SetKey { key: key.into() }
}

pub fn refused(refusal: Refusal) -> Saved {
    Saved { ok: false, refusal }
}

pub struct Bench {
    pub world: World,
    pub _daemon: ultar_svckit::testkit::Daemon,
    pub helper: Client,
    pub settings: Client,
    pub claude: Seen,
}

pub fn bench(tag: &str) -> Bench {
    let claude = Seen::default();
    let endpoint = provider(&claude);
    bench_at(tag, &endpoint, claude)
}

/// The real service in `world`, with Claude at `endpoint`.
pub fn start_service(world: &World, endpoint: &str) -> ultar_svckit::testkit::Daemon {
    let (dir, seal) = (world.subdir("state"), world.subdir("seal"));
    let args = [
        ["--state", dir.to_str().unwrap()],
        ["--seal", seal.to_str().unwrap()],
        ["--claude-endpoint", endpoint],
    ];
    let program = env!("CARGO_BIN_EXE_ultar-llm-cloud");
    world.spawn(program, "system.llmcloud", &args.concat())
}

/// The service with Claude at `endpoint` (`claude`: what the stand-in there saw).
pub fn bench_at(tag: &str, endpoint: &str, claude: Seen) -> Bench {
    let ids = ["system.llmcloud", "system.agentd", "app.settings"];
    let world = World::new(tag, POLICY, &ids);
    let daemon = start_service(&world, endpoint);
    let (helper, settings) = (world.client("system.agentd"), world.client("app.settings"));
    Bench {
        world,
        _daemon: daemon,
        helper,
        settings,
        claude,
    }
}

pub fn choose(provider: &str, endpoint: &str, model: &str) -> Configure {
    Configure {
        provider: provider.into(),
        endpoint: endpoint.into(),
        model: model.into(),
    }
}
