//! One request and the head and body of its answer: HTTP/1.1, always asking for the end of the
//! connection, with small bounds. Everything here comes from outside; nothing of it is kept but
//! what a finding names.

use std::io::{ErrorKind, Read, Write};

/// Longest head of an answer.
const MAX_HEAD: usize = 64 * 1024;
/// How much of a body is looked at.
const MAX_BODY: usize = 256 * 1024;
/// Most headers of an answer.
const MAX_HEADERS: usize = 100;

/// An answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// The status, `200`.
    pub status: u16,
    /// The headers, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The beginning of the body.
    pub body: Vec<u8>,
}

impl Page {
    /// The first header `name` (lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(n, _)| n == name);
        found.map(|(_, value)| value.as_str())
    }

    /// Every header `name`.
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let all = self.headers.iter().filter(move |(n, _)| n == name);
        all.map(|(_, value)| value.as_str())
    }

    /// It is a web page.
    pub fn is_html(&self) -> bool {
        self.header("content-type")
            .is_some_and(|t| t.to_ascii_lowercase().contains("text/html"))
    }

    /// Where it leads instead of being an answer.
    pub fn leads_to(&self) -> Option<&str> {
        let moved = matches!(self.status, 301 | 302 | 303 | 307 | 308);
        self.header("location").filter(|_| moved)
    }

    /// The body as text (broken characters replaced).
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The body holds these words, in any case.
    pub fn holds(&self, words: &str) -> bool {
        self.text()
            .to_ascii_lowercase()
            .contains(&words.to_ascii_lowercase())
    }
}

/// What is asked for.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// `GET`, `OPTIONS`, `TRACE` – never a method that changes something.
    pub method: &'a str,
    /// The host as the address names it, with a port when it is not the usual one.
    pub host: &'a str,
    /// The path.
    pub path: &'a str,
    /// One more header.
    pub extra: Option<(&'a str, &'a str)>,
}

impl Request<'_> {
    fn head(&self) -> String {
        let extra = self
            .extra
            .map(|(name, value)| format!("{name}: {value}\r\n"));
        format!(
            "{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: Ultar-AppTest/1 (a test its owner asked \
             for)\r\nAccept: */*\r\n{}Connection: close\r\n\r\n",
            self.method,
            self.path,
            self.host,
            extra.unwrap_or_default(),
        )
    }
}

/// Status and headers at the beginning of `bytes`, and where the body starts.
fn head_of(bytes: &[u8]) -> Option<(Page, usize)> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut answer = httparse::Response::new(&mut headers);
    let httparse::Status::Complete(body) = answer.parse(bytes).ok()? else {
        return None;
    };
    let text = |h: &httparse::Header<'_>| {
        let value = String::from_utf8_lossy(h.value).into_owned();
        (h.name.to_ascii_lowercase(), value)
    };
    let page = Page {
        status: answer.code?,
        headers: answer.headers.iter().map(text).collect(),
        body: Vec::new(),
    };
    Some((page, body))
}

/// The body of a chunked answer without the lengths between its parts, as far as it came.
fn unchunked(mut from: &[u8]) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    while let Some(end) = from.windows(2).position(|w| w == b"\r\n") {
        let line = String::from_utf8_lossy(&from[..end]);
        let len = line.split(';').next().unwrap_or_default().trim().to_owned();
        let Ok(len) = usize::from_str_radix(&len, 16) else {
            return (out, true);
        };
        if len == 0 {
            return (out, true);
        }
        let rest = &from[end + 2..];
        out.extend_from_slice(&rest[..len.min(rest.len())]);
        match rest.get(len.saturating_add(2)..) {
            Some(next) => from = next,
            None => return (out, false),
        }
    }
    (out, false)
}

/// The answer as far as `bytes` hold it; `true`: nothing more has to be read.
fn answer_in(bytes: &[u8], ended: bool) -> Option<(Page, bool)> {
    let (mut page, at) = head_of(bytes)?;
    let body = &bytes[at..];
    let chunked = page
        .header("transfer-encoding")
        .is_some_and(|t| t.contains("chunked"));
    let whole = if chunked {
        let (body, whole) = unchunked(body);
        page.body = body;
        whole
    } else {
        page.body = body.to_vec();
        let said = page
            .header("content-length")
            .and_then(|l| l.trim().parse::<usize>().ok());
        said.is_some_and(|len| body.len() >= len) || matches!(page.status, 204 | 304)
    };
    let enough = whole || ended || page.body.len() >= MAX_BODY;
    page.body.truncate(MAX_BODY);
    Some((page, enough))
}

