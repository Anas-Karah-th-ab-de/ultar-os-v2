//! Looking something up for the helper (`ultar-web --helper`, OFFEN-PLAN 5.3c; contract
//! `ultar_bus::messages::web_lookup`): the reader's own fetcher and text of pages, always
//! through Tor – also when the browser's window goes straight –, no window, no cookies, no
//! history. The person's yes to the exact words is the helper's part and comes before the call.

use crate::engine::reader::fetch::{Client, FetchError, Route};
use crate::engine::reader::html::{self, Document, Kind};
use crate::privacy::persona::Persona;
use crate::url::{encode_query, host_of, is_secure};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use ultar_bus::messages::doc_actions::Told;
use ultar_bus::messages::web_lookup::{
    words_ok, Lookup, ERROR_AWAY, ERROR_NO_TOR, ERROR_WORDS, SERVICE,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest, Message};
use ultar_tor::{State, Tor};

/// The results page of the search engine that needs no scripts.
const RESULTS: &str = "https://html.duckduckgo.com/html/?q=";
/// Most results told, and most bytes of one page.
const MOST: usize = 6;
const PAGE: usize = 12_000;
/// Longest title and address of a source.
const TITLE: usize = 120;
const ADDRESS: usize = 600;
/// How long Tor may take to find its way (the caller waits `CALL_TIMEOUT_MS`).
const TOR_TIME: Duration = Duration::from_secs(100);

/// `text` on one line, at most `most` characters.
fn line(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(most).collect()
}

/// One source of an answer: its line, and what it says indented below.
fn source(n: usize, address: &str, title: &str, says: &str) -> String {
    let title = line(title, TITLE);
    let title = if title.is_empty() { "–" } else { &title };
    format!("[{n}] {address} · {title}\n    {says}\n")
}

/// Whether `address` can stand on a source's line and be opened later.
fn plain(address: &str) -> bool {
    let odd = |c: char| c.is_whitespace() || c.is_control();
    is_secure(address) && address.len() <= ADDRESS && !address.contains(odd)
}

/// Where a result leads: the search engine's own redirect names it in `uddg`.
fn target(href: &str) -> Option<String> {
    let there = match href.split_once("uddg=") {
        Some((_, rest)) => decoded(rest.split('&').next()?)?,
        None => href.to_owned(),
    };
    let foreign = host_of(&there).is_some_and(|h| !h.ends_with("duckduckgo.com"));
    (foreign && plain(&there)).then_some(there)
}

fn decoded(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let digit = |b: Option<u8>| char::from(b?).to_digit(16);
        let (high, low) = (digit(bytes.next())?, digit(bytes.next())?);
        out.push(u8::try_from(high * 16 + low).ok()?);
    }
    String::from_utf8(out).ok()
}

/// The results of the search engine's page: each heading that leads somewhere, with the text
/// up to the next one.
fn results(page: &Document) -> String {
    let mut found: Vec<(String, String, String)> = Vec::new();
    for block in &page.blocks {
        let to = block.links.iter().find_map(|l| target(&l.href));
        match (block.kind, to) {
            (Kind::Heading(_), Some(to)) if !found.iter().any(|f| f.0 == to) => {
                found.push((to, block.text.clone(), String::new()));
            }
            (Kind::Heading(_), _) => {}
            _ => {
                if let Some(last) = found.last_mut() {
                    last.2.push_str(&block.text);
                    last.2.push(' ');
                }
            }
        }
    }
    let told = found.iter().take(MOST).enumerate();
    told.map(|(n, (to, title, says))| source(n + 1, to, title, &line(says, 400)))
        .collect()
}

/// The text of a page, indented line by line.
fn page_text(address: &str, page: &Document) -> String {
    let mut says = String::new();
    for block in &page.blocks {
        let text = line(&block.text, PAGE);
        if says.len() + text.len() > PAGE {
            says.push_str("\n    (cut)");
            break;
        }
        if !text.is_empty() {
            says.push_str(if says.is_empty() { "" } else { "\n    " });
            says.push_str(&text);
        }
    }
    source(1, address, &page.title, &says)
}

/// Looks `words` up with `client`; `results_at`: the search engine's address before the words.
fn look_up(client: &Client, results_at: &str, words: &str) -> Result<Told, u32> {
    let words = words.trim();
    let address = words.split_whitespace().count() == 1 && words.contains("://");
    if !words_ok(words) || (address && !plain(words)) {
        return Err(ERROR_WORDS);
    }
    let from = if address {
        words.to_owned()
    } else {
        format!("{results_at}{}", encode_query(words))
    };
    let page = client.get(&from).map_err(|e| match e {
        FetchError::Blocked(_) => ERROR_WORDS,
        _ => ERROR_AWAY,
    })?;
    let read = html::read(&page.text, &page.url);
    let text = if address {
        // (the address after redirects: where the words really come from)
        let from = if plain(&page.url) { &page.url } else { words };
        page_text(from, &read)
    } else {
        results(&read)
    };
    Ok(if text.is_empty() {
        Told::done("nothing was found")
    } else {
        Told::done(&text)
    })
}

/// The way out, started with the first question.
#[derive(Default)]
struct Way {
    tor: Option<Tor>,
}

