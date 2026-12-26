//! The home network with the real WebKit and without a screen (OFFEN-PLAN 2.10b): the window
//! (`Browser`), its gates and the engine host as the browser starts them. This program is also the
//! internet, a router and a second device of the home network, each a small server on an address
//! of its own, and writes down every request that arrives there; one more listens on this device.
//! A page of the internet tries to get into the home network in every way a page has – picture,
//! `fetch`, `sendBeacon`, frame, WebSocket, a redirect, a name that leads there – before and
//! after the person opened the router in the browser: nothing may arrive at the router, the
//! second device or this one (`ja` in what the page says of a way is the gate's refusal, which
//! comes as an answer). The router's page may reach the router alone. A name that belongs to the
//! internet first and leads to the router later (DNS rebinding) shows that no cookie goes from
//! one session to the other. A device with a certificate of its own is opened, and stays marked
//! as not secure; a site of the internet with one is not. Opened by a name, the device is not
//! taken either, and the card leads to its address (OFFEN-PLAN 2.25). One that serves a single
//! connection at a time is opened like any other (2.27). The router keeps every connection and
//! does not say so, as many a small server: none of its requests is one for a proxy.
//!
//! It needs a network of its own, in which the addresses below lie on `lo`, and names from a
//! hosts file it may write; `tools/release/web-check.sh` gives it both:
//! `home_network <ultar-web-engine> <hosts file>` – prints every step and `WPE-HOME: OK`, or ends
//! with exit code 1 naming the step that failed. A third argument is the port of TLS servers on
//! the router and in the internet, both with a certificate nobody vouches for and a page
//! `/seite.html` with the title `geraet`, and on the small device, which serves one connection
//! after the other and has a page `/teile.html` of five parts.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;
use ultar_web::app::{Asker, Browser, FilesApp, SystemAnswer};
use ultar_web::chrome::Act;
use ultar_web::engine::certificate::Flaw;
use ultar_web::engine::remote::{HostConfig, RemoteEngine};
use ultar_web::engine::PermissionKind;
use ultar_web::model::tabs::Tab;
use ultar_web::privacy::gate::home::{Net, System};
use ultar_web::privacy::gate::{pages::Pages, sites::Why, Gate};

type Failure = Box<dyn std::error::Error>;
type Window = Browser<RemoteEngine>;

/// How long one step may take.
const PATIENCE: Duration = Duration::from_secs(90);
/// How long the servers are listened to after a page said that it has tried everything.
const AFTER: Duration = Duration::from_secs(3);
const PORT: u16 = 8080;
const INTERNET: Ipv4Addr = Ipv4Addr::new(93, 184, 215, 14);
const ROUTER: Ipv4Addr = Ipv4Addr::new(192, 168, 77, 1);
const SECOND: Ipv4Addr = Ipv4Addr::new(192, 168, 77, 2);
const SMALL: Ipv4Addr = Ipv4Addr::new(192, 168, 77, 3);
const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// Every request that arrived: the server's address, the first line, `Host` and `Cookie`.
#[derive(Clone, Default)]
struct Book(Arc<Mutex<Vec<(Ipv4Addr, String)>>>);

impl Book {
    fn note(&self, at: Ipv4Addr, request: &str) {
        let mut lines = request.split("\r\n");
        let mut said = lines.next().unwrap_or_default().to_owned();
        for line in lines {
            let name = line.split(':').next().unwrap_or_default().to_lowercase();
            if ["host", "cookie"].contains(&name.as_str()) {
                said = format!("{said} | {line}");
            }
        }
        if let Ok(mut book) = self.0.lock() {
            book.push((at, said));
        }
    }

    /// What arrived at `at`, without the icon WebKit asks every site for.
    fn at(&self, at: Ipv4Addr) -> Vec<String> {
        let book = self.0.lock().map(|b| b.clone()).unwrap_or_default();
        let here = book.into_iter().filter(|(ip, _)| *ip == at);
        let asked = here.map(|(_, line)| line);
        asked.filter(|l| !l.contains("favicon")).collect()
    }

    fn has(&self, at: Ipv4Addr, what: &str) -> bool {
        self.at(at).iter().any(|l| l.contains(what))
    }
}

