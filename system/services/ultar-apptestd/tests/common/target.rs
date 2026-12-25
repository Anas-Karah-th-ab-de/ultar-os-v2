//! The practice target of the test mode (OFFEN-PLAN 5.16, "Übungsziel"): a small web server on
//! this computer that does wrong on purpose what the tool has to find – and, as [`Kind::Good`],
//! one that does nothing wrong. It never answers with anything real: every key in it is made up.

#![allow(dead_code)] // each program that takes it in uses a part of it

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How the target behaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Everything the tool looks for.
    Weak,
    /// Nothing of it.
    Good,
    /// Greets with these bytes, as another service.
    Greets(&'static [u8]),
    /// Redirects to this address.
    Leads(String),
    /// Shows this code at the well-known place, and nothing else.
    Shows(String),
    /// Takes connections and never says a word.
    Mute,
}

/// A running target.
pub struct Target {
    /// Where it listens.
    pub addr: SocketAddr,
    /// The first line of every request, in order.
    pub asked: Arc<Mutex<Vec<String>>>,
}

fn answer(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
        body.len()
    )
}

const HTML: &str = "Content-Type: text/html; charset=utf-8\r\n";

/// The answers of [`Kind::Weak`].
fn weak(line: &str, head: &str) -> String {
    let software = "Server: Practice/1.2.3\r\n";
    let foreign = head.lines().find_map(|l| l.strip_prefix("Origin: "));
    match line {
        "TRACE / HTTP/1.1" => answer("200 OK", "Content-Type: message/http\r\n", head),
        "GET / HTTP/1.1" => {
            let origin = foreign.map(|site| {
                format!(
                    "Access-Control-Allow-Origin: {site}\r\n\
                     Access-Control-Allow-Credentials: true\r\n"
                )
            });
            let headers = format!(
                "{HTML}{software}Set-Cookie: session=made-up; Path=/\r\n{}",
                origin.unwrap_or_default()
            );
            let body = "<title>Shop</title><form><input type=\"password\"></form>";
            answer("200 OK", &headers, body)
        }
        "GET /.git/HEAD HTTP/1.1" => answer("200 OK", "", "ref: refs/heads/main\n"),
        "GET /.env HTTP/1.1" => answer("200 OK", "", "DB_PASSWORD=made-up\n"),
        "GET /uploads/ HTTP/1.1" => answer(
            "200 OK",
            HTML,
            "<html><title>Index of /uploads</title></html>",
        ),
        "GET /ultar-test-missing HTTP/1.1" => {
            let body = "Traceback (most recent call last):\n  File \"/srv/shop.py\", line 7";
            answer("500 Internal Server Error", HTML, body)
        }
        // a page for everything, as many applications answer: no file is exposed by it
        _ => answer("200 OK", HTML, "<title>Shop</title>"),
    }
}

/// The answers of [`Kind::Good`].
fn good(line: &str) -> String {
    let headers = format!(
        "{HTML}Server: practice\r\nContent-Security-Policy: default-src 'self'; frame-ancestors \
         'none'\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Set-Cookie: session=made-up; Secure; HttpOnly; SameSite=Lax\r\n"
    );
    match line {
        "GET / HTTP/1.1" => answer("200 OK", &headers, "<title>Shop</title>"),
        l if l.starts_with("GET ") => answer("404 Not Found", &headers, "nothing here"),
        _ => answer("405 Method Not Allowed", &headers, ""),
    }
}

/// The head of the request on `way`, as far as it comes.
fn head(way: &mut impl Read) -> String {
    let (mut got, mut into) = (Vec::new(), [0u8; 4096]);
    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
        match way.read(&mut into) {
            Ok(n) if n > 0 => got.extend_from_slice(&into[..n]),
            _ => break,
        }
    }
    String::from_utf8_lossy(&got).into_owned()
}

/// Answers one request on `way` as `kind` does.
pub fn speak(way: &mut (impl Read + Write), kind: &Kind, asked: &Mutex<Vec<String>>) {
    let head = head(way);
    let line = head.lines().next().unwrap_or_default().to_owned();
    if line.is_empty() {
        return;
    }
    asked.lock().unwrap().push(line.clone());
    let said = match kind {
        Kind::Weak => weak(&line, &head),
        Kind::Good => good(&line),
        Kind::Leads(to) => answer("302 Found", &format!("Location: {to}\r\n"), ""),
        Kind::Shows(code) if line.starts_with("GET /.well-known/ultar-test.txt ") => answer(
            "200 OK",
            "Content-Type: text/plain\r\n",
            &format!("{code}\n"),
        ),
        Kind::Shows(_) => answer("404 Not Found", "", ""),
        Kind::Greets(_) | Kind::Mute => return,
    };
    let _ = way.write_all(said.as_bytes());
    let _ = way.flush();
}

fn serve(mut stream: TcpStream, kind: &Kind, asked: &Mutex<Vec<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    if let Kind::Greets(greeting) = kind {
        let _ = stream.write_all(greeting);
        let _ = stream.read(&mut [0u8; 64]);
        return;
    }
    if *kind == Kind::Mute {
        // the connection stays, until the other side gives up
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        while stream.read(&mut [0u8; 64]).is_ok_and(|n| n > 0) {}
        return;
    }
    speak(&mut stream, kind, asked);
}

impl Target {
    /// Starts a target at `addr` (port 0: any).
    pub fn start(addr: (IpAddr, u16), kind: Kind) -> Target {
        Self::with(addr, move |stream, asked| serve(stream, &kind, asked))
    }

    /// Starts a target that answers each connection with `serve`.
    pub fn with(
        addr: (IpAddr, u16),
        serve: impl Fn(TcpStream, &Mutex<Vec<String>>) + Send + Sync + 'static,
    ) -> Target {
        let listener = TcpListener::bind(addr).unwrap();
        let addr = listener.local_addr().unwrap();
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let (seen, serve) = (asked.clone(), Arc::new(serve));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (seen, serve) = (seen.clone(), serve.clone());
                std::thread::spawn(move || serve(stream, &seen));
            }
        });
        Target { addr, asked }
    }

    /// Its address as a person writes it.
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// The paths asked for so far.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}
