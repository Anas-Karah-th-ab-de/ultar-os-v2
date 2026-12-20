//! Talking to the model service: three requests over its Unix socket (HTTP/1.1 with JSON,
//! the service's own interface).

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::llm::{LlmState, ModelClass, MAX_ANSWER};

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
    Failed,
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
        return StreamLine::Failed;
    };
    if !value["error"].is_null() {
        return StreamLine::Failed;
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

/// The time left until `until` (`None`: it is over).
fn left(until: std::time::Instant) -> Option<Duration> {
    until.checked_duration_since(std::time::Instant::now())
}

/// Reads the events of an answer until `[DONE]`; `words` gets each piece. `None` when the
/// stream failed, ended without `[DONE]` or the time ran out.
fn read_events(
    reader: &mut BufReader<std::io::Take<UnixStream>>,
    until: std::time::Instant,
    words: &mut dyn FnMut(&str),
) -> Option<String> {
    let mut text = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        reader
            .get_ref()
            .get_ref()
            .set_read_timeout(Some(left(until)?))
            .ok()?;
        // the stream ended without [DONE]: the answer is not whole
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        match stream_line(&line) {
            StreamLine::Words(w) => {
                let w = cut(&w, MAX_ANSWER - text.len());
                if !w.is_empty() {
                    text.push_str(w);
                    words(w);
                }
            }
            StreamLine::End => return (!text.is_empty()).then_some(text),
            StreamLine::Failed => return None,
            StreamLine::Nothing => {}
        }
    }
}

/// The model service behind its socket.
#[derive(Clone, Debug)]
pub struct Backend {
    socket: PathBuf,
}

/// The body of an HTTP reply with status 200; `None` for anything else.
pub fn body_of(reply: &[u8]) -> Option<&[u8]> {
    let end = reply.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&reply[..end]).ok()?;
    let status = head.lines().next()?.split_whitespace().nth(1)?;
    (status == "200").then(|| &reply[end + 4..])
}

impl Backend {
    /// The model service at `socket`.
    pub fn new(socket: &Path) -> Self {
        Self {
            socket: socket.to_owned(),
        }
    }

    fn request(&self, method: &str, path: &str, body: &str, wait: Duration) -> Option<Value> {
        let mut stream = UnixStream::connect(&self.socket).ok()?;
        stream.set_read_timeout(Some(wait)).ok()?;
        stream.set_write_timeout(Some(LOOK_TIME)).ok()?;
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: llm\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).ok()?;
        stream.write_all(body.as_bytes()).ok()?;
        let mut reply = Vec::new();
        stream.take(LONGEST_REPLY).read_to_end(&mut reply).ok()?;
        serde_json::from_slice(body_of(&reply)?).ok()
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
        let health = self.request("GET", "/health", "", LOOK_TIME);
        let models = self.request("GET", "/v1/models", "", LOOK_TIME);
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

    /// Lets the model answer; `None` when it did not.
    pub fn complete(
        &self,
        system: &str,
        prompt: &str,
        max_tokens: u32,
        wait: Duration,
    ) -> Option<String> {
        self.complete_with(None, system, prompt, max_tokens, wait)
    }

