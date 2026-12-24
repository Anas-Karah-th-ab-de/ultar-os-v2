//! The real `ultar-llm-cloud` between a test bus and a stand-in for a provider: nothing
//! leaves the device without the person's key, a refused key is not stored, the model is
//! one the provider offers, and a key never follows to another server. With the account's
//! bought helper key the answer comes through the account server with a short-lived ticket of
//! the account service, never with a provider's key.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::account_service::{
    AccountFeatures, HelperTicket, HelperTicketReply, PaidFeature,
};
use ultar_bus::messages::llm::Trouble;
use ultar_bus::messages::llm_cloud::{
    ClearKey, CloudComplete, CloudState, Configure, Limits, Refusal, Saved, SetKey, SetLimits,
};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.llmcloud"
register = ["llmcloud"]
publish = ["llmcloud.state"]
subscribe = ["account.features"]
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
publish = ["account.features"]
"#;

type Seen = Arc<Mutex<Vec<String>>>;

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(30));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

fn whole_request(stream: &mut impl Read) -> String {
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

fn answer(request: &str) -> (&'static str, &'static str) {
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
fn provider(seen: &Seen) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    serve(listener, seen);
    address
}

/// The stand-in of [`provider`] on a socket already bound.
fn serve(listener: TcpListener, seen: &Seen) {
    serve_with(listener, seen, answer);
}

/// The account server's helper path: answers only the ticket `t-good`.
fn helper_answer(request: &str) -> (&'static str, &'static str) {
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
fn serve_with(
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

fn state(client: &Client, wanted: impl Fn(&CloudState) -> bool) -> CloudState {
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

fn ask() -> CloudComplete {
    CloudComplete {
        system: "rules".into(),
        prompt: "hello".into(),
        max_tokens: 64,
    }
}

fn set(key: &str) -> SetKey {
    SetKey { key: key.into() }
}

fn refused(refusal: Refusal) -> Saved {
    Saved { ok: false, refusal }
}

struct Bench {
    _world: World,
    _daemon: ultar_svckit::testkit::Daemon,
    helper: Client,
    settings: Client,
    claude: Seen,
}

fn bench(tag: &str) -> Bench {
    let claude = Seen::default();
    let endpoint = provider(&claude);
    bench_at(tag, &endpoint, claude)
}

/// The real service in `world`, with Claude at `endpoint`.
fn start_service(world: &World, endpoint: &str) -> ultar_svckit::testkit::Daemon {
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
fn bench_at(tag: &str, endpoint: &str, claude: Seen) -> Bench {
    let ids = ["system.llmcloud", "system.agentd", "app.settings"];
    let world = World::new(tag, POLICY, &ids);
    let daemon = start_service(&world, endpoint);
    let (helper, settings) = (world.client("system.agentd"), world.client("app.settings"));
    Bench {
        _world: world,
        _daemon: daemon,
        helper,
        settings,
        claude,
    }
}

#[test]
fn nothing_leaves_the_device_without_a_key_the_provider_accepts() {
    let b = bench("llmcloud");
    let first = state(&b.helper, |s| !s.configured);
    let ids: Vec<&str> = first.providers.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        (first.provider.as_str(), ids),
        ("claude", vec!["claude", "compatible"])
    );
    assert!(!call(&b.helper, &ask()).unwrap().ok);
    assert!(b.claude.lock().unwrap().is_empty(), "no key: no request");

    // the helper cannot set a key; the Settings app can, and cannot think with it
    assert!(call(&b.helper, &set("sk-good")).is_err());
    assert!(call(&b.settings, &ask()).is_err());
    assert_eq!(
        call(&b.settings, &set("not a key")).unwrap(),
        refused(Refusal::Invalid)
    );
    // a key the provider refuses is not stored
    assert_eq!(
        call(&b.settings, &set("sk-bad")).unwrap(),
        refused(Refusal::KeyRefused)
    );
    assert!(!call(&b.helper, &ask()).unwrap().ok);
    assert_eq!(
        b.claude.lock().unwrap().len(),
        1,
        "only the check of the refused key"
    );

    assert_eq!(
        call(&b.settings, &set("sk-good")).unwrap(),
        Saved::default_ok()
    );
    let ready = state(&b.helper, |s| s.configured && s.verified);
    // the small model the provider offers, not a name built into this service
    assert_eq!(ready.model, "claude-haiku-5-5");
    assert_eq!(ready.models.len(), 2);
    let said = call(&b.helper, &ask()).unwrap();
    assert_eq!((said.ok, said.text.as_str()), (true, "from messages"));
    let request = b.claude.lock().unwrap().last().unwrap().clone();
    assert!(request.starts_with("POST /v1/messages "), "{request}");
    assert!(request
        .to_lowercase()
        .contains("anthropic-version: 2026-10-21"));
    let body = request.split("\r\n\r\n").nth(1).unwrap();
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["model"], "claude-haiku-5-5");
    assert_eq!(
        (&body["system"], &body["max_tokens"]),
        (&"rules".into(), &64.into())
    );
    assert_eq!(body["messages"][0]["content"], "hello");
    forgotten_key_sends_nothing(&b);
}

/// After "forget the key" no request leaves the device.
fn forgotten_key_sends_nothing(b: &Bench) {
    assert_eq!(
        call(&b.settings, &ClearKey {}).unwrap(),
        Saved::default_ok()
    );
    state(&b.helper, |s| !s.configured);
    let before = b.claude.lock().unwrap().len();
    assert!(!call(&b.helper, &ask()).unwrap().ok);
    assert_eq!(b.claude.lock().unwrap().len(), before);
}

fn choose(provider: &str, endpoint: &str, model: &str) -> Configure {
    Configure {
        provider: provider.into(),
        endpoint: endpoint.into(),
        model: model.into(),
    }
}

#[test]
fn the_person_chooses_model_and_provider_and_a_key_never_follows_to_another_server() {
    let b = bench("llmcloud-choice");
    assert_eq!(
        call(&b.settings, &set("sk-good")).unwrap(),
        Saved::default_ok()
    );
    state(&b.helper, |s| s.verified);
    // another model of the same provider: the key stays
    let big = choose("claude", "", "claude-opus-5-5");
    assert_eq!(call(&b.settings, &big).unwrap(), Saved::default_ok());
    let chosen = state(&b.helper, |s| s.model == "claude-opus-5-5");
    assert!(chosen.configured);
    assert!(call(&b.helper, &ask()).unwrap().ok);
    let request = b.claude.lock().unwrap().last().unwrap().clone();
    assert!(
        request.contains("\"model\":\"claude-opus-5-5\""),
        "{request}"
    );

    // what is no provider, or an address a key must not go to, is refused
    let invalid = refused(Refusal::Invalid);
    assert_eq!(
        call(&b.settings, &choose("nobody", "", "")).unwrap(),
        invalid
    );
    let plain = choose("compatible", "http://example.org", "");
    assert_eq!(call(&b.settings, &plain).unwrap(), invalid);
    assert!(state(&b.helper, |s| s.provider == "claude").configured);

    // a server of the person's own choice: the key entered for Claude does not go there
    let other = Seen::default();
    let address = provider(&other);
    let own = choose("compatible", &address, "");
    assert_eq!(call(&b.settings, &own).unwrap(), Saved::default_ok());
    let moved = state(&b.helper, |s| s.provider == "compatible");
    assert!(!moved.configured && moved.models.is_empty());
    assert_eq!(moved.endpoint, address);
    assert!(!call(&b.helper, &ask()).unwrap().ok);
    assert!(
        other.lock().unwrap().is_empty(),
        "nothing was sent to the new server"
    );

    assert_eq!(
        call(&b.settings, &set("sk-good")).unwrap(),
        Saved::default_ok()
    );
    state(&b.helper, |s| s.configured && s.verified);
    let said = call(&b.helper, &ask()).unwrap();
    assert_eq!((said.ok, said.text.as_str()), (true, "from chat"));
    let request = other.lock().unwrap().last().unwrap().clone();
    assert!(
        request.starts_with("POST /v1/chat/completions "),
        "{request}"
    );
}

/// Without a network (the provider cannot be reached): the key is kept and shown as "not
/// checked", no model list comes, and a request of the helper ends without an answer –
/// the helper then answers with its smallest help (`ultar-agentd` `tests/process.rs`).
/// Once the network is back, the first answer has the key checked again.
#[test]
fn without_a_network_the_key_is_kept_unchecked_and_nothing_is_answered() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let gone = format!("http://127.0.0.1:{port}");
    let claude = Seen::default();
    let b = bench_at("llmcloud-offline", &gone, claude.clone());
    assert_eq!(
        call(&b.settings, &set("sk-good")).unwrap(),
        Saved::default_ok(),
        "kept although nobody could check it"
    );
    let kept = state(&b.helper, |s| s.configured);
    assert!(!kept.verified, "shown as not checked");
    assert!(kept.models.is_empty());
    let said = call(&b.helper, &ask()).unwrap();
    assert!(
        !said.ok && said.text.is_empty(),
        "no answer without a network"
    );
    // what never reached the provider is not counted
    assert_eq!(state(&b.helper, |_| true).usage.day_requests, 0);
    // a key that is not even one is refused offline as well
    assert_eq!(
        call(&b.settings, &set("two words")).unwrap(),
        refused(Refusal::Invalid)
    );

    // the network is back: the provider answers at the same address
    serve(TcpListener::bind(("127.0.0.1", port)).unwrap(), &claude);
    let said = call(&b.helper, &ask()).unwrap();
    assert!(said.ok, "answered once the provider can be reached");
    let checked = state(&b.helper, |s| s.verified);
    assert!(checked.configured);
    assert!(
        checked.models.iter().any(|m| m.id == "claude-opus-5-5"),
        "checked again: the models of the key are known now"
    );
}

fn limit(day_requests: u32, month_tokens: u64) -> SetLimits {
    let limits = Limits {
        day_requests,
        month_tokens,
    };
    SetLimits { limits }
}

/// Every request with the person's key is counted with the tokens the provider states; at a
/// limit nothing leaves the device any more, also after the service started again (5.8).
#[test]
fn requests_are_counted_and_stop_at_the_limits_the_person_set() {
    let b = bench("llmcloud-limits");
    let done = Saved::default_ok();
    assert_eq!(call(&b.settings, &set("sk-good")).unwrap(), done);
    assert!(
        call(&b.helper, &limit(0, 0)).is_err(),
        "the helper cannot raise its own limit"
    );
    assert_eq!(call(&b.settings, &limit(2, 0)).unwrap(), done);
    for _ in 0..2 {
        assert!(call(&b.helper, &ask()).unwrap().ok);
    }
    let used = state(&b.helper, |s| s.usage.month_output_tokens == 6).usage;
    assert_eq!((used.day_requests, used.month_requests), (2, 2));
    assert_eq!(used.month_input_tokens, 24);

    let sent = b.claude.lock().unwrap().len();
    let said = call(&b.helper, &ask()).unwrap();
    assert_eq!((said.ok, said.trouble), (false, Trouble::Limit));
    assert_eq!(b.claude.lock().unwrap().len(), sent, "nothing was sent");

    // the tokens of the month have a limit of their own (30 read and written so far)
    assert_eq!(call(&b.settings, &limit(0, 30)).unwrap(), done);
    assert_eq!(call(&b.helper, &ask()).unwrap().trouble, Trouble::Limit);
    assert_eq!(call(&b.settings, &limit(0, 31)).unwrap(), done);
    assert!(call(&b.helper, &ask()).unwrap().ok);
    // another model of the same provider changes neither limits nor counters
    let big = choose("claude", "", "claude-opus-5-5");
    assert_eq!(call(&b.settings, &big).unwrap(), done);
    let kept = state(&b.helper, |s| s.model == "claude-opus-5-5");
    assert_eq!(kept.limits.month_tokens, 31);
    assert_eq!(kept.usage.month_requests, 3);

    // a new process of the service knows what was used
    let Bench {
        _world: world,
        _daemon: daemon,
        helper,
        ..
    } = b;
    drop(daemon);
    let endpoint = provider(&Seen::default());
    let _again = start_service(&world, &endpoint);
    assert!(wait_until(WAIT, || {
        call(&helper, &ask()).is_ok_and(|c| c.trouble == Trouble::Limit)
    }));
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn helper_until(until: u64) -> AccountFeatures {
    AccountFeatures {
        features: vec![PaidFeature {
            feature: "helper".into(),
            until,
        }],
    }
}

/// The account service as a stand-in: every ticket it gave is counted; the first one is refused
/// by the server (ended), the next ones run.
fn account_service(world: &World, server: String) -> Arc<AtomicUsize> {
    let tickets = Arc::new(AtomicUsize::new(0));
    let given = tickets.clone();
    world.serve("system.accountd", "account", move |request| {
        if request.method() != HelperTicket::METHOD {
            let _ = request.fail(ErrorCode::UnknownMethod);
            return;
        }
        let n = given.fetch_add(1, Ordering::SeqCst);
        let server = server.clone();
        let _ = request.respond(move |_: HelperTicket| {
            Ok::<_, ErrorCode>(HelperTicketReply {
                ok: true,
                server,
                ticket: if n == 0 { "t-old" } else { "t-good" }.into(),
                until: unix_now() + 3600,
            })
        });
    });
    tickets
}

/// What the account server got: only the helper path with the ticket `t-good`, never a
/// provider's key, the request as asked.
fn sent_as_asked(sent: &[String]) {
    assert_eq!(sent.len(), 2);
    let last = sent[1].to_lowercase();
    assert!(last.starts_with("post /v1/helper/complete "), "{last}");
    assert!(last.contains("authorization: bearer t-good"));
    assert!(sent.iter().all(|r| !r.to_lowercase().contains("x-api-key")));
    let body = sent[1].split("\r\n\r\n").nth(1).unwrap();
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(
        (&body["system"], &body["prompt"], &body["max_tokens"]),
        (&"rules".into(), &"hello".into(), &64.into())
    );
}

/// Once the answers stop, no request reaches the account server any more.
fn nothing_leaves(agent: &Client, account: &Seen) {
    assert!(wait_until(WAIT, || !call(agent, &ask()).unwrap().ok));
    let sent = account.lock().unwrap().len();
    assert!(!call(agent, &ask()).unwrap().ok);
    assert_eq!(account.lock().unwrap().len(), sent);
}

#[test]
fn the_bought_helper_key_answers_through_the_account_server_with_a_ticket_only() {
    let claude = Seen::default();
    let endpoint = provider(&claude);
    let ids = [
        "system.llmcloud",
        "system.agentd",
        "app.settings",
        "system.accountd",
    ];
    let world = World::new("llmcloud-helper", POLICY, &ids);
    let account = Seen::default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    serve_with(listener, &account, helper_answer);
    let tickets = account_service(&world, server);
    let accountd = world.client("system.accountd");
    let _daemon = start_service(&world, &endpoint);
    let agent = world.client("system.agentd");

    // not bought: nothing leaves the device (no key of the person either)
    assert!(!call(&agent, &ask()).unwrap().ok);
    assert_eq!(tickets.load(Ordering::SeqCst), 0, "no ticket asked for");

    let until = unix_now() + 3600;
    accountd.publish(&helper_until(until)).unwrap();
    // the helper learns it from the cloud model's state, not from the account
    assert_eq!(state(&agent, |s| s.helper_until > 0).helper_until, until);
    let mut said = None;
    assert!(wait_until(WAIT, || {
        said = call(&agent, &ask()).ok().filter(|c| c.ok);
        said.is_some()
    }));
    assert_eq!(said.unwrap().text, "from the helper");
    assert_eq!(
        tickets.load(Ordering::SeqCst),
        2,
        "a refused ticket is replaced once"
    );
    sent_as_asked(&account.lock().unwrap());
    // the ticket is kept while it lasts
    assert!(call(&agent, &ask()).unwrap().ok);
    assert_eq!(
        (
            tickets.load(Ordering::SeqCst),
            account.lock().unwrap().len()
        ),
        (2, 3)
    );

    // counted apart from the person's own key
    let used = state(&agent, |s| s.usage.month_helper_requests == 2).usage;
    assert_eq!(used.month_requests, 0);

    // the function ended: nothing leaves the device any more
    accountd.publish(&helper_until(unix_now() - 1)).unwrap();
    nothing_leaves(&agent, &account);
    assert!(
        claude.lock().unwrap().is_empty(),
        "the person's provider is not asked"
    );
}
