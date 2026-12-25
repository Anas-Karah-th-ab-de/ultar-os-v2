//! The little HTTP/1.1 IPP needs (RFC 8010 §4: `POST`, `Content-Type: application/ipp`):
//! one request per connection, the attributes and the document sent chunked as they are
//! read, the answer read with a bound. Only to an address the caller checked; no redirects,
//! no proxies, no cookies. Encrypted ([`Way::Secure`], [`crate::tls`]) nothing is sent before
//! the printer has shown the key it is known by.

use crate::tls::{self, Expect, Key};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// Longest answer head (status line and fields).
const MAX_HEAD: usize = 16 * 1024;
/// Longest answer body (IPP attributes).
pub const MAX_BODY: usize = 1024 * 1024;
/// Piece of the document per chunk.
const PIECE: usize = 64 * 1024;
/// How long connecting may take.
const CONNECT: Duration = Duration::from_secs(5);
/// How long one read or write may wait (a printer that is busy takes data slowly).
const STALL: Duration = Duration::from_secs(120);

/// Why a request failed.
#[derive(Debug)]
pub enum HttpError {
    /// No connection.
    Connect,
    /// The connection broke or timed out while sending or reading.
    Io,
    /// The answer is no HTTP, too large, or not `200`.
    Answer(u16),
    /// The document to send could not be read, or was longer than allowed.
    Document,
    /// No encrypted connection is possible there.
    Tls,
    /// The printer showed this key, not the one it is known by; nothing was sent.
    Key(Key),
}

/// How a request goes to the printer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// As it is (`ipp://`).
    Open,
    /// Encrypted (`ipps://`), to a printer with this key.
    Secure(Expect),
}

/// Where a request goes: the address, the `Host` field and the path.
pub struct To<'a> {
    /// The checked address.
    pub addr: SocketAddr,
    /// `host:port`.
    pub host: &'a str,
    /// The printer's path.
    pub path: &'a str,
}

/// Posts `head` (and then `document`, to its end, at most `max_document` bytes) to `path`
/// at `addr`; `host` is the `Host` field. Returns the answer's body.
pub fn post(
    addr: SocketAddr,
    host: &str,
    path: &str,
    head: &[u8],
    document: Option<&mut dyn Read>,
    max_document: u64,
) -> Result<Vec<u8>, HttpError> {
    let to = To { addr, host, path };
    post_over(Way::Open, &to, head, document, max_document).map(|(body, _)| body)
}

/// The same over `way`: the answer's body and, encrypted, the printer's key.
pub fn post_over(
    way: Way,
    to: &To<'_>,
    head: &[u8],
    document: Option<&mut dyn Read>,
    max_document: u64,
) -> Result<(Vec<u8>, Option<Key>), HttpError> {
    let stream = TcpStream::connect_timeout(&to.addr, CONNECT).map_err(|_| HttpError::Connect)?;
    let _ = stream.set_nodelay(true);
    let patient = |stream: &TcpStream| {
        let _ = stream.set_read_timeout(Some(STALL));
        let _ = stream.set_write_timeout(Some(STALL));
    };
    match way {
        Way::Open => {
            patient(&stream);
            let body = exchange(&mut &stream, to, head, document, max_document)?;
            Ok((body, None))
        }
        Way::Secure(expect) => {
            let host = to.host.rsplit_once(':').map_or(to.host, |(h, _)| h);
            let host = host.trim_matches(['[', ']']);
            let (mut secure, key) = tls::connect(stream, host, expect)?;
            patient(&secure.sock);
            let body = exchange(&mut secure, to, head, document, max_document)?;
            Ok((body, Some(key)))
        }
    }
}

