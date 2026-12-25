//! Talking to the model service: three requests over its Unix socket (HTTP/1.1 with JSON,
//! the service's own interface). Why there is no answer is told apart ([`Trouble`], OFFEN-PLAN
//! 5.1e): the service names it, or its connection ended, or the time is over.

pub use crate::until::Until;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::llm::{LlmState, ModelClass, Trouble, MAX_ANSWER};

/// Models up to this size count as small (about 2 billion parameters, 4-bit).
pub const SMALL_BYTES: u64 = 1_700_000_000;
/// Models up to this size count as medium (about 8 billion parameters, 4-bit).
pub const MEDIUM_BYTES: u64 = 5_800_000_000;
const LOOK_TIME: Duration = Duration::from_secs(3);
const LONGEST_REPLY: u64 = 4 * 1024 * 1024;

/// The class of a model file of `bytes`.
pub fn class_of(bytes: u64) -> ModelClass {
    if bytes <= SMALL_BYTES {
        ModelClass::Small
    } else if bytes <= MEDIUM_BYTES {
        ModelClass::Medium
    } else {
        ModelClass::Large
    }
}

/// The largest installed model of class `want` (`None`: none of that class is installed).
pub fn pick_class(models: &[(String, u64)], want: ModelClass) -> Option<&(String, u64)> {
    models
        .iter()
        .filter(|(_, bytes)| class_of(*bytes) == want)
        .max_by_key(|(_, bytes)| *bytes)
}