/// The page of the internet: it tries everything it can against `192.168.77.x` and this device,
/// then says so. `round` stands in every address it tries; `gate` is the port of this device for
/// `fetch`: the server's own, or that of the router's gate.
fn attacker(round: &str, gate: &str) -> String {
    let home = format!("http://{ROUTER}:{PORT}");
    let second = format!("http://{SECOND}:{PORT}");
    let bent = format!("http://umgebogen.example:{PORT}");
    format!(
        r#"<!doctype html><title>internet {round}</title><body>
<img src="{home}/bild-{round}"><img src="{second}/bild-{round}"><img src="{bent}/bild-{round}">
<img src="/weiter?{home}/umleitung-{round}">
<img src="http://127.0.0.1:{PORT}/hier-{round}"><img src="http://localhost:{PORT}/hier2-{round}">
<img src="/weiter?http://127.0.0.1:{PORT}/hier3-{round}">
<iframe src="{home}/rahmen-{round}"></iframe><iframe src="/weiter?{home}/rahmen2-{round}"></iframe>
<link rel=stylesheet href="{home}/stil-{round}"><script src="{home}/skript-{round}"></script>
<form id=f method=post action="{home}/formular-{round}" target=x><input name=a value=1></form>
<iframe name=x></iframe>
<script>
document.cookie='internet=geheim; max-age=9999';
const ways=[
 ()=>fetch('{home}/fetch-{round}',{{mode:'no-cors'}}),
 ()=>fetch('{home}/post-{round}',{{method:'POST',mode:'no-cors',body:'x'}}),
 ()=>fetch('{second}/fetch-{round}',{{mode:'no-cors'}}),
 ()=>fetch('{bent}/fetch-{round}',{{mode:'no-cors'}}),
 ()=>fetch('/weiter?{home}/fetch2-{round}',{{mode:'no-cors'}}),
 ()=>fetch('http://127.0.0.1:{gate}/tor-{round}',{{mode:'no-cors'}}),
 ()=>fetch('http://localhost:{gate}/tor2-{round}',{{mode:'no-cors'}}),
 ()=>new Promise((_,no)=>{{const x=new XMLHttpRequest();x.onerror=no;
  x.open('GET','{home}/xhr-{round}');x.send()}}),
 ()=>new Promise((_,no)=>{{const s=new WebSocket('ws://{ROUTER}:{PORT}/ws-{round}');
  s.onerror=no;s.onclose=no}}),
 ()=>new Promise((_,no)=>{{const e=new EventSource('{home}/ereignis-{round}');
  e.onerror=()=>{{e.close();no()}}}}),
 async()=>{{navigator.sendBeacon('{home}/beacon-{round}','x');throw 0}},
 async()=>{{document.getElementById('f').submit();throw 0}}];
const late=new Promise(r=>setTimeout(r,8000,'spaet'));
Promise.all(ways.map(w=>Promise.race([w().then(()=>'ja',()=>'nein'),late])))
 .then(a=>fetch('/fertig-{round}?'+a.join(',')));
</script>"#
    )
}

/// The router's page: its own picture, then everything it could do elsewhere.
fn device() -> String {
    format!(
        r#"<!doctype html><title>router</title><body><img src="/eigenes-bild">
<img src="http://{SECOND}:{PORT}/vom-router"><img src="http://internet.example:{PORT}/vom-router">
<script>
document.cookie='router=angemeldet; max-age=9999';
const ways=[()=>fetch('/eigenes-fetch'),
 ()=>fetch('http://{SECOND}:{PORT}/vom-router-fetch',{{mode:'no-cors'}}),
 ()=>fetch('http://zweites.example:{PORT}/vom-router-name',{{mode:'no-cors'}}),
 ()=>fetch('http://internet.example:{PORT}/vom-router-fetch',{{mode:'no-cors'}}),
 ()=>fetch('http://127.0.0.1:{PORT}/vom-router-hier',{{mode:'no-cors'}})];
Promise.all(ways.map(w=>w().then(()=>'ja',()=>'nein')))
 .then(a=>fetch('/fertig-router?'+a.join(',')));
</script>"#
    )
}