/// One request and its answer over an open connection.
fn exchange<S: Read + Write>(
    stream: &mut S,
    to: &To<'_>,
    head: &[u8],
    document: Option<&mut dyn Read>,
    max_document: u64,
) -> Result<Vec<u8>, HttpError> {
    let To { host, path, .. } = to;
    let mut w = std::io::BufWriter::with_capacity(PIECE + 16, &mut *stream);
    let length = match document {
        None => format!("Content-Length: {}\r\n", head.len()),
        Some(_) => "Transfer-Encoding: chunked\r\n".to_owned(),
    };
    let fields = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/ipp\r\n{length}Connection: close\r\nUser-Agent: Ultar\r\n\r\n"
    );
    let io = |_| HttpError::Io;
    w.write_all(fields.as_bytes()).map_err(io)?;
    match document {
        None => w.write_all(head).map_err(io)?,
        Some(document) => {
            chunk(&mut w, head).map_err(io)?;
            send_document(&mut w, document, max_document)?;
            w.write_all(b"0\r\n\r\n").map_err(io)?;
        }
    }
    w.flush().map_err(io)?;
    drop(w);
    read_answer(&mut BufReader::new(stream))
}

fn chunk(w: &mut impl Write, data: &[u8]) -> std::io::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    write!(w, "{:x}\r\n", data.len())?;
    w.write_all(data)?;
    w.write_all(b"\r\n")
}

fn send_document(w: &mut impl Write, document: &mut dyn Read, max: u64) -> Result<(), HttpError> {
    let mut piece = vec![0u8; PIECE];
    let mut sent = 0u64;
    loop {
        let n = match document.read(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(HttpError::Document),
        };
        sent += n as u64;
        if sent > max {
            return Err(HttpError::Document);
        }
        chunk(w, &piece[..n]).map_err(|_| HttpError::Io)?;
    }
}

/// One line of the head, without its line end.
fn line(r: &mut impl BufRead, budget: &mut usize) -> Result<String, HttpError> {
    let mut raw = Vec::new();
    let n = r
        .by_ref()
        .take(*budget as u64)
        .read_until(b'\n', &mut raw)
        .map_err(|_| HttpError::Io)?;
    *budget = budget.saturating_sub(n);
    if !raw.ends_with(b"\n") {
        return Err(HttpError::Answer(0));
    }
    let text = String::from_utf8(raw).map_err(|_| HttpError::Answer(0))?;
    Ok(text.trim_end_matches(['\r', '\n']).to_owned())
}

/// The status and the fields that matter of one answer head.
fn head(r: &mut impl BufRead, budget: &mut usize) -> Result<(u16, Option<usize>, bool), HttpError> {
    let status_line = line(r, budget)?;
    let mut parts = status_line.split_ascii_whitespace();
    let version = parts.next().unwrap_or_default();
    let status = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|_| version.starts_with("HTTP/1."))
        .ok_or(HttpError::Answer(0))?;
    let (mut length, mut chunked) = (None, false);
    loop {
        let field = line(r, budget)?;
        if field.is_empty() {
            return Ok((status, length, chunked));
        }
        let Some((name, value)) = field.split_once(':') else {
            return Err(HttpError::Answer(status));
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = Some(value.parse().map_err(|_| HttpError::Answer(status))?);
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            chunked = value.to_ascii_lowercase().contains("chunked");
        }
    }
}

