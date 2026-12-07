//! Checks the helper against a real model: the same rules, the same reading of answers and the
//! same session as the service, with a model behind an OpenAI-style HTTP address (the model
//! service of this system, or `llama-server`) and tools that only note what they were asked.
//!
//! `cargo run --release --example modelltest -- 127.0.0.1:8090 [name] [json]`
//!
//! Per request: did the model keep the answer form (otherwise the session falls back to the
//! smallest help), did it pick the expected tool with the expected argument, how long it took.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use ultar_agentd::model::{Thinker, MAX_TOKENS};
use ultar_agentd::session;
use ultar_agentd::tools::{Call, Limits, Outcome, Toolbox};
use ultar_bus::messages::agent::{Brain, StepOutcome};

/// A model behind `POST /v1/chat/completions`; keeps every raw answer.
struct Http {
    addr: String,
    /// Ask for a JSON object, as the model bridge of the system does.
    json: bool,
    raw: RefCell<Vec<String>>,
}

fn body_of(reply: &str) -> Option<String> {
    let (head, body) = reply.split_once("\r\n\r\n")?;
    if !head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        return Some(body.to_owned());
    }
    let mut out = String::new();
    let mut rest = body;
    while let Some((size, tail)) = rest.split_once("\r\n") {
        let n = usize::from_str_radix(size.trim(), 16).ok()?;
        if n == 0 {
            break;
        }
        out.push_str(tail.get(..n)?);
        rest = tail.get(n + 2..)?;
    }
    Some(out)
}

impl Thinker for Http {
    fn think(&self, system: &str, prompt: &str) -> Option<String> {
        let mut ask = serde_json::json!({
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": prompt}],
            "max_tokens": MAX_TOKENS, "temperature": 0, "stream": false,
        });
        if self.json {
            ask["response_format"] = serde_json::json!({"type": "json_object"});
        }
        let ask = ask.to_string();
        let mut s = TcpStream::connect(&self.addr).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(110))).ok()?;
        let head = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.addr,
            ask.len()
        );
        s.write_all(head.as_bytes()).ok()?;
        s.write_all(ask.as_bytes()).ok()?;
        let mut reply = Vec::new();
        s.read_to_end(&mut reply).ok()?;
        let v: serde_json::Value =
            serde_json::from_str(&body_of(&String::from_utf8_lossy(&reply))?).ok()?;
        let text = v["choices"][0]["message"]["content"].as_str()?.to_owned();
        self.raw.borrow_mut().push(text.clone());
        Some(text)
    }
}

/// Tools that note the call and answer what a device would.
#[derive(Default)]
struct Notes(RefCell<Vec<Call>>);

impl Toolbox for Notes {
    fn run(&self, call: &Call) -> Outcome {
        self.0.borrow_mut().push(call.clone());
        let told = match call.tool.as_str() {
            "battery" => "82 percent, charging",
            "storage" => "device 41 percent full, 120 GB free",
            "notifications" => "1: message from Sami; 2: update ready",
            "list_apps" => "settings, files, browser, camera, notes",
            "network_status" => "wifi on, network Home; bluetooth off; airplane off",
            "sound_status" => "volume 55, not muted, output speakers",
            "help" => "open Settings, Devices, Pair a device and scan the code shown there",
            _ => "ok",
        };
        (StepOutcome::Done, told.to_owned())
    }

    /// The model test has no log service; it only notes calls.
    fn audit(&self, _: &ultar_agentd::audit::Entry) -> bool {
        true
    }
}

/// The requests (Arabic, English, German), one per line: request, expected first tool (empty:
/// a plain answer), expected argument value (empty: any).
const CASES: &str = include_str!("modelltest-cases.tsv");

fn main() {
    let mut args = std::env::args().skip(1);
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:8090".to_owned());
    let name = args.next().unwrap_or_else(|| "model".to_owned());
    let json = args.next().as_deref() == Some("json");
    let (mut form, mut right, mut total_ms) = (0, 0, 0u128);
    let cases: Vec<Vec<&str>> = CASES
        .lines()
        .map(|l| l.split('\t').collect())
        .filter(|c: &Vec<&str>| c.len() == 3)
        .collect();
    for case in &cases {
        let (request, tool, arg) = (&case[0], &case[1], &case[2]);
        let model = Http {
            addr: addr.clone(),
            json,
            raw: RefCell::new(Vec::new()),
        };
        let notes = Notes::default();
        let start = Instant::now();
        let answer = session::answer(request, Brain::Local, &model, &notes, &Limits::default());
        let ms = start.elapsed().as_millis();
        total_ms += ms;
        let kept = answer.brain == Brain::Local;
        let calls = notes.0.borrow();
        let first = calls.first();
        let ok = kept
            && match (tool.is_empty(), first) {
                (true, None) => true,
                (false, Some(c)) => {
                    c.tool == *tool && (arg.is_empty() || c.args.values().any(|v| v == arg))
                }
                _ => false,
            };
        form += usize::from(kept);
        right += usize::from(ok);
        let used: Vec<String> = calls
            .iter()
            .map(|c| format!("{}{:?}", c.tool, c.args.values().collect::<Vec<_>>()))
            .collect();
        println!(
            "{} | form {} | {} | {ms} ms | {request} | wanted {tool} {arg} | used {}",
            if ok { "ok  " } else { "FAIL" },
            if kept { "kept" } else { "LOST" },
            answer.text.key,
            used.join(" ")
        );
        if !ok {
            for raw in model.raw.borrow().iter() {
                println!("       raw: {}", raw.replace('\n', " "));
            }
        }
    }
    let n = cases.len();
    println!(
        "MODELLTEST {name}: form kept {form}/{n}, right {right}/{n}, mean {} ms",
        total_ms / n as u128
    );
}
