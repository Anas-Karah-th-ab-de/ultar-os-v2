//! The real `ultar-printd` behind the real broker, with a system dialog that answers as the
//! test says and an IPP printer on this device (allowed for tests only) that can be reached in
//! the clear, encrypted, or both ways.
//!
//! `tests/fixtures/tls/`: self-signed certificates with their private keys, made for these
//! tests (ECDSA P-256 and RSA 2048, valid until 2126). They protect nothing.
#![allow(dead_code)]

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::print::{
    AddOutcome, AddPrinter, AskPrint, Connection, Format, PrintAnswer, PrintJob, PrintJobReply,
    PrintOutcome,
};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_print::ipp::{self, tag};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

pub const POLICY: &str = r#"
[[rule]]
identity = "system.printd"
register = ["print"]
call = ["sysdialog.print", "settings.get"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "app.pdf"
call = ["print.printers", "print.add", "print.remove", "print.print"]
pass_fd = ["print.print"]

[[rule]]
identity = "app.other"
call = []
"#;

pub const IDS: [&str; 5] = [
    "system.printd",
    "system.settingsd",
    "system.sysdialog",
    "app.pdf",
    "app.other",
];

/// What the printer got: the operation, the request's attributes and the document.
pub type Got = (u16, ipp::Response, Vec<u8>);

/// A request's body, chunked or with a length.
pub fn body(r: &mut impl BufRead) -> Vec<u8> {
    let mut length = None;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = Some(v.trim().parse::<usize>().unwrap());
        }
        chunked |= lower == "transfer-encoding: chunked";
    }
    let mut out = Vec::new();
    if !chunked {
        out.resize(length.unwrap_or(0), 0);
        r.read_exact(&mut out).unwrap();
        return out;
    }
    loop {
        let mut size = String::new();
        r.read_line(&mut size).unwrap();
        let n = usize::from_str_radix(size.trim(), 16).unwrap();
        let mut piece = vec![0; n + 2];
        r.read_exact(&mut piece).unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&piece[..n]);
    }
}

pub fn answer(id: u32, attrs: &[(u8, &str, &[u8])]) -> Vec<u8> {
    let mut a = vec![1, 1, 0, 0];
    a.extend_from_slice(&id.to_be_bytes());
    a.push(tag::OPERATION);
    for (t, name, value) in [(tag::CHARSET, "attributes-charset", &b"utf-8"[..])]
        .iter()
        .chain(attrs)
    {
        a.push(*t);
        a.extend_from_slice(&(name.len() as u16).to_be_bytes());
        a.extend_from_slice(name.as_bytes());
        a.extend_from_slice(&(value.len() as u16).to_be_bytes());
        a.extend_from_slice(value);
    }
    a.push(tag::END);
    a
}

/// How the test printer can be reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    /// In the clear only (it says nothing about encryption).
    Open,
    /// Both ways at one port, and it says so, as printers of today do.
    Both,
    /// Encrypted only: whoever comes in the clear is sent away.
    Encrypted,
}

/// A throw-away certificate of `tests/fixtures/tls` with its key.
pub fn certified(cert: &str, key: &str) -> Arc<CertifiedKey> {
    let read = |name: String| {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tls");
        std::fs::read(format!("{dir}/{name}")).unwrap()
    };
    let chain = CertificateDer::from_pem_slice(&read(format!("{cert}.pem"))).unwrap();
    let key = PrivateKeyDer::from_pem_slice(&read(format!("{key}.key.pem"))).unwrap();
    let provider = rustls_graviola::default_provider();
    let key = provider.key_provider.load_private_key(key).unwrap();
    // (the certificate and the key need not belong together: that is a printer's double)
    Arc::new(CertifiedKey::new(vec![chain], key))
}

#[derive(Debug)]
struct Shows(Arc<Mutex<Arc<CertifiedKey>>>);

impl ResolvesServerCert for Shows {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.lock().unwrap().clone())
    }
}

/// An IPP Everywhere printer on 127.0.0.1: answers what it takes and takes every job (job 7).
pub struct Partner {
    /// Its address in the clear.
    pub address: String,
    /// Every request that arrived.
    pub got: mpsc::Receiver<Got>,
    /// Whether each of them came encrypted.
    pub ways: Arc<Mutex<Vec<bool>>>,
    /// The certificate it shows now.
    pub shows: Arc<Mutex<Arc<CertifiedKey>>>,
    /// How it can be reached now.
    pub reach: Arc<Mutex<Reach>>,
}

impl Partner {
    pub fn start(reach: Reach) -> Partner {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let place = format!("{}/ipp/print", listener.local_addr().unwrap());
        let (tx, got) = mpsc::channel();
        let shows = Arc::new(Mutex::new(certified("printer", "printer")));
        let partner = Partner {
            address: format!("ipp://{place}"),
            got,
            ways: Arc::default(),
            shows: shows.clone(),
            reach: Arc::new(Mutex::new(reach)),
        };
        let (ways, reach) = (partner.ways.clone(), partner.reach.clone());
        let provider = Arc::new(rustls_graviola::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(Shows(shows)));
        let config = Arc::new(config);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut first = [0u8; 1];
                let hello = stream.peek(&mut first).is_ok_and(|n| n == 1) && first[0] == 0x16;
                let reach = *reach.lock().unwrap();
                let taken = match (reach, hello) {
                    (Reach::Open, true) | (Reach::Encrypted, false) => None,
                    (_, true) => {
                        let conn = rustls::ServerConnection::new(config.clone()).unwrap();
                        let mut secure = rustls::StreamOwned::new(conn, stream);
                        let taken = serve(&mut secure, &place, reach);
                        secure.conn.send_close_notify();
                        let _ = secure.flush();
                        taken
                    }
                    (_, false) => serve(&mut &stream, &place, reach),
                };
                if let Some(request) = taken {
                    ways.lock().unwrap().push(hello);
                    let _ = tx.send(request);
                }
            }
        });
        partner
    }
}

