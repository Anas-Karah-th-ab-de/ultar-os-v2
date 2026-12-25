//! The tracking protection with the real WebKit and without a screen (OFFEN-PLAN 2.10b): the
//! engine host starts with the list of its bundle and has to say that it is at work before the
//! first page. A page of a small server of this program then asks three well-known trackers for
//! what the lists name them for, and the server itself for a picture; every name leads to this
//! server, so what WebKit lets through arrives here. With the protection nothing of the trackers
//! may arrive; switched off for the site, all have to – else the list would not be what kept
//! them away.
//!
//! It needs a network of its own (`tools/release/web-check.sh`): `internet.example` and the
//! names of `TRACKERS` lead to 93.184.215.14, an address on `lo`.
//! `blocks_trackers <ultar-web-engine> <filter.json>` – prints every step and `WPE-FILTER: OK`, or
//! ends with exit code 1 naming the step that failed.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::engine::{Filter, TabId, WebEngine};
use ultar_web::privacy::gate::Gate;

type Failure = Box<dyn std::error::Error>;
type Book = Arc<Mutex<Vec<String>>>;

const AT: (Ipv4Addr, u16) = (Ipv4Addr::new(93, 184, 215, 14), 8080);
/// A picture of each of the first two, a script of the last (the lists name it for those alone).
const TRACKERS: [&str; 3] = [
    "ad.doubleclick.net",
    "sb.scorecardresearch.com",
    "www.google-analytics.com",
];
const PATIENCE: Duration = Duration::from_secs(60);

/// The page: its own picture and what it wants of each tracker, then it says that it is done.
fn page(round: &str) -> String {
    let [a, b, c] = TRACKERS.map(|t| format!("http://{t}:{}/teil-{round}", AT.1));
    format!(
        "<!doctype html><title>seite</title><script>let n=0;\
         const one=()=>{{if(++n==4)fetch('/fertig-{round}')}};</script>\
         <img src='/eigenes-{round}.gif' onload=one() onerror=one()>\
         <img src='{a}' onload=one() onerror=one()><img src='{b}' onload=one() onerror=one()>\
         <script src='{c}' onload=one() onerror=one()></script>"
    )
}

/// Answers every request and writes down whom it was for.
fn serve(book: Book) -> Result<(), Failure> {
    let door = TcpListener::bind(AT)?;
    std::thread::spawn(move || {
        for mut client in door.incoming().flatten() {
            let _ = client.set_read_timeout(Some(Duration::from_secs(5)));
            let mut part = [0u8; 8192];
            let n = client.read(&mut part).unwrap_or(0);
            let head = String::from_utf8_lossy(&part[..n]).into_owned();
            let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
            let host = head.lines().find_map(|l| l.strip_prefix("Host: "));
            if let Ok(mut book) = book.lock() {
                book.push(format!("{}{path}", host.unwrap_or("?")));
            }
            let body = path.strip_prefix("/seite-").map(page).unwrap_or_default();
            let _ = write!(
                client,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Ok(())
}

/// Loads the page and gives what arrived of the trackers.
fn arrived(
    engine: &mut RemoteEngine,
    tab: TabId,
    book: &Book,
    round: &str,
) -> Result<Vec<String>, Failure> {
    let address = format!("http://internet.example:{}/seite-{round}", AT.1);
    engine.load(tab, &address)?;
    let (end, done) = (Instant::now() + PATIENCE, format!("/fertig-{round}"));
    let got = || book.lock().map(|b| b.clone()).unwrap_or_default();
    while !got().iter().any(|l| l.ends_with(&done)) {
        engine.poll(Some(Duration::from_millis(50)))?;
        if Instant::now() > end {
            return Err(format!("step {round}: the page is not done: {:?}", got()).into());
        }
    }
    let got: Vec<String> = got().into_iter().filter(|l| l.contains(round)).collect();
    if !got.iter().any(|l| l.contains("/eigenes-")) {
        return Err(format!("step {round}: its own picture is missing: {got:?}").into());
    }
    let of = |l: &String| TRACKERS.iter().any(|t| l.starts_with(t));
    let of: Vec<String> = got.into_iter().filter(of).collect();
    println!("step {round}: of the trackers arrived {of:?}");
    Ok(of)
}

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [program, filter] = args.as_slice() else {
        return Err("usage: blocks_trackers <ultar-web-engine> <filter.json>".into());
    };
    let folder = std::env::temp_dir().join(format!("ultar-wpe-filter-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let book = Book::default();
    serve(book.clone())?;
    let gate = Gate::start()?;
    let begun = Instant::now();
    let mut engine = RemoteEngine::start(&HostConfig {
        program: program.into(),
        cell: None,
        profile: folder.clone(),
        downloads: folder,
        user_agent: "UltarWeb/filter".into(),
        filter: Some(filter.into()),
        proxy: Some(gate.proxy_url()),
        proxy_socket: None,
        audio_socket: None,
        direct: false,
        spatial: false,
    })?;
    let state = engine.filter();
    let ms = begun.elapsed().as_millis();
    println!("step start: the list is {state:?} after {ms} ms, before the first page");
    if state != Filter::Active {
        return Err("the list of the bundle is not at work at the start".into());
    }
    let tab = engine.create_tab(false)?;
    engine.resize(tab, 640, 360, 1.0)?;
    engine.set_visible(tab, true)?;
    if !arrived(&mut engine, tab, &book, "mit")?.is_empty() {
        return Err("a tracker was asked in spite of the protection".into());
    }
    engine.set_protection(tab, false)?;
    if arrived(&mut engine, tab, &book, "ohne")?.len() != TRACKERS.len() {
        return Err("without the protection all should have been asked".into());
    }
    println!("WPE-FILTER: OK");
    Ok(())
}
