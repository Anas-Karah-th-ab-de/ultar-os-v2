//! OFFEN-PLAN 11.24 (a): the first question right after the model was switched on is answered.
//! The time the model takes to load does not count as time for thinking, but it has its own end.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::llm::Trouble;
use ultar_llm_bus::backend::{Asked, Backend, Until};

/// A model service that says `engine` for `load` after the question came, then answers.
fn model_service(socket: &Path, engine: &'static str, load: Duration) {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            std::thread::spawn(move || answer(stream.unwrap(), engine, load));
        }
    });
}

fn answer(mut stream: UnixStream, engine: &str, load: Duration) {
    let mut buffer = [0u8; 4096];
    let n = stream.read(&mut buffer).unwrap();
    let head = String::from_utf8_lossy(&buffer[..n]).into_owned();
    let body = if head.contains("/health") {
        format!(r#"{{"status":"ok","engine":"{engine}","model":null}}"#)
    } else {
        std::thread::sleep(load);
        r#"{"choices":[{"message":{"content":"Damascus"}}]}"#.to_owned()
    };
    let length = body.len();
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n{body}"
    );
}

fn socket(tag: &str) -> PathBuf {
    let name = format!("ultar-llm-bus-{tag}-{}.sock", std::process::id());
    let path = std::env::temp_dir().join(name);
    let _ = std::fs::remove_file(&path);
    path
}

fn ask(socket: &Path, until: Until) -> Result<String, Trouble> {
    let asked = Asked {
        system: "rules",
        prompt: "capital of Syria?",
        max_tokens: 16,
    };
    let answer = Backend::new(socket).complete(None, &asked, until, &mut |_| {});
    let _ = std::fs::remove_file(socket);
    answer
}

#[test]
fn a_question_while_the_model_loads_waits_for_it() {
    let socket = socket("loads");
    model_service(&socket, "loading", Duration::from_secs(3));
    let until = Until::within(Duration::from_secs(1));
    assert_eq!(ask(&socket, until).as_deref(), Ok("Damascus"));
}

#[test]
fn a_loaded_model_that_does_not_answer_is_slow_after_the_time_for_thinking() {
    let socket = socket("busy");
    model_service(&socket, "busy", Duration::from_secs(6));
    let begun = Instant::now();
    let until = Until::within(Duration::from_secs(1));
    assert_eq!(ask(&socket, until), Err(Trouble::Slow));
    assert!(begun.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_model_that_never_finishes_loading_ends_the_wait() {
    let socket = socket("never");
    model_service(&socket, "loading", Duration::from_secs(20));
    let begun = Instant::now();
    let until = Until::within(Duration::from_secs(1)).loading_at_most(Duration::from_secs(2));
    assert_eq!(ask(&socket, until), Err(Trouble::Slow));
    assert!(begun.elapsed() < Duration::from_secs(8));
}
