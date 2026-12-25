//! The tool, in the process of its own (`ultar-apptest-cell`): first the code of an application
//! on the internet, then each confirmed port – who answers there – and the pages of each web
//! server ([`web`]). It only ever sends requests that change nothing (`GET`, `OPTIONS`,
//! `TRACE`), tries no password and uses no hole; it reports kinds of findings, never contents.

pub mod http;
pub mod link;
mod tls;
mod web;

use crate::wire::{App, Ask, Cert, Found, Reach, Reply, Service, What};
use http::{Page, Request};
use link::{Answer, Came, Link, Over, Wire};
use std::io::{Read, Write};
use ultar_bus::messages::apptest::PROOF_PATH;

/// How long a server may take to greet first.
const GREETING_MS: u32 = 500;
/// How long an answer may take.
const ANSWER_MS: u32 = 5_000;

/// How a port speaks.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Speaks {
    /// HTTP; over TLS, with this problem of the certificate.
    Web { secure: bool, cert: Option<Cert> },
    /// Something else, as it greeted or as its number says.
    Other(Service),
}

/// Who greets like this.
fn greets(bytes: &[u8]) -> Option<Service> {
    let begins = |with: &str| bytes.starts_with(with.as_bytes());
    if begins("SSH-") {
        Some(Service::Ssh)
    } else if begins("RFB ") {
        Some(Service::Desktop)
    } else if begins("220") {
        let text = String::from_utf8_lossy(bytes).to_ascii_uppercase();
        let ftp = text.contains("FTP");
        Some(if ftp { Service::Ftp } else { Service::Mail })
    } else if begins("* OK") || begins("+OK") {
        Some(Service::Mail)
    } else if bytes.len() > 5 && bytes[3] == 0 && bytes[4] == 10 {
        // the handshake packet of MySQL and MariaDB, protocol 10
        Some(Service::MySql)
    } else if begins("\u{ff}") || bytes.first() == Some(&0xff) {
        Some(Service::Telnet)
    } else {
        None
    }
}

/// The host as a request names it.
fn host_of(app: &App, port: u16, secure: bool) -> String {
    let host = if app.host.contains(':') {
        format!("[{}]", app.host)
    } else {
        app.host.clone()
    };
    match (port, secure) {
        (80, false) | (443, true) => host,
        _ => format!("{host}:{port}"),
    }
}

/// The tool at work.
struct Tester<S> {
    link: Link<S>,
}

/// One application under test.
struct At<'a> {
    number: u16,
    app: &'a App,
    port: u16,
    secure: bool,
}

impl At<'_> {
    fn found(&self, path: &str, what: What) -> Found {
        Found {
            app: self.number,
            port: self.port,
            secure: self.secure,
            path: path.to_owned(),
            what,
        }
    }
}

impl<S: Read + Write> Tester<S> {
    /// One request on a connection of its own; `None`: no answer, or no HTTP. The connection of
    /// an answer that leads elsewhere stays, until the gate was asked about it ([`Ask::Follow`])
    /// or the next one opens.
    fn fetch(&mut self, at: &At<'_>, ask: (&str, &str, Option<(&str, &str)>)) -> Fetched {
        if self.link.open(&at.app.host, at.port)? != Answer::Open {
            return Ok(None);
        }
        let host = host_of(at.app, at.port, at.secure);
        let request = Request {
            method: ask.0,
            host: &host,
            path: ask.1,
            extra: ask.2,
        };
        let (page, over) = talk(&mut self.link, at, &request);
        if over {
            return Err(Over);
        }
        let page = page.map(|(page, _)| page);
        if page.as_ref().is_none_or(|p| p.leads_to().is_none()) {
            self.link.say(&Ask::Close)?;
        }
        Ok(page)
    }

    fn get(&mut self, at: &At<'_>, path: &str) -> Fetched {
        self.fetch(at, ("GET", path, None))
    }

    /// Whether the application shows the person's code at its own address.
    fn proven(&mut self, at: &At<'_>) -> Result<bool, Over> {
        let page = self.get(at, PROOF_PATH)?;
        let shown = |p: Page| p.status == 200 && p.text().trim() == at.app.code;
        let shown = page.is_some_and(shown);
        self.link.say(&if shown {
            Ask::Proven(at.number)
        } else {
            Ask::Found(at.found("", What::Unproven))
        })?;
        Ok(shown)
    }

    /// How an open port speaks: it greets, or it is asked for a page – first the way its
    /// address or its number says, then the other.
    fn speaks(&mut self, at: &At<'_>) -> Result<Speaks, Over> {
        if let Came::Bytes(greeting) = self.link.read(GREETING_MS)? {
            let known = greets(&greeting).unwrap_or(Service::of_port(at.port));
            return Ok(Speaks::Other(known));
        }
        let first = at.secure || matches!(at.port, 443 | 8443);
        for secure in [first, !first] {
            let at = At { secure, ..*at };
            if secure && !tls::possible() {
                continue;
            }
            if self.link.open(&at.app.host, at.port)? != Answer::Open {
                continue;
            }
            let host = host_of(at.app, at.port, secure);
            let request = Request {
                method: "GET",
                host: &host,
                path: "/",
                extra: None,
            };
            let (page, over) = talk(&mut self.link, &at, &request);
            if over {
                return Err(Over);
            }
            self.link.say(&Ask::Close)?;
            // a web server for TLS answers a plain request with a complaint, not with a page
            let asks_for_tls = |p: &Page| !secure && p.status == 400 && p.holds("https");
            if let Some((_, cert)) = page.filter(|(p, _)| !asks_for_tls(p)) {
                return Ok(Speaks::Web { secure, cert });
            }
        }
        Ok(Speaks::Other(Service::of_port(at.port)))
    }