/// Sends `request` over `way` and reads the answer; `None`: that was no HTTP.
pub fn fetch(way: &mut (impl Read + Write), request: &Request<'_>) -> Option<Page> {
    way.write_all(request.head().as_bytes()).ok()?;
    way.flush().ok()?;
    let mut got: Vec<u8> = Vec::new();
    let mut into = [0u8; 8 * 1024];
    loop {
        let ended = match way.read(&mut into) {
            Ok(0) => true,
            Ok(n) => {
                got.extend_from_slice(&into[..n]);
                false
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            // silence, or TLS ended without its goodbye: what came counts
            Err(_) => true,
        };
        let no_http = got.len() >= 5 && !got.starts_with(b"HTTP/");
        match answer_in(&got, ended) {
            Some((page, true)) => return Some(page),
            _ if ended || no_http || got.len() > MAX_HEAD + MAX_BODY => return None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection that gives `parts` one after another.
    struct Told {
        parts: Vec<Vec<u8>>,
        sent: Vec<u8>,
    }

    impl Read for Told {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            if self.parts.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            let part = self.parts.remove(0);
            into[..part.len()].copy_from_slice(&part);
            Ok(part.len())
        }
    }

    impl Write for Told {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.sent.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn ask(parts: &[&str]) -> (Option<Page>, String) {
        let mut way = Told {
            parts: parts.iter().map(|p| p.as_bytes().to_vec()).collect(),
            sent: Vec::new(),
        };
        let request = Request {
            method: "GET",
            host: "shop.test:81",
            path: "/a?b",
            extra: Some(("Origin", "https://x.invalid")),
        };
        let page = fetch(&mut way, &request);
        (page, String::from_utf8(way.sent).unwrap())
    }

    #[test]
    fn an_answer_is_read_as_far_as_it_says() {
        let (page, sent) = ask(&[
            "HTTP/1.1 200 OK\r\nServer: x/1\r\nContent-Le",
            "ngth: 5\r\nSet-Cookie: a=1\r\nset-cookie: b=2\r\n\r\nhel",
            "lo and the next answer",
        ]);
        let page = page.unwrap();
        assert_eq!((page.status, page.header("server")), (200, Some("x/1")));
        assert_eq!(page.all("set-cookie").collect::<Vec<_>>(), ["a=1", "b=2"]);
        assert!(page.holds("HELLO"));
        assert!(
            sent.starts_with("GET /a?b HTTP/1.1\r\nHost: shop.test:81\r\n"),
            "{sent}"
        );
        assert!(sent.contains("\r\nOrigin: https://x.invalid\r\nConnection: close\r\n\r\n"));
        // chunked, and one that ends in silence
        let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        let (page, _) = ask(&[head, "3\r\nabc\r\n2;x\r\nde", "\r\n0\r\n\r\n"]);
        assert_eq!(page.unwrap().body, b"abcde");
        let (page, _) = ask(&["HTTP/1.0 404 Not Found\r\n\r\nnothing here"]);
        assert_eq!(page.unwrap().body, b"nothing here");
    }

    #[test]
    fn what_is_no_http_is_none() {
        assert!(ask(&["SSH-2.0-OpenSSH_9.6\r\n"]).0.is_none());
        assert!(ask(&["\u{15}\u{3}\u{3}\u{0}\u{2}\u{2}\u{16}"]).0.is_none());
        assert!(ask(&[]).0.is_none());
        assert!(ask(&["HTTP/1.1 200 OK\r\nX: "]).0.is_none(), "half a head");
    }

    #[test]
    fn a_redirect_is_one_only_with_its_status() {
        let page = |status, to: &str| Page {
            status,
            headers: vec![("location".into(), to.into())],
            body: Vec::new(),
        };
        assert_eq!(page(302, "/in").leads_to(), Some("/in"));
        assert_eq!(page(200, "/in").leads_to(), None);
    }
}