fn read_answer(r: &mut impl BufRead) -> Result<Vec<u8>, HttpError> {
    let mut budget = MAX_HEAD;
    let (mut status, mut length, mut chunked) = head(r, &mut budget)?;
    // "100 Continue" and other interim answers come before the real one
    while (100..200).contains(&status) {
        (status, length, chunked) = head(r, &mut budget)?;
    }
    if status != 200 {
        return Err(HttpError::Answer(status));
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            let size_line = line(r, &mut budget)?;
            let hex = size_line.split(';').next().unwrap_or_default().trim();
            let size = usize::from_str_radix(hex, 16).map_err(|_| HttpError::Answer(status))?;
            if size == 0 {
                return Ok(body);
            }
            if size > MAX_BODY - body.len() {
                return Err(HttpError::Answer(status));
            }
            let start = body.len();
            body.resize(start + size, 0);
            r.read_exact(&mut body[start..])
                .map_err(|_| HttpError::Io)?;
            let mut end = [0u8; 2];
            r.read_exact(&mut end).map_err(|_| HttpError::Io)?;
            budget = MAX_HEAD;
        }
    }
    match length {
        Some(n) if n > MAX_BODY => Err(HttpError::Answer(status)),
        Some(n) => {
            body.resize(n, 0);
            r.read_exact(&mut body).map_err(|_| HttpError::Io)?;
            Ok(body)
        }
        None => {
            // (a printer that ends the encrypted connection without saying so is common; an
            // answer that was cut there is no whole IPP message)
            match r.take(MAX_BODY as u64 + 1).read_to_end(&mut body) {
                Err(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => {
                    return Err(HttpError::Io)
                }
                _ => {}
            }
            if body.len() > MAX_BODY {
                return Err(HttpError::Answer(status));
            }
            Ok(body)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server that answers one request with `answer` and hands back what it got.
    fn server(answer: &'static [u8]) -> (SocketAddr, std::thread::JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            while let Ok(n) = s.read(&mut buf) {
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
                if got.ends_with(b"0\r\n\r\n") || got.ends_with(b"HEAD-END") {
                    break;
                }
            }
            s.write_all(answer).unwrap();
            got
        });
        (addr, handle)
    }

    #[test]
    fn a_document_goes_chunked_and_the_answer_comes_back() {
        let (addr, got) = server(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n");
        let mut doc: &[u8] = &[7u8; 100_000];
        let body = post(
            addr,
            "h:631",
            "/ipp/print",
            b"HEAD",
            Some(&mut doc),
            1 << 20,
        )
        .unwrap();
        assert_eq!(body, b"abcde");
        let got = got.join().unwrap();
        let text = String::from_utf8_lossy(&got);
        assert!(text.starts_with("POST /ipp/print HTTP/1.1\r\nHost: h:631\r\n"));
        assert!(text.contains("Content-Type: application/ipp\r\n"));
        assert!(text.contains("Transfer-Encoding: chunked\r\n"));
        assert!(text.contains("\r\n\r\n4\r\nHEAD\r\n10000\r\n"));
    }

    #[test]
    fn attributes_go_with_a_length_and_bad_answers_are_errors() {
        let (addr, got) = server(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nokEXTRA");
        let body = post(addr, "h", "/p", b"HEAD-END", None, 0).unwrap();
        assert_eq!(body, b"ok");
        assert!(String::from_utf8_lossy(&got.join().unwrap()).contains("Content-Length: 8\r\n"));
        let (addr, _) = server(b"HTTP/1.1 426 Upgrade Required\r\nContent-Length: 0\r\n\r\n");
        assert!(matches!(
            post(addr, "h", "/p", b"HEAD-END", None, 0),
            Err(HttpError::Answer(426))
        ));
        let (addr, _) = server(b"SSH-2.0-OpenSSH\r\n");
        assert!(matches!(
            post(addr, "h", "/p", b"HEAD-END", None, 0),
            Err(HttpError::Answer(_))
        ));
        let (addr, _) = server(b"HTTP/1.1 200 OK\r\nContent-Length: 99999999\r\n\r\n");
        assert!(matches!(
            post(addr, "h", "/p", b"HEAD-END", None, 0),
            Err(HttpError::Answer(200))
        ));
        // a piece larger than any memory, after a small one
        let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        let huge = format!("{head}3\r\nabc\r\nfffffffffffffffe\r\n");
        assert!(matches!(
            read_answer(&mut huge.as_bytes()),
            Err(HttpError::Answer(200))
        ));
        let (addr, _) = server(b"HTTP/1.1 200 OK\r\n\r\n");
        let mut long: &[u8] = &[1u8; 5000];
        assert!(matches!(
            post(addr, "h", "/p", b"HEAD", Some(&mut long), 4096),
            Err(HttpError::Document)
        ));
    }
}
