//! What one client may run at the same time and how fast it is served, and the operator's view
//! (OFFEN-PLAN 7.9). The clients are told apart by the header of the trusted proxy, as behind
//! Caddy.

mod common;
use common::{pattern, request, TestServer};
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use ultraos_server::status::{self, Problem};

const KIB: u64 = 1024;

fn release(s: &TestServer, len: usize) -> String {
    let meta = json!({
        "channel": "stable", "version": "1.0", "arch": "x86_64", "edition": "desktop",
        "roothash": "ab".repeat(32), "sig": "c2ln",
    });
    let id = s.publish_release(meta, &pattern(len));
    format!("/v1/update/file/{id}")
}

/// Asks for `path` as `client` and reads only the head of the answer: status line and headers.
fn begin(s: &TestServer, path: &str, client: &str, more: &str) -> (String, BufReader<TcpStream>) {
    let mut stream = TcpStream::connect(s.addr).unwrap();
    let ask = format!("GET {path} HTTP/1.1\r\nHost: t\r\nX-Forwarded-For: {client}\r\n{more}\r\n");
    stream.write_all(ask.as_bytes()).unwrap();
    let mut answer = BufReader::new(stream);
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        assert!(answer.read_line(&mut head).unwrap() > 0, "{head}");
    }
    (head, answer)
}