/// Takes one request and answers it; `None` when the other side broke off before it was whole.
fn serve(stream: &mut (impl Read + Write), place: &str, reach: Reach) -> Option<Got> {
    let mut r = BufReader::new(&mut *stream);
    let mut request_line = String::new();
    r.read_line(&mut request_line).ok()?;
    if request_line.is_empty() {
        return None;
    }
    assert!(request_line.starts_with("POST /ipp/print HTTP/1.1"));
    let bytes = body(&mut r);
    drop(r);
    let (request, data) = ipp::parse_with_rest(&bytes).unwrap();
    let op = request.status;
    let reply = if op == ipp::GET_PRINTER_ATTRIBUTES {
        let (open, encrypted) = (format!("ipp://{place}"), format!("ipps://{place}"));
        let mut attrs: Vec<(u8, &str, &[u8])> = vec![
            (tag::NAME, "printer-info", b"Test Drucker"),
            (tag::MIME, "document-format-supported", b"application/pdf"),
            (tag::MIME, "", b"image/pwg-raster"),
            (tag::BOOLEAN, "color-supported", &[0]),
            (tag::KEYWORD, "sides-supported", b"two-sided-long-edge"),
            (
                tag::RESOLUTION,
                "pwg-raster-document-resolution-supported",
                &[0, 0, 1, 44, 0, 0, 1, 44, 3],
            ),
        ];
        if reach != Reach::Open {
            attrs.push((tag::URI, "printer-uri-supported", open.as_bytes()));
            attrs.push((tag::URI, "", encrypted.as_bytes()));
            attrs.push((tag::KEYWORD, "uri-security-supported", b"none"));
            attrs.push((tag::KEYWORD, "", b"tls"));
            attrs.push((tag::BOOLEAN, "page-ranges-supported", &[1]));
            attrs.push((tag::KEYWORD, "pwg-raster-document-sheet-back", b"rotated"));
        }
        answer(request.id, &attrs)
    } else {
        answer(request.id, &[(tag::INTEGER, "job-id", &[0, 0, 0, 7])])
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\n\r\n",
        reply.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply);
    let _ = stream.flush();
    Some((op, request, data.to_vec()))
}

pub struct Rig {
    pub world: World,
    pub daemon: Daemon,
    pub asked: mpsc::Receiver<AskPrint>,
    /// The person's answer to every question.
    pub accept: Arc<AtomicBool>,
    /// The person's answer when the printer shows another key.
    pub trust: Arc<AtomicBool>,
}

pub fn rig(tag: &str) -> Rig {
    let world = World::new(tag, POLICY, &IDS);
    let accept = Arc::new(AtomicBool::new(false));
    let trust = Arc::new(AtomicBool::new(false));
    let (tx, asked) = mpsc::channel();
    let (answer, trusts) = (accept.clone(), trust.clone());
    world.serve("system.sysdialog", "sysdialog", move |request| {
        if let Ok(question) = request.decode::<AskPrint>() {
            let by = match question.connection {
                Connection::NewKey => &trusts,
                _ => &answer,
            };
            let accept = by.load(Ordering::SeqCst);
            let _ = tx.send(question);
            let _ = request.reply(&PrintAnswer { accept });
        }
    });
    let dir = world.subdir("print");
    let daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-printd"),
        "system.printd",
        &["--dir", dir.to_str().unwrap(), "--allow-loopback", "yes"],
    );
    Rig {
        world,
        daemon,
        asked,
        accept,
        trust,
    }
}

pub fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(70));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

pub fn add(client: &Client, address: &str) -> AddOutcome {
    let add = AddPrinter {
        address: address.into(),
    };
    call(client, &add).unwrap().outcome
}

/// Prints `data` through a pipe, as the reader does.
pub fn print(client: &Client, job: &PrintJob, data: &'static [u8]) -> PrintOutcome {
    let (reader, mut writer) = std::io::pipe().unwrap();
    let feed = std::thread::spawn(move || {
        let _ = writer.write_all(data);
    });
    let reply: Result<(PrintJobReply, _), _> =
        client.call_with_fds(job, &[reader.as_fd()], Duration::from_secs(70));
    drop(reader);
    feed.join().unwrap();
    reply.unwrap().0.outcome
}

pub fn job(printer: u32) -> PrintJob {
    PrintJob {
        printer,
        document: "Brief.pdf".into(),
        format: Format::Pdf,
        pages: 2,
        copies: 2,
        color: true,
        duplex: true,
        short_edge: false,
        ranges: Vec::new(),
    }
}
