//! The tool against the practice target, with the real cell in its own process: it finds what is
//! wrong there and nothing where nothing is wrong, it goes nowhere the approval does not lead,
//! and it ends when it has to.

#[path = "common/target.rs"]
mod target;

use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use target::{speak, Kind, Target};
use ultar_apptestd::run::{conduct, gate, Order, Shared};
use ultar_apptestd::wire::{App, Reach};
use ultar_bus::messages::apptest::{End, Finding, Weight};
use ultar_bus::TextArg;
use ultar_prueffreigabe::{Draft, Net, Target as Allowed};

const OWN: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const CODE: &str = "ultar-0123456789";

/// The program of the cell.
fn cell() -> PathBuf {
    env!("CARGO_BIN_EXE_ultar-apptest-cell").into()
}

/// The approval for the target at `addr` (and `more` ports), as if it were reached from `reach`.
fn order(addr: SocketAddr, more: &[u16], reach: Reach, (rate, requests): (u32, u32)) -> Order {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let own = std::iter::once(addr.port());
    let ports: Vec<u16> = own.chain(more.iter().copied()).collect();
    let host = addr.ip().to_string();
    let draft = Draft {
        targets: vec![Allowed {
            nets: vec![Net::parse(&host).unwrap()],
            host: host.clone(),
            ports: ports.iter().map(|p| *p..=*p).collect(),
        }],
        rate,
        requests,
        minutes: 1,
    };
    let number = NEXT.fetch_add(1, Ordering::SeqCst);
    let name = format!("apptest-tool-{}-{number}", std::process::id());
    Order {
        grant: draft.check().unwrap(),
        apps: vec![App {
            host,
            port: addr.port(),
            secure: false,
            ports,
            reach,
            code: CODE.into(),
        }],
        cell: cell(),
        journal: std::env::temp_dir().join(name),
        patience: Duration::from_secs(20),
    }
}

/// Runs `order` to its end.
fn run(order: Order) -> (End, Shared) {
    let shared: Arc<Mutex<Shared>> = Arc::default();
    let journal = order.journal.clone();
    let gate = gate(&order, &shared).unwrap();
    let end = conduct(order, gate, &shared, &|| {});
    let _ = std::fs::remove_file(journal);
    let shared = std::mem::take(&mut *shared.lock().unwrap());
    (end, shared)
}

/// What was found, as `key place|words`, without the open ports.
fn found(shared: &Shared) -> Vec<String> {
    let line = |f: &Finding| {
        let words = f.what.args.iter().map(|a| match a {
            TextArg::Verbatim(s) | TextArg::Key(s) => s.clone(),
            TextArg::Number(n) => n.to_string(),
        });
        let words: Vec<String> = words.collect();
        let path = f
            .place
            .split_once("//")
            .and_then(|(_, p)| p.split_once('/'));
        let path = path.map_or(String::new(), |(_, path)| format!(" /{path}"));
        let key = f.what.key.trim_start_matches("apptest.found.");
        format!("{key}{path} {}", words.join("; "))
            .trim_end()
            .to_owned()
    };
    shared
        .findings
        .iter()
        .map(line)
        .filter(|l| !l.starts_with("port "))
        .collect()
}

const ALL_HEADERS: &str = "Content-Security-Policy, X-Content-Type-Options, X-Frame-Options, \
                           Referrer-Policy";

#[test]
fn it_finds_what_is_wrong_and_nothing_where_nothing_is() {
    let weak = Target::start((OWN, 0), Kind::Weak);
    let (end, shared) = run(order(weak.addr, &[], Reach::Own, (50, 200)));
    assert_eq!(end, End::Done);
    let headers = format!("headers / {ALL_HEADERS}");
    let expected = [
        "cookie / session; HttpOnly, SameSite",
        &headers,
        "version Practice/1.2.3",
        "cors /",
        "trace /",
        "exposed /.env /.env",
        "exposed /.git/HEAD /.git/HEAD",
        "listing /uploads/",
        "details /ultar-test-missing",
    ];
    assert_eq!(found(&shared), expected);
    // only requests that change nothing, and one connection a request
    let asked = weak.asked();
    let harmless = |l: &String| l.starts_with("GET ") || l == "TRACE / HTTP/1.1";
    assert!(asked.iter().all(harmless), "{asked:?}");
    assert!(
        shared.sent as usize <= asked.len() + 2,
        "{} {}",
        shared.sent,
        asked.len()
    );
    // from another computer: the password field without encryption matters most
    let (_, shared) = run(order(weak.addr, &[], Reach::Private, (50, 200)));
    let plain = |f: &&Finding| f.what.key == "apptest.found.password_plain";
    let plain = shared
        .findings
        .iter()
        .find(plain)
        .expect("the password field");
    assert_eq!(plain.weight, Weight::Medium);

    let good = Target::start((OWN, 0), Kind::Good);
    let (end, shared) = run(order(good.addr, &[], Reach::Own, (50, 200)));
    assert_eq!((end, found(&shared)), (End::Done, vec![]));
}