    /// One confirmed port.
    fn port(&mut self, at: At<'_>) -> Result<(), Over> {
        let own = at.port == at.app.port;
        if self.link.open(&at.app.host, at.port)? != Answer::Open {
            return match own {
                true => self.link.found(at.found("", What::Silent)),
                false => Ok(()),
            };
        }
        match self.speaks(&at)? {
            Speaks::Other(service) => self.link.found(at.found("", What::Port(service))),
            Speaks::Web { secure, cert } => {
                self.link.found(at.found("", What::Port(Service::Web)))?;
                if own && at.app.secure && !secure {
                    self.link.found(at.found("", What::NoTls))?;
                }
                let at = At { secure, ..at };
                if let Some(cert) = cert {
                    self.link.found(at.found("", What::Cert(cert)))?;
                }
                self.web(&at)
            }
        }
    }

    fn app(&mut self, number: u16, app: &App) -> Result<(), Over> {
        let at = |port| At {
            number,
            app,
            port,
            secure: app.secure && port == app.port,
        };
        if app.reach == Reach::Internet && !self.proven(&at(app.port))? {
            return Ok(());
        }
        app.ports.iter().try_for_each(|port| self.port(at(*port)))
    }
}

/// An answer, no answer, or the end of the test.
type Fetched = Result<Option<Page>, Over>;

/// Sends `request` over the open connection, inside TLS when `at` says so: the answer with the
/// problem of the certificate, and whether the test ended meanwhile.
fn talk<S: Read + Write>(
    link: &mut Link<S>,
    at: &At<'_>,
    request: &Request<'_>,
) -> (Option<(Page, Option<Cert>)>, bool) {
    let mut way = Wire::new(link, ANSWER_MS);
    if !at.secure {
        let page = http::fetch(&mut way, request);
        return (page.map(|page| (page, None)), way.over);
    }
    match tls::enter(way, &at.app.host) {
        Ok((mut inside, cert)) => {
            let page = http::fetch(&mut inside, request);
            (page.map(|page| (page, cert)), inside.sock.over)
        }
        Err(way) => (None, way.over),
    }
}

/// Does what the service hands over on `socket`, to the end.
pub fn run<S: Read + Write>(socket: S) -> Result<(), Over> {
    let mut link = Link::new(socket);
    let Reply::Job(apps) = link.hear()? else {
        return Err(Over);
    };
    let mut tester = Tester { link };
    for (number, app) in (0u16..).zip(&apps) {
        tester.app(number, app)?;
    }
    tester.link.say(&Ask::Done)
}

/// Gives up everything this process does not need, before it reads a word from outside. An
/// error: a step the kernel must know failed, nothing may be read.
pub fn harden() -> Result<(), ultar_sys::Errno> {
    use ultar_sys::Resource;
    let _ = ultar_sys::set_umask(0o077);
    ultar_sys::set_no_new_privileges()?;
    // the Ultar kernel: no right, no internet socket (Linux knows neither: only tests run there)
    if ultar_sys::ultar_rights().is_ok() {
        ultar_sys::ultar_drop_rights(u64::MAX)?;
        ultar_sys::ultar_net_off()?;
        if ultar_sys::ultar_net_is_off() != Ok(true) {
            return Err(ultar_sys::Errno(0));
        }
    }
    ultar_sys::seccomp::refuse_dangerous_calls()?;
    let _ = ultar_sys::set_limit(Resource::Core, 0, 0);
    let _ = ultar_sys::set_limit(Resource::AddressSpace, 256 << 20, 256 << 20);
    let _ = ultar_sys::set_limit(Resource::OpenFiles, 8, 8);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_greeting_names_the_service() {
        for (bytes, service) in [
            (b"SSH-2.0-OpenSSH_9.6".as_slice(), Service::Ssh),
            (b"220 ftp.test FTP ready", Service::Ftp),
            (b"220 mail.test ESMTP", Service::Mail),
            (b"* OK IMAP4", Service::Mail),
            (b"RFB 003.008\n", Service::Desktop),
            (b"\x4a\0\0\0\x0a8.0.36", Service::MySql),
            (b"\xff\xfd\x18", Service::Telnet),
        ] {
            assert_eq!(greets(bytes), Some(service), "{bytes:?}");
        }
        assert_eq!(greets(b"hello"), None);
    }

    #[test]
    fn the_host_is_named_as_a_browser_names_it() {
        let mut app = App {
            host: "shop.test".into(),
            port: 443,
            secure: true,
            ports: vec![443],
            reach: Reach::Own,
            code: String::new(),
        };
        assert_eq!(host_of(&app, 443, true), "shop.test");
        assert_eq!(host_of(&app, 443, false), "shop.test:443");
        app.host = "::1".into();
        assert_eq!(host_of(&app, 81, false), "[::1]:81");
    }
}
