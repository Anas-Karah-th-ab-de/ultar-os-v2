//! OFFEN-PLAN 11.24 (a): the first question right after the model was switched on is answered.
//! The time the model takes to load and to read what it is asked does not count as time for
//! thinking, but it has its own end.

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

/// A model service that reads what it is asked for `reads`, writes one word, and is at the next one
/// for `thinks`; every 100 ms it says that it is at it (as the real one does every 500 ms).
fn reading_service(socket: &Path, reads: Duration, thinks: Duration) {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            std::thread::spawn(move || {
                let mut stream = stream.unwrap();
                let mut buffer = [0u8; 4096];
                let n = stream.read(&mut buffer).unwrap();
                if !String::from_utf8_lossy(&buffer[..n]).contains("/chat/") {
                    return;
                }
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n";
                let _ = stream.write_all(head.as_bytes());
                for (time, word) in [(reads, "Dam"), (thinks, "ascus")] {
                    let begun = Instant::now();
                    while begun.elapsed() < time {
                        std::thread::sleep(Duration::from_millis(100));
                        let _ = stream.write_all(b": \n\n");
                    }
                    let delta = format!(r#"{{"choices":[{{"delta":{{"content":"{word}"}}}}]}}"#);
                    let _ = write!(stream, "data: {delta}\n\n");
                }
                let _ = stream.write_all(b"data: [DONE]\n\n");
            });
        }
    });
}

#[test]
fn reading_what_it_is_asked_is_no_time_for_thinking() {
    let (short, long) = (Duration::from_millis(300), Duration::from_secs(3));
    let think = || Until::within(Duration::from_secs(1));
    let read_long = socket("reads");
    reading_service(&read_long, long, short);
    assert_eq!(ask(&read_long, think()).as_deref(), Ok("Damascus"));
    // once it writes, its time runs, whatever it says
    let think_long = socket("thinks");
    reading_service(&think_long, short, long);
    assert_eq!(ask(&think_long, think()), Err(Trouble::Slow));
    // and reading has an end as well
    let never = socket("reads-on");
    reading_service(&never, Duration::from_secs(20), short);
    let begun = Instant::now();
    let until = think().loading_at_most(Duration::from_secs(2));
    assert_eq!(ask(&never, until), Err(Trouble::Slow));
    assert!(begun.elapsed() < Duration::from_secs(8));
}