#[test]
fn it_names_what_answers_on_the_other_confirmed_ports() {
    let web = Target::start((OWN, 0), Kind::Good);
    let store = Target::start((OWN, 0), Kind::Greets(b"\x4a\0\0\0\x0a8.0.36"));
    let free = std::net::TcpListener::bind((OWN, 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let more = [store.addr.port(), free.port()];
    let (end, shared) = run(order(web.addr, &more, Reach::Private, (50, 200)));
    assert_eq!(end, End::Done);
    let port = store.addr.port();
    let found = found(&shared);
    assert!(
        found.contains(&format!("service {port}; MySQL/MariaDB")),
        "{found:?}"
    );
    // the closed port is no finding, and the address' own that answers nothing is one
    assert!(
        !found.iter().any(|l| l.contains(&free.port().to_string())),
        "{found:?}"
    );
    let (_, shared) = run(order(free, &[], Reach::Own, (50, 200)));
    let silent = &shared.findings[0].what;
    assert_eq!(
        (shared.findings.len(), &*silent.key),
        (1, "apptest.found.silent")
    );
}

#[test]
fn it_never_leaves_what_was_confirmed() {
    let other = Target::start((OWN, 0), Kind::Weak);
    let leads = Target::start((OWN, 0), Kind::Leads(other.url()));
    let (end, shared) = run(order(leads.addr, &[], Reach::Own, (50, 200)));
    assert_eq!(end, End::Done);
    let leads_out = format!("leads_out / {}", other.url());
    assert_eq!(found(&shared), [leads_out]);
    assert!(other.asked().is_empty(), "{:?}", other.asked());
    let refused = shared
        .journal
        .iter()
        .filter(|l| l.decision.key == "apptest.went.port");
    assert_eq!(refused.count(), 1, "the refusal is written down");
}

#[test]
fn on_the_internet_nothing_is_tested_before_the_code_is_there() {
    let foreign = Target::start((OWN, 0), Kind::Weak);
    let more = Target::start((OWN, 0), Kind::Mute);
    let ports = [more.addr.port()];
    let (end, shared) = run(order(foreign.addr, &ports, Reach::Internet, (50, 200)));
    assert_eq!(end, End::Done);
    assert_eq!(
        foreign.asked(),
        ["GET /.well-known/ultar-test.txt HTTP/1.1"]
    );
    assert_eq!(
        (found(&shared), shared.sent),
        (vec!["unproven".to_owned()], 1)
    );
    let advice = &shared.findings[0].advice;
    let words = ["/.well-known/ultar-test.txt", CODE].map(|w| TextArg::Verbatim(w.into()));
    assert_eq!(advice.args, words, "the person learns what to put there");
    // the code of somebody else is none
    let wrong = Target::start((OWN, 0), Kind::Shows("ultar-9999".into()));
    let (_, shared) = run(order(wrong.addr, &[], Reach::Internet, (50, 200)));
    assert_eq!(
        (found(&shared), wrong.asked().len()),
        (vec!["unproven".to_owned()], 1)
    );
    let mine = Target::start((OWN, 0), Kind::Shows(CODE.into()));
    let (_, shared) = run(order(mine.addr, &[], Reach::Internet, (50, 200)));
    assert!(mine.asked().len() > 10, "{:?}", mine.asked());
    assert!(!found(&shared).contains(&"unproven".to_owned()));
}

#[test]
fn it_ends_at_once_when_stopped_and_when_the_requests_are_used_up() {
    let good = Target::start((OWN, 0), Kind::Good);
    let (end, shared) = run(order(good.addr, &[], Reach::Own, (50, 4)));
    assert_eq!((end, shared.sent), (End::UsedUp, 4));
    assert!(good.asked().len() <= 4);
    // the pace holds: eleven requests at five a second take two seconds
    let paced = Target::start((OWN, 0), Kind::Good);
    let began = Instant::now();
    let (end, _) = run(order(paced.addr, &[], Reach::Own, (5, 11)));
    assert_eq!(end, End::UsedUp);
    assert!(
        began.elapsed() >= Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
    // a server that never answers, and somebody presses "Stop"
    let mute = Target::start((OWN, 0), Kind::Mute);
    let order = order(mute.addr, &[], Reach::Own, (50, 200));
    let shared: Arc<Mutex<Shared>> = Arc::default();
    let gate = gate(&order, &shared).unwrap();
    let (stop, journal) = (gate.stop(), order.journal.clone());
    let kept = std::fs::metadata(&journal).unwrap();
    assert_eq!(kept.permissions().mode() & 0o777, 0o600);
    let stopping = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        stop.now();
        Instant::now()
    });
    let end = conduct(order, gate, &shared, &|| {});
    let after = stopping.join().unwrap().elapsed();
    assert_eq!(end, End::Stopped);
    assert!(after < Duration::from_secs(1), "{after:?}");
    let text = std::fs::read_to_string(&journal).unwrap();
    assert!(text.lines().last().unwrap().ends_with("stopped"), "{text}");
    std::fs::remove_file(journal).unwrap();
}

#[test]
fn a_cell_that_is_none_ends_the_test() {
    let good = Target::start((OWN, 0), Kind::Good);
    // one that ends, one that says nothing, none at all
    for program in ["/bin/true", "/bin/cat", "/nowhere"] {
        let mut order = order(good.addr, &[], Reach::Own, (50, 200));
        order.cell = program.into();
        order.patience = Duration::from_secs(1);
        assert_eq!(run(order).0, End::Failed, "{program}");
    }
    assert!(good.asked().is_empty());
}

/// A target behind TLS with a certificate of its own making.
fn encrypted() -> Target {
    let made = rcgen::generate_simple_self_signed(vec!["shop.test".to_owned()]).unwrap();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(made.key_pair.serialize_der()));
    let provider = Arc::new(rustls_graviola::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![made.cert.der().clone()], key)
        .unwrap();
    let config = Arc::new(config);
    Target::with((OWN, 0), move |stream, asked| {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let tls = rustls::ServerConnection::new(config.clone()).unwrap();
        let mut way = rustls::StreamOwned::new(tls, stream);
        speak(&mut way, &Kind::Weak, asked);
        way.conn.send_close_notify();
        let _ = way.conn.complete_io(&mut way.sock);
    })
}