    /// Like [`Backend::complete`], but the largest installed model of the wanted class
    /// answers (`assistant.model`); when none of that class is installed, the model service
    /// picks its own.
    pub fn complete_with(
        &self,
        want: Option<ModelClass>,
        system: &str,
        prompt: &str,
        max_tokens: u32,
        wait: Duration,
    ) -> Option<String> {
        let model = want.and_then(|c| pick_class(&self.models(), c).map(|(id, _)| id.clone()));
        let mut body = json!({
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": prompt},
            ],
            "max_tokens": max_tokens,
            "stream": false,
        });
        if let Some(m) = model {
            body["model"] = json!(m);
        }
        if wants_json(system) {
            // a decision in a fixed form (which tool, which argument): the likeliest answer,
            // not a sampled one – the same request gives the same step
            body["response_format"] = json!({"type": "json_object"});
            body["temperature"] = json!(0);
        }
        let reply = self.request("POST", "/v1/chat/completions", &body.to_string(), wait)?;
        let text = reply["choices"][0]["message"]["content"].as_str()?;
        let mut end = text.len().min(MAX_ANSWER);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        (end > 0).then(|| text[..end].to_owned())
    }

    /// Like [`Backend::complete_with`], but the model service sends its answer as it writes it
    /// (`stream: true`); `words` gets each piece as it comes (never more than
    /// [`MAX_ANSWER`] bytes in all). The whole answer is returned at the end; `None` when the
    /// model service did not answer, failed in the middle or the time ran out.
    pub fn complete_stream_with(
        &self,
        want: Option<ModelClass>,
        system: &str,
        prompt: &str,
        max_tokens: u32,
        wait: Duration,
        words: &mut dyn FnMut(&str),
    ) -> Option<String> {
        let model = want.and_then(|c| pick_class(&self.models(), c).map(|(id, _)| id.clone()));
        let mut body = json!({
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": prompt},
            ],
            "max_tokens": max_tokens,
            "stream": true,
        });
        if let Some(m) = model {
            body["model"] = json!(m);
        }
        if wants_json(system) {
            body["response_format"] = json!({"type": "json_object"});
            body["temperature"] = json!(0);
        }
        let until = std::time::Instant::now() + wait;
        let mut reader = self.open_events(&body.to_string(), until)?;
        read_events(&mut reader, until, words)
    }

    /// Sends a streaming request and reads the head: the reader stands at the first event
    /// when the reply is a status 200 with an event stream (`None` otherwise – an error comes
    /// as JSON).
    fn open_events(
        &self,
        body: &str,
        until: std::time::Instant,
    ) -> Option<BufReader<std::io::Take<UnixStream>>> {
        let mut stream = UnixStream::connect(&self.socket).ok()?;
        stream.set_write_timeout(Some(LOOK_TIME)).ok()?;
        let head = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: llm\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).ok()?;
        stream.write_all(body.as_bytes()).ok()?;
        stream.set_read_timeout(Some(left(until)?)).ok()?;
        let mut reader = BufReader::new(stream.take(LONGEST_REPLY));
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        if line.split_whitespace().nth(1) != Some("200") {
            return None;
        }
        let mut events = false;
        loop {
            line.clear();
            if reader.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let lower = line.to_ascii_lowercase();
            events |= lower.starts_with("content-type:") && lower.contains("text/event-stream");
            if line.trim_end().is_empty() {
                return events.then_some(reader);
            }
        }
    }

    /// Lets an installed model that sees pictures answer about `jpeg`; `None` when there is
    /// no such model or it did not answer (the caller works with the picture's text alone).
    pub fn see(
        &self,
        system: &str,
        prompt: &str,
        jpeg: &[u8],
        max_tokens: u32,
        wait: Duration,
    ) -> Option<String> {
        let list = self.request("GET", "/v1/models", "", LOOK_TIME)?;
        let model = seeing_models(&list).into_iter().next()?;
        let body = see_body(&model, system, prompt, jpeg, max_tokens);
        let reply = self.request("POST", "/v1/chat/completions", &body.to_string(), wait)?;
        let text = reply["choices"][0]["message"]["content"].as_str()?;
        let mut end = text.len().min(MAX_ANSWER);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        (end > 0).then(|| text[..end].to_owned())
    }

    /// The installed models: id and size in bytes (empty when the service does not answer).
    pub fn models(&self) -> Vec<(String, u64)> {
        self.request("GET", "/v1/models", "", LOOK_TIME)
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
        let failed = r#"data: {"error":{"message":"out of memory","code":500}}"#;
        assert_eq!(stream_line(failed), StreamLine::Failed);
        assert_eq!(stream_line("data: {broken"), StreamLine::Failed);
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
    fn only_a_good_reply_has_a_body() {
        assert_eq!(
            body_of(b"HTTP/1.1 200 OK\r\nA: b\r\n\r\n{}"),
            Some(&b"{}"[..])
        );
        assert_eq!(body_of(b"HTTP/1.1 503 Busy\r\n\r\n{}"), None);
        assert_eq!(body_of(b"garbage"), None);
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
        assert_eq!(nowhere.complete("s", "p", 8, LOOK_TIME), None);
        assert_eq!(
            nowhere.see("s", "p", &[0xff, 0xd8, 0xff], 8, LOOK_TIME),
            None
        );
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