fn until(what: &str, mut is: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !is() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn one_client_runs_so_many_downloads_and_not_one_more() {
    let s = TestServer::start_with(|c| {
        c.load.transfers_per_client = 2;
        c.load.rate_per_client = 64 * KIB;
    });
    let path = release(&s, 1024 * 1024);
    let first = begin(&s, &path, "192.0.2.1", "");
    let second = begin(&s, &path, "192.0.2.1", "Range: bytes=5-\r\n");
    assert!(first.0.starts_with("HTTP/1.1 200"), "{}", first.0);
    assert!(second.0.starts_with("HTTP/1.1 206"), "{}", second.0);
    assert_eq!(s.state.load.running(), (2, 0));

    let as_one = [("x-forwarded-for", "192.0.2.1")];
    let refused = s.get_with(&path, &as_one);
    assert_eq!(refused.status, 429);
    assert_eq!(refused.error_code(), "rate_limited");
    assert_eq!(refused.header("retry-after"), Some("10"));
    // everything else still works for it, and another client is not touched
    assert_eq!(s.get_with("/v1/store/catalog", &as_one).status, 200);
    let other = begin(&s, &path, "192.0.2.2", "");
    assert!(other.0.starts_with("HTTP/1.1 200"));

    drop(first);
    until("the place of the first download", || {
        s.state.load.running().0 == 2
    });
    let again = begin(&s, &path, "192.0.2.1", "");
    assert!(again.0.starts_with("HTTP/1.1 200"), "{}", again.0);
}

#[test]
fn one_client_holds_so_many_sockets_and_not_one_more() {
    let s = TestServer::start_with(|c| c.load.sockets_per_client = 2);
    let upgrade = "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
                   Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
    let open = |path: &str, client: &str| begin(&s, path, client, upgrade);
    let calls = open("/v1/signal", "2001:db8::1");
    let relay = open("/v1/verbund/relais", "2001:db8::2");
    assert!(calls.0.starts_with("HTTP/1.1 101"), "{}", calls.0);
    assert!(relay.0.starts_with("HTTP/1.1 101"), "{}", relay.0);
    assert_eq!(s.state.load.running(), (0, 2));
    for path in ["/v1/signal", "/v1/verbund/relais"] {
        let (head, _) = open(path, "2001:db8::3");
        assert!(head.starts_with("HTTP/1.1 429"), "same /64: {head}");
    }
    let (head, _) = open("/v1/signal", "2001:db8:0:1::1");
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    drop((calls, relay));
    let sockets = || s.state.load.running().1;
    until("the places of the sockets", || sockets() <= 1);
}

struct Server {
    child: Child,
    addr: String,
    dir: tempfile::TempDir,
    status: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    /// The real binary with `settings`, and a port for its status.
    fn start(settings: &[(&str, &str)]) -> Server {
        let dir = tempfile::tempdir().unwrap();
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let status = free.local_addr().unwrap().to_string();
        drop(free);
        let mut child = command(dir.path(), &status)
            .env("ULTRAOS_SECRET", "cd".repeat(32))
            .env("ULTRAOS_BIND", "127.0.0.1:0")
            .envs(settings.iter().copied())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
        let addr = loop {
            let line = lines.next().expect("server ended").unwrap();
            if let Some((_, addr)) = line.split_once("addr=") {
                break addr.trim().trim_matches('"').to_owned();
            }
        };
        std::thread::spawn(move || for _ in lines {});
        Server {
            child,
            addr,
            dir,
            status,
        }
    }

    /// `ultraos-server admin …` on the same machine: exit code and output.
    fn admin(&self, words: &[&str]) -> (Option<i32>, String) {
        let done = command(self.dir.path(), &self.status)
            .arg("admin")
            .args(words)
            .output()
            .unwrap();
        let text = [done.stdout, done.stderr].concat();
        (
            done.status.code(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    }
}

fn command(dir: &std::path::Path, status: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ultraos-server"));
    command
        .env("ULTRAOS_DB", dir.join("db.sqlite"))
        .env("ULTRAOS_FILES", dir.join("files"))
        .env("ULTRAOS_STATUS_BIND", status)
        .env("LC_ALL", "en_US.UTF-8");
    command
}

#[test]
fn a_download_is_no_faster_than_the_bound_and_arrives_whole() {
    let s = Server::start(&[("ULTRAOS_RATE_PER_CLIENT", "2048K")]);
    let content = pattern(8 * 1024 * 1024);
    let meta = json!({
        "channel": "stable", "version": "1.0", "roothash": "ab".repeat(32), "sig": "c2ln",
    });
    let (image, about) = (s.dir.path().join("image"), s.dir.path().join("about.json"));
    std::fs::write(&image, &content).unwrap();
    std::fs::write(&about, meta.to_string()).unwrap();
    let paths = [&about, &image].map(|p| p.to_str().unwrap().to_owned());
    let (code, said) = s.admin(&["publish-release", &paths[0], &paths[1]]);
    assert_eq!(code, Some(0), "{said}");

    // two halves at the same time share the one bound: 8 MiB, 2 at once, then 2 a second
    let url = format!("http://{}/v1/update/file/1", s.addr);
    let begun = Instant::now();
    let half = content.len() / 2;
    let ranges = [format!("bytes=0-{}", half - 1), format!("bytes={half}-")];
    let halves = ranges.map(|range| {
        let url = url.clone();
        std::thread::spawn(move || request("GET", &url, &[("range", &range)], None).body)
    });
    let got = halves.map(|t| t.join().unwrap()).concat();
    let took = begun.elapsed();
    assert!(got == content, "{} bytes", got.len());
    assert!(took >= Duration::from_millis(2900), "too fast: {took:?}");
    assert!(took < Duration::from_secs(20), "too slow: {took:?}");
}

#[test]
fn the_operator_sees_the_running_server_and_a_stopped_one() {
    let mut s = Server::start(&[]);
    for _ in 0..3 {
        let url = format!("http://{}/v1/store/catalog", s.addr);
        assert_eq!(request("GET", &url, &[], None).status, 200);
    }
    let (code, said) = s.admin(&["status"]);
    for line in ["  answers=3\n", "  failed=0\n", "  connections_most=4096\n"] {
        assert!(said.contains(line), "{line:?} in {said}");
    }
    // whether the disk of the test machine is full is not the test's business
    let fine = said.starts_with("The server runs; nothing needs attention.");
    let full = said.contains("Little room is left on the disk.");
    assert_eq!((fine, code), (!full, Some(i32::from(full))), "{said}");

    // the status is not served to the outside
    let url = format!("http://{}/", s.addr);
    assert_eq!(request("GET", &url, &[], None).status, 404);

    s.child.kill().unwrap();
    s.child.wait().unwrap();
    let (code, said) = s.admin(&["status"]);
    assert_eq!(code, Some(1));
    assert!(said.starts_with("The server does not answer: "), "{said}");
}

#[test]
fn many_failed_answers_need_attention() {
    let s = TestServer::start();
    let path = release(&s, 100);
    let failing = || {
        let problems = status::report(&s.state).problems;
        problems.contains(&Problem::Failing)
    };
    for file in std::fs::read_dir(s.dir.path().join("files")).unwrap() {
        std::fs::write(file.unwrap().path(), b"damaged").unwrap();
    }
    for _ in 0..4 {
        assert_eq!(s.get(&path).status, 500);
    }
    assert!(!failing());
    assert_eq!(s.get(&path).status, 500);
    assert!(failing());
    s.clock.advance_millis(6 * 60 * 1000);
    assert!(!failing(), "it was six minutes ago");
    let mut rest = Vec::new();
    let (_, mut answer) = begin(&s, "/v1/health", "192.0.2.1", "Connection: close\r\n");
    answer.read_to_end(&mut rest).unwrap();
    assert_eq!(rest, b"ok");
}