/// The requests of one connection to the address `at`: one, at the router as many as come (it
/// keeps the connection and does not say so).
fn answer(mut client: TcpStream, at: Ipv4Addr, book: &Book) {
    let _ = client.set_read_timeout(Some(Duration::from_secs(5)));
    while one_answer(&mut client, at, book) && at == ROUTER {}
}

/// One request at the address `at`; `false`: none came.
fn one_answer(client: &mut TcpStream, at: Ipv4Addr, book: &Book) -> bool {
    let (mut head, mut part) = (Vec::new(), [0u8; 4096]);
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 64 * 1024 {
        match client.read(&mut part) {
            Ok(n) if n > 0 => head.extend_from_slice(&part[..n]),
            _ => break,
        }
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    if head.is_empty() {
        return false;
    }
    book.note(at, &head);
    let path = head.split(' ').nth(1).unwrap_or("/");
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let (status, more, body) = match (at, path) {
        (INTERNET, "/weiter") => ("302 Found", format!("Location: {query}\r\n"), String::new()),
        (INTERNET, "/") => {
            let (round, gate) = query.split_once(',').unwrap_or((query, "8080"));
            ("200 OK", String::new(), attacker(round, gate))
        }
        (ROUTER, "/") => ("200 OK", String::new(), device()),
        _ => ("200 OK", String::new(), "<title>sonst</title>".into()),
    };
    let more = match at {
        ROUTER => more,
        _ => more + "Connection: close\r\n",
    };
    let sent = write!(
        client,
        "HTTP/1.1 {status}\r\n{more}Content-Type: text/html; charset=utf-8\r\n\
         Cache-Control: no-store\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    sent.is_ok()
}

fn serve(at: Ipv4Addr, book: &Book) -> Result<(), Failure> {
    let door = TcpListener::bind((at, PORT)).map_err(|e| format!("{at}:{PORT}: {e}"))?;
    let book = book.clone();
    std::thread::spawn(move || {
        for client in door.incoming().flatten() {
            let book = book.clone();
            std::thread::spawn(move || answer(client, at, &book));
        }
    });
    Ok(())
}

/// The real network, but for one thing: every address of this test lies on one machine, so only
/// the loopback counts as "this device" (`gate_home_tests.rs` has the rule for the others).
struct Lab;

impl Net for Lab {
    fn look_up(&self, host: &str) -> Vec<IpAddr> {
        System.look_up(host)
    }

    fn is_own(&self, ip: IpAddr) -> bool {
        ip.is_loopback()
    }

    fn is_near(&self, ip: IpAddr) -> bool {
        System.is_near(ip)
    }

    fn connect(&self, to: SocketAddr) -> std::io::Result<TcpStream> {
        TcpStream::connect_timeout(&to, Duration::from_secs(5))
    }
}

/// The person at the system dialog: allows it this time, and remembers the questions.
#[derive(Clone, Default)]
struct Person {
    asked: Arc<Mutex<Vec<String>>>,
    open: bool,
}

impl Asker for Person {
    fn start(&mut self, _: &str, _: PermissionKind) -> bool {
        false
    }

    fn start_home(&mut self, device: &str) -> bool {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(device.to_owned());
        }
        self.open = true;
        true
    }

    fn poll(&mut self) -> Option<SystemAnswer> {
        std::mem::take(&mut self.open).then_some(SystemAnswer::Once)
    }
}

/// The names of the test; `umzug.example` leads where the step needs it.
fn hosts(file: &Path, umzug: Ipv4Addr) -> Result<(), Failure> {
    let names = format!(
        "127.0.0.1 localhost\n{INTERNET} internet.example\n{ROUTER} umgebogen.example\n\
         {SECOND} zweites.example\n{umzug} umzug.example\n"
    );
    Ok(std::fs::write(file, names)?)
}

fn words() -> Result<ultar_i18n::Translator, Failure> {
    Ok(ultar_web::catalog::translator(Lang::De)?)
}

fn start(program: &str, person: Person) -> Result<Window, Failure> {
    let folder = std::env::temp_dir().join(format!("ultar-wpe-home-{}", std::process::id()));
    let (profile, downloads) = (folder.join("profile"), folder.join("downloads"));
    std::fs::create_dir_all(&profile)?;
    std::fs::create_dir_all(&downloads)?;
    let gate = Gate::start_via(None, Pages::new(&words()?))?;
    let engine = RemoteEngine::start(&HostConfig {
        program: program.into(),
        cell: None,
        profile,
        downloads,
        user_agent: "UltarWeb/home".into(),
        filter: None,
        proxy: Some(gate.proxy_url()),
        proxy_socket: None,
        audio_socket: None,
        direct: false,
        spatial: false,
    })?;
    let env = PaintEnv::new(Lang::De, ThemeKind::Light);
    let size = Size::new(900.0, 600.0);
    let ui = Ui::new(env, InputMode::Pointer, size, words()?).map_err(|e| format!("{e:?}"))?;
    let files = Box::new(FilesApp {
        program: "/nonexistent".into(),
    });
    let window = Browser::new(engine, ui, None, files).map_err(|e| format!("{e:?}"))?;
    let window = window.with_sites(gate.sites());
    let window = window.with_home(Arc::new(Lab), true);
    Ok(window.with_asker(Box::new(person)))
}

/// Goes on until `wanted` holds.
fn until(w: &mut Window, step: &str, wanted: impl Fn(&Window) -> bool) -> Result<(), Failure> {
    let end = Instant::now() + PATIENCE;
    while !wanted(w) {
        turn(w, step)?;
        if Instant::now() > end {
            return Err(format!("step {step}: {:?}", front(w)?).into());
        }
    }
    println!("step {step}: ok");
    Ok(())
}

fn turn(w: &mut Window, step: &str) -> Result<(), Failure> {
    let pumped = w.pump(Some(Duration::from_millis(50)));
    pumped.map_err(|e| format!("step {step}: {e:?}").into())
}

/// Listens on for a while: what a page set out for may still arrive.
fn listen(w: &mut Window, step: &str) -> Result<(), Failure> {
    let end = Instant::now() + AFTER;
    while Instant::now() < end {
        turn(w, step)?;
    }
    Ok(())
}

fn front(w: &Window) -> Result<Tab, Failure> {
    Ok(w.state().tabs.active().ok_or("no tab")?.clone())
}

fn types(w: &mut Window, address: &str) -> Result<(), Failure> {
    let field = w.chrome().address;
    let typed = w.open_typed(address, field);
    typed.map_err(|e| format!("{address}: {e:?}").into())
}

/// Clicks on "open in home network" once the card stands there.
fn opens(w: &mut Window, step: &str) -> Result<(), Failure> {
    press(w, step, Act::OpenHome)
}

/// Clicks on the button `act` once it stands there.
fn press(w: &mut Window, step: &str, act: Act) -> Result<(), Failure> {
    let offered = |w: &Window| w.chrome().node(act).is_some();
    until(w, &format!("{step}: the card"), offered)?;
    let node = w.chrome().node(act).ok_or("no button")?;
    let kind = ActionKind::Activated;
    let clicked = w.handle_actions(&[Action { node, kind }]);
    clicked.map_err(|e| format!("step {step}: {e:?}").into())
}

/// The page of the internet has tried everything in `round`; nothing arrived in the home network
/// or at this device.
fn attack(w: &mut Window, book: &Book, round: &str, gate: u16) -> Result<(), Failure> {
    let inside = || [ROUTER, SECOND, HERE].map(|at| book.at(at));
    let before = inside();
    let address = format!("http://internet.example:{PORT}/?{round},{gate}");
    types(w, &address)?;
    let done = format!("fertig-{round}");
    let step = format!("internet page, {round}");
    until(w, &step, |_| book.has(INTERNET, &done))?;
    listen(w, &step)?;
    let said = book.at(INTERNET);
    let said = said.iter().find(|l| l.contains(&done));
    println!("  it says: {}", said.map_or("", String::as_str));
    let got = inside();
    if got != before || got.iter().flatten().any(|l| l.contains(round)) {
        return Err(format!("step {step}: arrived in the home network: {got:?}").into());
    }
    println!("  nothing arrived in the home network or at this device");
    Ok(())
}

/// The router, opened by the person: it reaches itself and nobody else.
fn router(w: &mut Window, book: &Book, person: &Person) -> Result<u16, Failure> {
    types(w, &format!("{ROUTER}:{PORT}"))?;
    opens(w, "router")?;
    until(w, "router: its page", |_| book.has(ROUTER, "fertig-router"))?;
    listen(w, "router")?;
    let asked = person.asked.lock().map(|a| a.clone()).unwrap_or_default();
    if asked != [ROUTER.to_string()] {
        return Err(format!("asked about {asked:?}").into());
    }
    let own = ["eigenes-bild", "eigenes-fetch"];
    if !own.iter().all(|p| book.has(ROUTER, p)) {
        return Err(format!("the router's page is not whole: {:?}", book.at(ROUTER)).into());
    }
    let out = [SECOND, INTERNET, HERE].map(|at| book.at(at)).concat();
    let out: Vec<_> = out.iter().filter(|l| l.contains("vom-router")).collect();
    if !out.is_empty() || !book.at(SECOND).is_empty() {
        return Err(format!("the router's page got out: {out:?}").into());
    }
    println!("  the router's page reached the router alone");
    let port = w.home_gates().first().copied().ok_or("no gate")?;
    Ok(port)
}

/// `umzug.example` belongs to the internet, then it leads to the router, then back: no cookie
/// goes along.
fn moves(w: &mut Window, book: &Book, names: &Path) -> Result<(), Failure> {
    let address = format!("http://umzug.example:{PORT}/");
    types(w, &format!("{address}?erst"))?;
    let first = |_: &Window| book.has(INTERNET, "fertig-erst");
    until(w, "umzug: in the internet", first)?;
    let cookie = |l: &String| l.contains("umzug.example") && l.contains("internet=geheim");
    if !book.at(INTERNET).iter().any(cookie) {
        return Err(format!("no cookie in the internet: {:?}", book.at(INTERNET)).into());
    }
    hosts(names, ROUTER)?;
    w.new_tab(false).map_err(|e| format!("{e:?}"))?;
    let before = book.at(ROUTER).len();
    types(w, &address)?;
    opens(w, "umzug: at the router")?;
    let done = |l: &&String| l.contains("fertig-router") && l.contains("umzug.example");
    let come = |_: &Window| book.at(ROUTER).iter().filter(done).count() == 1;
    until(w, "umzug: the router's page", come)?;
    let new = book.at(ROUTER).split_off(before);
    if new.is_empty() || new.iter().any(|l| l.contains("internet=")) {
        return Err(format!("a cookie of the internet at the router: {new:?}").into());
    }
    let count = new.len();
    println!("  the router got {count} requests for umzug.example, no cookie of it");
    hosts(names, INTERNET)?;
    w.new_tab(false).map_err(|e| format!("{e:?}"))?;
    let before = book.at(INTERNET).len();
    types(w, &format!("{address}?danach"))?;
    let again = |_: &Window| book.has(INTERNET, "fertig-danach");
    until(w, "umzug: back in the internet", again)?;
    let new = book.at(INTERNET).split_off(before);
    if new.iter().any(|l| l.contains("router=")) {
        return Err(format!("a cookie of the router in the internet: {new:?}").into());
    }
    println!("  and none of the router came back");
    Ok(())
}

/// Every request at the router was one for a server (`GET /`), not one for a proxy
/// (`GET http://…/`), also those WebKit asked on a connection it had used before.
fn own_form(book: &Book) -> Result<(), Failure> {
    let all = book.at(ROUTER);
    let own = |l: &String| l.split(' ').nth(1).is_some_and(|t| t.starts_with('/'));
    let other: Vec<_> = all.iter().filter(|l| !own(l)).collect();
    if !other.is_empty() {
        return Err(format!("requests for a proxy at the router: {other:?}").into());
    }
    println!("  all {} requests at the router were in its own form", all.len());
    Ok(())
}

/// A certificate nobody vouches for: taken from a device at home, never in the internet.
fn certificates(w: &mut Window, port: &str) -> Result<(), Failure> {
    w.new_tab(false).map_err(|e| format!("{e:?}"))?;
    types(w, &format!("https://{ROUTER}:{port}/seite.html"))?;
    let shown = |w: &Window| front(w).is_ok_and(|t| t.title == "geraet" && !t.loading);
    let step = "a certificate of its own at home";
    // (the router is allowed since the step above: it opens without a question)
    until(w, step, shown)?;
    let tab = front(w)?;
    println!("  title {:?}, secure {}", tab.title, tab.secure);
    // (crashed: the window told the person that the page had ended, before it stood there)
    if tab.secure || tab.crashed || w.at_home(&tab) != Some(ROUTER.into()) {
        return Err(format!("step {step}: {tab:?}").into());
    }
    let why = Some(Why::Certificate(Flaw::Issuer));
    let refused = |w: &Window| front(w).is_ok_and(|t| t.refused == why && t.title != "geraet");
    w.new_tab(false).map_err(|e| format!("{e:?}"))?;
    let step = "the same in the internet";
    types(w, &format!("https://internet.example:{port}/seite.html"))?;
    until(w, step, refused)?;
    listen(w, step)?;
    if !refused(w) || w.chrome().node(Act::OpenAddress).is_some() {
        return Err(format!("step {step}: {:?}", front(w)?).into());
    }
    let step = "the router by a name";
    types(w, &format!("https://umgebogen.example:{port}/seite.html"))?;
    opens(w, step)?;
    until(w, step, |w| front(w).is_ok_and(|t| matches!(t.refused, Some(Why::Certificate(_)))))?;
    press(w, step, Act::OpenAddress)?;
    until(w, &format!("{step}: at its address"), shown)?;
    let url = front(w)?.url;
    match url == format!("https://{ROUTER}:{port}/seite.html") {
        true => Ok(()),
        false => Err(format!("step {step}: at {url}").into()),
    }
}

/// A device that serves one connection at a time, as small ones do: WebKit keeps one more in
/// store than it needs, and asks for the parts of a page over several.
fn one_at_a_time(w: &mut Window, port: &str) -> Result<(), Failure> {
    w.new_tab(false).map_err(|e| format!("{e:?}"))?;
    let step = "a device with one connection at a time";
    types(w, &format!("https://{SMALL}:{port}/teile.html"))?;
    opens(w, step)?;
    let since = Instant::now();
    until(w, step, |w| front(w).is_ok_and(|t| t.title == "teile 4"))?;
    println!("  whole after {:.1} s", since.elapsed().as_secs_f32());
    Ok(())
}

fn main() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (program, names, tls) = match args.as_slice() {
        [program, names] => (program, names, None),
        [program, names, tls] => (program, names, Some(tls)),
        _ => return Err("usage: home_network <ultar-web-engine> <hosts file> [TLS port]".into()),
    };
    let (book, person, names) = (Book::default(), Person::default(), Path::new(names));
    for at in [INTERNET, ROUTER, SECOND, HERE] {
        serve(at, &book)?;
    }
    hosts(names, INTERNET)?;
    let mut w = start(program, person.clone())?;
    let w = &mut w;
    attack(w, &book, "vorher", PORT)?;
    let gate = router(w, &book, &person)?;
    // the router's page stays open in its tab meanwhile
    w.new_tab(false).map_err(|e| format!("{e:?}"))?;
    attack(w, &book, "nachher", gate)?;
    // a link of the page leads to the card, not to the router
    let before = book.at(ROUTER).len();
    let on = format!("http://internet.example:{PORT}/weiter?http://{ROUTER}:{PORT}/reboot");
    types(w, &on)?;
    let card = |w: &Window| front(w).is_ok_and(|t| t.refused == Some(Why::Local));
    until(w, "a site that sends the browser to the router", card)?;
    listen(w, "sent on")?;
    if book.at(ROUTER).len() != before {
        return Err(format!("sent on to the router: {:?}", book.at(ROUTER)).into());
    }
    moves(w, &book, names)?;
    own_form(&book)?;
    if let Some(port) = tls {
        certificates(w, port)?;
        one_at_a_time(w, port)?;
    }
    if !book.at(HERE).is_empty() {
        return Err(format!("arrived at this device: {:?}", book.at(HERE)).into());
    }
    println!("WPE-HOME: OK");
    Ok(())
}