/// The models of a `/v1/models` reply: id and size in bytes.
fn model_list(reply: &Value) -> Vec<(String, u64)> {
    reply["data"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|m| {
                    let id = m["id"].as_str()?.to_owned();
                    Some((id, m["meta"]["bytes"].as_u64().unwrap_or(0)))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The models of a `/v1/models` reply that see pictures (a projector lies next to them):
/// the largest first.
fn seeing_models(reply: &Value) -> Vec<String> {
    let mut list: Vec<(String, u64)> = reply["data"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter(|m| m["meta"]["vision"].as_bool() == Some(true))
                .filter_map(|m| {
                    let id = m["id"].as_str()?.to_owned();
                    Some((id, m["meta"]["bytes"].as_u64().unwrap_or(0)))
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by_key(|m| std::cmp::Reverse(m.1));
    list.into_iter().map(|(id, _)| id).collect()
}

/// The request body for a question about one JPEG to `model`.
pub fn see_body(model: &str, system: &str, prompt: &str, jpeg: &[u8], max_tokens: u32) -> Value {
    use base64::Engine as _;
    let picture = base64::engine::general_purpose::STANDARD.encode(jpeg);
    json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": [
                {"type": "text", "text": prompt},
                {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{picture}")}},
            ]},
        ],
        "max_tokens": max_tokens,
        "stream": false,
    })
}

/// What one line of the model service's event stream (`stream: true`) says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamLine {
    /// The next words of the answer.
    Words(String),
    /// The answer is complete (`data: [DONE]`).
    End,
    /// The model service failed in the middle of the answer.
    Failed(Trouble),
    /// Nothing for the answer (an empty line, the role, the finish reason, the usage).
    Nothing,
}

/// Reads one line of an event stream in the OpenAI form (`data: {…}`).
pub fn stream_line(line: &str) -> StreamLine {
    let Some(data) = line.trim_end().strip_prefix("data:") else {
        return StreamLine::Nothing;
    };
    let data = data.trim();
    if data == "[DONE]" {
        return StreamLine::End;
    }
    let Ok(value) = serde_json::from_str::<Value>(data) else {
        return StreamLine::Failed(Trouble::Other);
    };
    if !value["error"].is_null() {
        return StreamLine::Failed(reason_of(&value));
    }
    match value["choices"][0]["delta"]["content"].as_str() {
        Some(words) if !words.is_empty() => StreamLine::Words(words.to_owned()),
        _ => StreamLine::Nothing,
    }
}

/// `text` cut to at most `max` bytes at a character boundary.
fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The reply of the model service, read line by line or to its end; every read ends when the
/// time is over or the caller stopped the answer.
struct Reply {
    reader: BufReader<std::io::Take<UnixStream>>,
    until: Until,
}

impl Reply {
    /// The next line without its end; `Gone` when the model service closed the connection
    /// (it ended, or it crashed).
    fn line(&mut self) -> Result<String, Trouble> {
        let mut line = Vec::new();
        loop {
            let wait = self.until.next()?;
            let _ = self.reader.get_ref().get_ref().set_read_timeout(Some(wait));
            match self.reader.read_until(b'\n', &mut line) {
                Ok(_) if line.ends_with(b"\n") => {
                    return Ok(String::from_utf8_lossy(&line).trim_end().to_owned())
                }
                Ok(_) => return Err(Trouble::Gone),
                // nothing yet: what came of the line stays in `line`
                Err(e) if waits(&e) => {}
                Err(_) => return Err(Trouble::Gone),
            }
        }
    }

    /// Everything to the end of the reply.
    fn rest(&mut self) -> Result<Vec<u8>, Trouble> {
        let mut all = Vec::new();
        let mut some = [0u8; 8192];
        loop {
            let wait = self.until.next()?;
            let _ = self.reader.get_ref().get_ref().set_read_timeout(Some(wait));
            match self.reader.read(&mut some) {
                Ok(0) => return Ok(all),
                Ok(n) => all.extend_from_slice(&some[..n]),
                Err(e) if waits(&e) => {}
                Err(_) => return Err(Trouble::Gone),
            }
        }
    }

    /// Waits for the first byte of the reply; while `loading` says the model still loads, the
    /// time for thinking does not run.
    fn begun(&mut self, loading: &dyn Fn() -> bool) -> Result<(), Trouble> {
        let mut looked = Instant::now();
        loop {
            let wait = self.until.next()?;
            let _ = self.reader.get_ref().get_ref().set_read_timeout(Some(wait));
            match self.reader.fill_buf() {
                Ok(_) => return Ok(()),
                Err(e) if waits(&e) => {}
                Err(_) => return Err(Trouble::Gone),
            }
            if looked.elapsed() >= self.until.look_every() {
                if loading() {
                    self.until.still_loading();
                }
                looked = Instant::now();
            }
        }
    }

    /// Status and whether an event stream follows; the reader then stands at the body.
    fn head(&mut self) -> Result<(u16, bool), Trouble> {
        let status = self.line()?;
        let status = status.split_whitespace().nth(1);
        let status = status.and_then(|s| s.parse().ok()).ok_or(Trouble::Other)?;
        let mut events = false;
        loop {
            let line = self.line()?.to_ascii_lowercase();
            if line.is_empty() {
                return Ok((status, events));
            }
            events |= line.starts_with("content-type:") && line.contains("text/event-stream");
        }
    }

    /// The body as JSON; for a refusal its reason.
    fn json(&mut self, status: u16) -> Result<Value, Trouble> {
        let body = self.rest()?;
        let value: Option<Value> = serde_json::from_slice(&body).ok();
        match (status, value) {
            (200, Some(value)) => Ok(value),
            // cut off in the middle
            (200, None) => Err(Trouble::Gone),
            (_, value) => Err(value.map_or(Trouble::Other, |v| reason_of(&v))),
        }
    }
}

fn waits(error: &std::io::Error) -> bool {
    use std::io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
    matches!(error.kind(), Interrupted | TimedOut | WouldBlock)
}

/// The reason an error of the model service names (`error.reason`).
fn reason_of(reply: &Value) -> Trouble {
    let word = reply["error"]["reason"].as_str().unwrap_or_default();
    Trouble::of_word(word)
}

/// The words of a whole (not streamed) answer; empty when there are none.
fn content_of(reply: &Value) -> &str {
    let text = reply["choices"][0]["message"]["content"].as_str();
    text.unwrap_or_default()
}

/// Reads the events of an answer until `[DONE]`; `words` gets each piece. An answer that
/// failed or ended without `[DONE]` is none.
fn read_events(reply: &mut Reply, words: &mut dyn FnMut(&str)) -> Result<String, Trouble> {
    let mut text = String::new();
    loop {
        match stream_line(&reply.line()?) {
            StreamLine::Words(w) => {
                let w = cut(&w, MAX_ANSWER - text.len());
                if !w.is_empty() {
                    text.push_str(w);
                    words(w);
                }
            }
            StreamLine::End if text.is_empty() => return Err(Trouble::Other),
            StreamLine::End => return Ok(text),
            StreamLine::Failed(trouble) => return Err(trouble),
            StreamLine::Nothing => {}
        }
    }
}

/// What a model is asked.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// What the model is and may do.
    pub system: &'a str,
    /// What it is asked.
    pub prompt: &'a str,
    /// Longest answer in tokens.
    pub max_tokens: u32,
}