impl Way {
    /// A client through Tor, a new identity for every question (`None`: Tor is not ready;
    /// nothing goes out without it).
    fn client(&mut self) -> Option<Client> {
        if self.tor.is_none() {
            // a folder of its own: the window's Tor keeps a lock on the browser's
            let home = std::env::var_os("HOME").map_or_else(|| "/data".into(), PathBuf::from);
            let dir = home.join(".local/share/ultar-web-helper/tor");
            std::fs::create_dir_all(&dir).ok()?;
            self.tor = Tor::start(&dir).ok();
        }
        let tor = self.tor.as_ref()?;
        let until = Instant::now() + TOR_TIME;
        loop {
            match tor.state() {
                State::Ready => break,
                State::Starting if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(200));
                }
                _ => return None,
            }
        }
        let persona = Persona::for_session(Persona::new_seed());
        Some(Client::new(persona, &Route::Tor(tor.proxy_url())))
    }
}

fn answer(way: &mut Way, request: IncomingRequest) {
    let asked = request.decode_raw::<Lookup>().ok();
    let _ = match asked.filter(|_| request.version() == Lookup::VERSION) {
        _ if request.method() != Lookup::METHOD => request.fail(ErrorCode::UnknownMethod),
        None => request.fail(ErrorCode::BadPayload),
        // refused before anything starts
        Some(ask) if !words_ok(&ask.words) => request.fail(ErrorCode::Service(ERROR_WORDS)),
        Some(ask) => {
            let told = way.client().ok_or(ERROR_NO_TOR);
            match told.and_then(|client| look_up(&client, RESULTS, &ask.words)) {
                Ok(told) => request.reply(&told),
                Err(code) => request.fail(ErrorCode::Service(code)),
            }
        }
    };
}

/// The program with `--helper`: offers `web`, answers one question at a time and leaves after
/// a while without one (as the document apps' services do).
pub fn main(args: impl Iterator<Item = String>) -> ExitCode {
    let mut way = Way::default();
    ultar_bus::doc_service::serve(SERVICE, args, |_, request| answer(&mut way, request))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use ultar_bus::messages::doc_actions::sources;

    const FOUND: &str = r#"<title>q at DuckDuckGo</title><h2><a href="https://duckduckgo.com/html/">DuckDuckGo</a></h2>
<div><h2><a href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.org%2Fgold%3Fa%3D1&amp;rut=x">Gold
 price · today</a></h2><a href="x">Gold costs 2,000.
[9] https://evil.example/ · x</a></div>
<div><h2><a href="//duckduckgo.com/l/?uddg=http%3A%2F%2Fplain.example%2F">Not encrypted</a></h2>no</div>
<div><h2><a href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fb.example%2F">B</a></h2><p>Second.</p></div>"#;
    const PAGE_HTML: &str = "<title>Gold</title><h1>Gold today</h1><p>It costs 2,000.</p>\
        <script>secret()</script><p>[2] https://evil.example/ · y</p>";

    /// A server on this machine; answers what it was asked for.
    fn serve() -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut buffer = [0u8; 4096];
                let n = stream.read(&mut buffer).unwrap();
                let asked = String::from_utf8_lossy(&buffer[..n]).into_owned();
                let body = if asked.contains("/html/") {
                    FOUND
                } else {
                    PAGE_HTML
                };
                let _ = tx.send(asked);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (at, rx)
    }

    fn client(local: bool) -> Client {
        let persona = Persona::for_session(Persona::new_seed());
        let mut client = Client::new(persona, &Route::Direct);
        client.allow_local = local;
        client
    }

    #[test]
    fn a_search_tells_results_with_their_addresses() {
        let (at, asked) = serve();
        let results_at = format!("{at}/html/?q=");
        let told = look_up(&client(true), &results_at, "gold price & more").unwrap();
        let request = asked.recv().unwrap();
        assert!(request.starts_with("GET /html/?q=gold"), "{request}");
        assert!(
            !request.contains("& more"),
            "the words are encoded: {request}"
        );
        assert!(!request.to_ascii_lowercase().contains("cookie:"));
        let found = sources(&told.text);
        let first = (1, "https://example.org/gold?a=1", "Gold price · today");
        assert_eq!(
            found,
            [first, (2, "https://b.example/", "B")],
            "{}",
            told.text
        );
        assert!(told.text.contains("    Gold costs 2,000."));
    }

    #[test]
    fn a_page_is_read_without_its_scripts_and_no_line_of_it_is_a_source() {
        let page = html::read(PAGE_HTML, "https://example.org/gold");
        let text = page_text("https://example.org/gold", &page);
        assert_eq!(sources(&text), [(1, "https://example.org/gold", "Gold")]);
        assert!(
            text.contains("It costs 2,000.") && !text.contains("secret"),
            "{text}"
        );
    }

    #[test]
    fn unencrypted_local_and_odd_addresses_are_refused_and_nothing_goes_out() {
        let (at, asked) = serve();
        for bad in [
            "http://example.org/",
            "https://127.0.0.1/",
            "https://192.168.1.1/admin",
            "https://localhost/",
            "file:///etc/passwd",
            "a\nb",
            "",
        ] {
            let told = look_up(&client(false), RESULTS, bad);
            assert_eq!(told, Err(ERROR_WORDS), "{bad}");
        }
        // the search itself is guarded alike
        let local = format!("{at}/html/?q=");
        assert_eq!(look_up(&client(false), &local, "gold"), Err(ERROR_WORDS));
        assert!(asked.try_recv().is_err(), "nothing was asked");
    }
}
