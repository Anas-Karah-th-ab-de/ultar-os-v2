//! The pictures of a page are read in a process apart: one that ends its reader is missing from
//! the page, the page and its other pictures are there. (A test of its own: the program of the
//! helper is set once. The pages come through a proxy as in the browser, here one that has them.)
#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};
use ultar_apart::testkit::{StandIn, Start};
use ultar_ui::Lang;
use ultar_web::engine::reader::fetch::Route;
use ultar_web::engine::reader::{ReaderEngine, PICTURES};
use ultar_web::engine::{TabId, WebEngine};

const COLOURS: [[u8; 3]; 3] = [[250, 0, 0], [0, 250, 0], [0, 0, 250]];
const PAGE: &str = "<h1>Three</h1><img src='/0.png'><img src='/1.png'><img src='/2.png'>";

fn png(rgb: [u8; 3]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let picture = image::RgbImage::from_pixel(200, 60, image::Rgb(rgb));
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// SOCKS 5 as far as it is needed here: every name leads to the page; then one request of HTTP.
fn answer(mut stream: TcpStream) -> Option<()> {
    let mut from = BufReader::new(stream.try_clone().ok()?);
    let mut read = |n: usize| {
        let mut bytes = vec![0; n];
        from.read_exact(&mut bytes).ok().map(|()| bytes)
    };
    let methods = usize::from(read(2)?[1]);
    read(methods)?;
    stream.write_all(&[5, 0]).ok()?;
    let name = usize::from(read(5)?[4]);
    read(name + 2)?;
    stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).ok()?;
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        from.read_until(b'\n', &mut head).ok().filter(|n| *n > 0)?;
    }
    let head = String::from_utf8(head).ok()?;
    let path = head.split_whitespace().nth(1)?;
    let (kind, body) = match path.strip_suffix(".png") {
        Some(n) => ("image/png", png(COLOURS[n[1..].parse::<usize>().ok()?])),
        None => ("text/html", PAGE.into()),
    };
    let long = body.len();
    let kind = format!("Content-Type: {kind}\r\nContent-Length: {long}\r\n");
    let head = format!("HTTP/1.1 200 OK\r\n{kind}Connection: close\r\n\r\n");
    stream.write_all(&[head.as_bytes(), &body].concat()).ok()
}

/// Which of the three pictures the tab shows.
fn shown(engine: &ReaderEngine, tab: TabId) -> usize {
    let Some(frame) = engine.frame(tab) else {
        return 0;
    };
    let there = |c: &[u8; 3]| {
        let mut pixels = frame.pixels.chunks_exact(4);
        pixels.any(|p| [p[2], p[1], p[0]] == *c)
    };
    COLOURS.iter().filter(|c| there(c)).count()
}

#[test]
fn a_picture_that_ends_its_reader_is_missing_from_the_page() {
    let folder = std::env::temp_dir().join(format!("ultar-web-apart-{}", std::process::id()));
    let does = [Start::Dies, Start::Works];
    let helper = StandIn::new(&folder, env!("CARGO_BIN_EXE_ultar-web"), &does).unwrap();
    PICTURES.set(helper.program());
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let route = Route::Tor(format!("socks5h://{}", proxy.local_addr().unwrap()));
    std::thread::spawn(move || {
        for stream in proxy.incoming().flatten() {
            std::thread::spawn(move || answer(stream));
        }
    });
    let mut engine = ReaderEngine::new(Lang::En, &route).unwrap();
    let mut open = || {
        let tab = engine.create_tab(false).unwrap();
        engine.resize(tab, 800, 600, 1.0).unwrap();
        engine.set_visible(tab, true).unwrap();
        engine.load(tab, "http://three.example/").unwrap();
        // until nothing new came for a while
        let (mut seen, mut since) = (0, Instant::now());
        while since.elapsed() < Duration::from_secs(if seen > 1 { 2 } else { 30 }) && seen < 3 {
            engine.poll(Some(Duration::from_millis(50))).unwrap();
            let now = shown(&engine, tab);
            if now > seen {
                (seen, since) = (now, Instant::now());
            }
        }
        seen
    };
    assert_eq!(open(), 2, "one ended its reader");
    assert_eq!(open(), 3, "the next page has them all");
    assert_eq!(helper.started().len(), 2);
    let _ = std::fs::remove_dir_all(folder);
}