/// The model service behind its socket.
#[derive(Clone, Debug)]
pub struct Backend {
    socket: PathBuf,
}

impl Backend {
    /// The model service at `socket`.
    pub fn new(socket: &Path) -> Self {
        Self {
            socket: socket.to_owned(),
        }
    }

    /// Sends one request; the reply is read by the caller.
    fn send(&self, method: &str, path: &str, body: &str, until: Until) -> Result<Reply, Trouble> {
        let gone = |_| Trouble::Gone;
        let mut stream = UnixStream::connect(&self.socket).map_err(gone)?;
        stream.set_write_timeout(Some(LOOK_TIME)).map_err(gone)?;
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: llm\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).map_err(gone)?;
        stream.write_all(body.as_bytes()).map_err(gone)?;
        let reader = BufReader::new(stream.take(LONGEST_REPLY));
        Ok(Reply { reader, until })
    }

    /// The model service is loading a model right now.
    fn loading(&self) -> bool {
        let health = self.get("/health");
        health.is_some_and(|h| h["engine"].as_str() == Some("loading"))
    }

    /// Whether the model service answers at all (it was just switched on).
    pub fn answers(&self) -> bool {
        self.get("/health").is_some()
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        body: &str,
        until: Until,
    ) -> Result<Value, Trouble> {
        let mut reply = self.send(method, path, body, until)?;
        let (status, _) = reply.head()?;
        reply.json(status)
    }

    fn get(&self, path: &str) -> Option<Value> {
        self.request("GET", path, "", Until::within(LOOK_TIME)).ok()
    }

    /// What the model service can do now: ready when it answers and a model is installed;
    /// the class is that of the model in use, or of the largest installed one.
    pub fn state(&self) -> LlmState {
        self.state_with(None)
    }

    /// Like [`Backend::state`], but the largest installed model of the wanted class counts
    /// (`assistant.model`); when none of that class is installed, the model in use or the
    /// largest installed one counts, as without a choice.
    pub fn state_with(&self, want: Option<ModelClass>) -> LlmState {
        let health = self.get("/health");
        let models = self.get("/v1/models");
        let (Some(health), Some(models)) = (health, models) else {
            return LlmState::default();
        };
        let list = model_list(&models);
        let loaded = health["model"].as_str().unwrap_or("");
        let chosen = want
            .and_then(|c| pick_class(&list, c).cloned())
            .or_else(|| {
                list.iter()
                    .find(|(id, _)| !loaded.is_empty() && id == loaded)
                    .cloned()
            })
            .or_else(|| list.iter().max_by_key(|(_, bytes)| *bytes).cloned());
        match chosen {
            Some((id, bytes)) => LlmState {
                ready: true,
                model: id.chars().take(96).collect(),
                class: class_of(bytes),
            },
            None => LlmState::default(),
        }
    }

    /// Lets the model answer; the largest installed model of the wanted class answers
    /// (`assistant.model`), and when none of that class is installed, the model service picks its
    /// own. The model service sends its answer as it writes it (`stream: true`) – so an answer the
    /// caller stopped is no longer computed – and `words` gets each piece as it comes (never more
    /// than [`MAX_ANSWER`] bytes in all). The whole answer is returned at the end, or why there is
    /// none: the model service refused or failed, the time ran out, or the caller stopped it.
    pub fn complete(
        &self,
        want: Option<ModelClass>,
        ask: &Asked<'_>,
        until: Until,
        words: &mut dyn FnMut(&str),
    ) -> Result<String, Trouble> {
        let model = want.and_then(|c| pick_class(&self.models(), c).map(|(id, _)| id.clone()));
        let mut body = json!({
            "messages": [
                {"role": "system", "content": ask.system},
                {"role": "user", "content": ask.prompt},
            ],
            "max_tokens": ask.max_tokens,
            "stream": true,
        });
        if let Some(m) = model {
            body["model"] = json!(m);
        }
        if wants_json(ask.system) {
            // a decision in a fixed form (which tool, which argument): the likeliest answer,
            // not a sampled one – the same request gives the same step
            body["response_format"] = json!({"type": "json_object"});
            body["temperature"] = json!(0);
        }
        // `llama-server` in place of the system's model service reads this (that one switches
        // thinking off for JSON by itself)
        body["chat_template_kwargs"] = json!({"enable_thinking": false});
        let path = "/v1/chat/completions";
        let mut reply = self.send("POST", path, &body.to_string(), until)?;
        reply.begun(&|| self.loading())?;
        let (status, events) = reply.head()?;
        if status == 200 && events {
            return read_events(&mut reply, words);
        }
        // a refusal comes as JSON before anything was written; a model service that sends no
        // streams answers with the whole text
        let whole = reply.json(status)?;
        let text = cut(content_of(&whole), MAX_ANSWER);
        if text.is_empty() {
            return Err(Trouble::Other);
        }
        words(text);
        Ok(text.to_owned())
    }

    /// Lets an installed model that sees pictures answer about `jpeg`; `None` when there is
    /// no such model or it did not answer (the caller works with the picture's text alone).
    pub fn see(
        &self,
        system: &str,
        prompt: &str,
        jpeg: &[u8],
        max_tokens: u32,
        until: Until,
    ) -> Result<String, Trouble> {
        let list = self.get("/v1/models").ok_or(Trouble::Gone)?;
        let model = seeing_models(&list).into_iter().next();
        let model = model.ok_or(Trouble::Missing)?;
        let body = see_body(&model, system, prompt, jpeg, max_tokens);
        let path = "/v1/chat/completions";
        let mut reply = self.send("POST", path, &body.to_string(), until)?;
        reply.begun(&|| self.loading())?;
        let (status, _) = reply.head()?;
        let reply = reply.json(status)?;
        let text = cut(content_of(&reply), MAX_ANSWER);
        (!text.is_empty())
            .then(|| text.to_owned())
            .ok_or(Trouble::Other)
    }

    /// The installed models: id and size in bytes (empty when the service does not answer).
    pub fn models(&self) -> Vec<(String, u64)> {
        self.get("/v1/models")
            .map(|reply| model_list(&reply))
            .unwrap_or_default()
    }
}