#[test]
fn it_looks_inside_tls_and_judges_the_certificate() {
    if !ultar_svckit::cpu::runs_graviola() {
        return;
    }
    let shop = encrypted();
    let mut order = order(shop.addr, &[], Reach::Private, (50, 200));
    order.apps[0].secure = true;
    let (end, shared) = run(order);
    assert_eq!(end, End::Done);
    let found = found(&shared);
    for line in [
        "cert_issuer",
        "cookie / session; Secure, HttpOnly, SameSite",
        "exposed /.env /.env",
    ] {
        assert!(found.contains(&line.to_owned()), "{line}: {found:?}");
    }
    let headers = format!("headers / Strict-Transport-Security, {ALL_HEADERS}");
    assert!(found.contains(&headers), "{found:?}");
    assert!(
        !found.iter().any(|l| l.contains("plain") || l == "tls"),
        "{found:?}"
    );
    let place = &shared
        .findings
        .iter()
        .find(|f| f.weight == Weight::High)
        .unwrap()
        .place;
    assert!(place.starts_with("https://127.0.0.1:"), "{place}");
}

#[test]
fn an_address_for_https_without_tls_says_so() {
    let plain = Target::start((OWN, 0), Kind::Good);
    let mut order = order(plain.addr, &[], Reach::Private, (50, 200));
    order.apps[0].secure = true;
    let (_, shared) = run(order);
    let found = found(&shared);
    assert!(
        found.contains(&"tls".to_owned()) && found.contains(&"plain /".to_owned()),
        "{found:?}"
    );
}