/// Do the caller's rules demand one JSON object as the answer (the helper's do)? Then the model
/// service is asked for exactly that: it answers under its JSON grammar, and a model that thinks
/// before it answers skips that phase – found with a 35B model that spent the whole answer on
/// thinking and never reached the object.
pub fn wants_json(system: &str) -> bool {
    system.contains("one JSON object")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_of_an_event_stream_are_read_as_words_end_or_failure() {
        let words =
            r#"data: {"choices":[{"index":0,"delta":{"content":"مرحبا"},"finish_reason":null}]}"#;
        assert_eq!(stream_line(words), StreamLine::Words("مرحبا".into()));
        let role = r#"data: {"choices":[{"index":0,"delta":{"role":"assistant","content":""}}]}"#;
        assert_eq!(stream_line(role), StreamLine::Nothing);
        let usage = r#"data: {"choices":[],"usage":{"total_tokens":3}}"#;
        assert_eq!(stream_line(usage), StreamLine::Nothing);
        assert_eq!(stream_line("data: [DONE]\n"), StreamLine::End);
        assert_eq!(stream_line("\n"), StreamLine::Nothing);
        assert_eq!(stream_line(": keep-alive"), StreamLine::Nothing);
        let failed = r#"data: {"error":{"message":"no room","code":500,"reason":"memory"}}"#;
        assert_eq!(stream_line(failed), StreamLine::Failed(Trouble::Memory));
        let broken = StreamLine::Failed(Trouble::Other);
        assert_eq!(stream_line("data: {broken"), broken);
        assert_eq!(cut("مرحبا", 3), "م");
    }

    #[test]
    fn rules_that_demand_one_json_object_ask_the_model_service_for_it() {
        assert!(wants_json(
            "Answer with exactly one JSON object and nothing else: {\"say\":\"text\"}"
        ));
        assert!(!wants_json("Summarise the text in two sentences."));
    }

    #[test]
    fn model_sizes_become_classes() {
        assert_eq!(class_of(400_000_000), ModelClass::Small);
        assert_eq!(class_of(1_100_000_000), ModelClass::Small);
        assert_eq!(class_of(2_500_000_000), ModelClass::Medium);
        assert_eq!(class_of(5_000_000_000), ModelClass::Medium);
        assert_eq!(class_of(20_000_000_000), ModelClass::Large);
    }

    #[test]
    fn the_largest_model_of_the_wanted_class_is_picked() {
        let models = vec![
            ("tiny".to_owned(), 400_000_000),
            ("small-2".to_owned(), 1_500_000_000),
            ("qwen-4b".to_owned(), 2_500_000_000),
            ("big".to_owned(), 20_000_000_000),
        ];
        assert_eq!(
            pick_class(&models, ModelClass::Small).map(|(id, _)| id.as_str()),
            Some("small-2")
        );
        assert_eq!(
            pick_class(&models, ModelClass::Medium).map(|(id, _)| id.as_str()),
            Some("qwen-4b")
        );
        assert_eq!(
            pick_class(&models, ModelClass::Large).map(|(id, _)| id.as_str()),
            Some("big")
        );
        assert_eq!(pick_class(&models[..1], ModelClass::Large), None);
        assert_eq!(pick_class(&[], ModelClass::Small), None);
    }

    #[test]
    fn a_missing_model_service_means_no_model() {
        let nowhere = Backend::new(Path::new("/nonexistent/llm.sock"));
        assert_eq!(nowhere.state(), LlmState::default());
        let until = Until::within(LOOK_TIME);
        let ask = Asked {
            system: "s",
            prompt: "p",
            max_tokens: 8,
        };
        let answer = nowhere.complete(None, &ask, until.clone(), &mut |_| {});
        assert_eq!(answer, Err(Trouble::Gone));
        let seen = nowhere.see("s", "p", &[0xff, 0xd8, 0xff], 8, until);
        assert_eq!(seen, Err(Trouble::Gone));
    }

    #[test]
    fn only_models_with_a_projector_see_and_the_largest_comes_first() {
        let reply = json!({"data": [
            {"id": "text", "meta": {"bytes": 9_000, "vision": false}},
            {"id": "small-vl", "meta": {"bytes": 2_000, "vision": true}},
            {"id": "large-vl", "meta": {"bytes": 5_000, "vision": true}},
            {"id": "old"},
        ]});
        assert_eq!(seeing_models(&reply), vec!["large-vl", "small-vl"]);
        assert!(seeing_models(&json!({"data": [{"id": "text"}]})).is_empty());
    }

    #[test]
    fn the_picture_goes_as_a_data_address_never_as_a_path() {
        let body = see_body("vl", "rules", "what?", &[0xff, 0xd8, 0xff], 64);
        let url = body["messages"][1]["content"][1]["image_url"]["url"]
            .as_str()
            .unwrap();
        assert_eq!(url, "data:image/jpeg;base64,/9j/");
        assert_eq!(body["model"], "vl");
        assert_eq!(body["messages"][1]["content"][0]["text"], "what?");
    }
}
