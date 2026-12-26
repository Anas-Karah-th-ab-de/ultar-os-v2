//! Who gets through the gate of one address in the home network, and that the gate of the
//! internet lets nobody into it, whatever the person allowed.

use super::super::{pages::Pages, sites::Why, Gate, Socks};
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddrV4, TcpListener};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;
use std::time::Instant;

const ROUTER: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 1);
const STORE: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 2);
const SELF: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 9);
const INTERNET: Ipv4Addr = Ipv4Addr::new(93, 184, 215, 14);
/// In IPv6 the same devices have public addresses, the first half is the house's own.
const ROUTER6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0x77, 0, 0, 0, 0, 1);
const STORE6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0x77, 0, 0, 0, 0, 2);
const SELF6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0x77, 0, 0, 0, 0, 9);
/// Another house, or a site of the internet.
const FAR6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0x78, 0, 0, 0, 0, 1);

/// A home network of the test: every device in it is one listener here, the names lead where the
/// test says, and what was connected to is remembered.
struct House {
    names: Mutex<Vec<(&'static str, IpAddr)>>,
    device: SocketAddr,
    went: Mutex<Vec<SocketAddr>>,
    /// This device's own public address.
    own: Mutex<Ipv6Addr>,
}

impl House {
    /// `router.example` is the router, `store.example` the store of files.
    fn new() -> Arc<House> {
        let device = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let house = House::of(device.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut client in device.incoming().flatten() {
                let mut asked = [0u8; 1024];
                let _ = client.read(&mut asked);
                let _ = client.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\ndevice");
            }
        });
        house
    }

    /// The same with the listener `device` for every device in it.
    fn of(device: SocketAddr) -> Arc<House> {
        let names = vec![
            ("router.example", ROUTER.into()),
            ("store.example", STORE.into()),
            ("internet.example", INTERNET.into()),
        ];
        Arc::new(House {
            names: Mutex::new(names),
            device,
            went: Mutex::default(),
            own: Mutex::new(SELF6),
        })
    }

    /// From now on `name` leads to `ip` alone.
    fn leads(&self, name: &'static str, ip: impl Into<IpAddr>) {
        self.names.lock().unwrap().retain(|(n, _)| *n != name);
        self.leads_also(name, ip);
    }

    /// `name` leads to `ip`, too.
    fn leads_also(&self, name: &'static str, ip: impl Into<IpAddr>) {
        self.names.lock().unwrap().push((name, ip.into()));
    }

    fn went(&self) -> Vec<String> {
        let went = std::mem::take(&mut *self.went.lock().unwrap());
        went.iter().map(SocketAddr::to_string).collect()
    }

    fn gate(self: &Arc<House>, ip: impl Into<IpAddr>) -> Gate {
        let home = Home::new(ip.into(), self.clone()).unwrap();
        Gate::start_home(home, Pages::default()).unwrap()
    }
}

impl Net for House {
    fn look_up(&self, host: &str) -> Vec<IpAddr> {
        let names = self.names.lock().unwrap();
        let found = names.iter().filter(|(n, _)| *n == host);
        found.map(|(_, ip)| *ip).collect()
    }

    fn is_own(&self, ip: IpAddr) -> bool {
        ip.is_loopback() || ip == SELF || ip == *self.own.lock().unwrap()
    }

    fn is_near(&self, ip: IpAddr) -> bool {
        same_network(IpAddr::V6(*self.own.lock().unwrap()), ip)
    }

    fn connect(&self, to: SocketAddr) -> io::Result<TcpStream> {
        self.went.lock().unwrap().push(to);
        TcpStream::connect(self.device)
    }
}

/// The status of the answer at `gate` to a request with this first line.
fn ask(gate: SocketAddrV4, line: &str) -> String {
    let mut stream = TcpStream::connect(gate).unwrap();
    let wait = Some(Duration::from_secs(20));
    stream.set_read_timeout(wait).unwrap();
    write!(stream, "{line} HTTP/1.1\r\n\r\n").unwrap();
    let mut answer = [0u8; 12];
    stream.read_exact(&mut answer).unwrap();
    let answer = String::from_utf8_lossy(&answer).into_owned();
    answer.trim_start_matches("HTTP/1.1 ").to_owned()
}

#[test]
fn the_allowed_address_is_reached_on_every_port_and_by_its_name() {
    let house = House::new();
    let gate = house.gate(ROUTER);
    for line in [
        "GET http://192.168.0.1/",
        "GET http://router.example:8080/status?x=1",
        "CONNECT 192.168.0.1:443",
        "CONNECT router.example:8443",
        // an address in another spelling is the same one
        "GET http://[::ffff:192.168.0.1]/",
    ] {
        assert_eq!(ask(gate.addr(), line), "200", "{line}");
    }
    let went = [
        "192.168.0.1:80",
        "192.168.0.1:8080",
        "192.168.0.1:443",
        "192.168.0.1:8443",
        "192.168.0.1:80",
    ];
    assert_eq!(house.went(), went);
}

#[test]
fn nothing_else_is_reached_through_it() {
    let house = House::new();
    let gate = house.gate(ROUTER);
    let begin = Instant::now();
    for line in [
        // another device of the home network, by address and by name
        "GET http://192.168.0.2/",
        "GET http://store.example/",
        "CONNECT 192.168.0.2:443",
        "CONNECT store.example:443",
        // this device
        "GET http://127.0.0.1:8096/",
        "GET http://192.168.0.9/",
        "GET http://[::1]/",
        "GET http://localhost/",
        // the internet: a page of the home network tells it nothing
        "GET http://internet.example/",
        "CONNECT internet.example:443",
        "CONNECT 93.184.215.14:443",
        // a name nobody knows
        "GET http://nobody.example/",
    ] {
        assert_eq!(ask(gate.addr(), line), "403", "{line}");
    }
    assert_eq!(house.went(), [""; 0], "not one connection was tried");
    let why = gate.sites().why("store.example", begin);
    assert_eq!(why, Some(Why::Local));
}

/// The name that was allowed leads elsewhere from one request to the next (DNS rebinding), in
/// either direction.
#[test]
fn a_name_that_changes_its_address_is_refused_from_then_on() {
    let house = House::new();
    let gate = house.gate(ROUTER);
    let request = "GET http://router.example/";
    assert_eq!(ask(gate.addr(), request), "200");
    for elsewhere in [STORE, Ipv4Addr::LOCALHOST, SELF, INTERNET] {
        house.leads("router.example", elsewhere);
        assert_eq!(ask(gate.addr(), request), "403", "{elsewhere}");
        assert_eq!(ask(gate.addr(), "CONNECT router.example:443"), "403");
    }
    // the first of two addresses may be another one: it goes to the allowed one, nowhere else
    house.leads_also("router.example", ROUTER);
    assert_eq!(ask(gate.addr(), request), "200");
    assert_eq!(house.went(), ["192.168.0.1:80", "192.168.0.1:80"]);
}

/// What the person allowed is a gate of its own. The one the pages of the internet go through is
/// as closed after it as before: no request of any kind gets into the home network. (That it
/// leads to this device and to the other gate as little: `tests/local.rs`, where the servers of
/// the unit tests have no exception.)
#[test]
fn the_internets_gate_stays_closed_after_an_address_was_allowed() {
    let house = House::new();
    let internet = Gate::start().unwrap();
    let closed = |when: &str| {
        for line in [
            "GET http://192.168.0.1/",
            "POST http://192.168.0.1/reboot",
            "GET http://192.168.0.1:8080/picture.png",
            "CONNECT 192.168.0.1:443",
            // a WebSocket without TLS is a tunnel, too
            "CONNECT 192.168.0.1:80",
            "GET http://[::ffff:192.168.0.1]/",
        ] {
            assert_eq!(ask(internet.addr(), line), "403", "{when}: {line}");
        }
    };
    closed("before");
    let home = house.gate(ROUTER);
    assert_eq!(ask(home.addr(), "GET http://192.168.0.1/"), "200");
    closed("after");
    assert_eq!(house.went(), ["192.168.0.1:80"], "only through its own");
}

/// In IPv6 every device at home has a public address (N-140). A page from the internet gets to
/// none in the network this device is in: not by the address, not by a name, not when a site
/// sends the engine on to it (which asks the gate again), and not when a name leads there later
/// (DNS rebinding).
#[test]
fn a_page_from_the_internet_gets_to_no_public_address_at_home() {
    let house = House::new();
    let begin = Instant::now();
    let gate = Gate::start_in(house.clone(), None, Pages::default()).unwrap();
    // (the listener plays the internet here: test builds let the loopback pass)
    house.leads("internet.example", Ipv4Addr::LOCALHOST);
    let site = format!("GET http://internet.example:{}/", house.device.port());
    assert_eq!(ask(gate.addr(), &site), "200");
    house.leads("store6.example", STORE6);
    for line in [
        "GET http://[2001:db8:77::1]/",
        "POST http://[2001:db8:77::1]:8080/reboot",
        "CONNECT [2001:db8:77::1]:443",
        "GET http://store6.example/",
        "CONNECT store6.example:443",
        // this device's own
        "GET http://[2001:db8:77::9]:8096/",
        // those that say it themselves
        "GET http://[fd00::1]/",
        "GET http://[fe80::1]/",
        "GET http://[::ffff:192.168.0.1]/",
        "GET http://[64:ff9b::192.168.0.1]/",
    ] {
        assert_eq!(ask(gate.addr(), line), "403", "{line}");
    }
    let why = gate.sites().why("store6.example", begin);
    assert_eq!(why, Some(Why::Local), "the window offers to open it");
    // the site of a moment ago leads into the house now
    house.leads("internet.example", ROUTER6);
    assert_eq!(ask(gate.addr(), &site), "403");
    // to both: only the one on the internet is asked
    house.leads_also("internet.example", Ipv4Addr::LOCALHOST);
    assert_eq!(ask(gate.addr(), &site), "200");

    let [near, far] = [ROUTER6, FAR6].map(|ip| SocketAddr::new(ip.into(), 443));
    assert_eq!(outside(&*house, &[near, far]), [far], "the next house");
    // through Tor an address is refused as well
    let tor = Socks::parse("socks5h://tor-user:geheim@127.0.0.1:9");
    let gate = Gate::start_in(house.clone(), tor, Pages::default()).unwrap();
    assert_eq!(ask(gate.addr(), "CONNECT [2001:db8:77::1]:443"), "403");
}

/// The person can open such a device like any other at home, and its gate leads to it alone.
#[test]
fn a_public_address_at_home_has_a_gate_of_its_own() {
    let house = House::new();
    house.leads("router.example", ROUTER6);
    house.leads("store.example", STORE6);
    let found = leads(&*house, "router.example");
    assert_eq!(found, Leads::Home(ROUTER6.into()));
    assert_eq!(leads(&*house, "2001:db8:77::9"), Leads::Here);
    assert_eq!(leads(&*house, "2001:db8:78::1"), Leads::Elsewhere);
    for no in [SELF6, FAR6] {
        assert!(Home::new(no.into(), house.clone()).is_none(), "{no}");
    }
    let gate = house.gate(ROUTER6);
    for (line, status) in [
        ("GET http://[2001:db8:77::1]/", "200"),
        ("CONNECT router.example:8443", "200"),
        ("GET http://[2001:db8:77::2]/", "403"),
        ("GET http://store.example/", "403"),
        ("GET http://[2001:db8:77::9]/", "403"),
        ("GET http://[2001:db8:78::1]/", "403"),
        ("GET http://192.168.0.1/", "403"),
    ] {
        assert_eq!(ask(gate.addr(), line), status, "{line}");
    }
    // in another network the address is somebody else's
    *house.own.lock().unwrap() = Ipv6Addr::new(0x2001, 0xdb8, 0x79, 0, 0, 0, 0, 9);
    assert_eq!(ask(gate.addr(), "GET http://[2001:db8:77::1]/"), "403");
    let went = ["[2001:db8:77::1]:80", "[2001:db8:77::1]:8443"];
    assert_eq!(house.went(), went);
}

#[test]
fn only_a_device_of_the_home_network_gets_a_gate() {
    let house = House::new();
    for no in ["127.0.0.1", "192.168.0.9", "93.184.215.14", "::1"] {
        assert!(Home::new(no.parse().unwrap(), house.clone()).is_none());
    }
    let leads = |host: &str| leads(&*house, host);
    assert_eq!(leads("192.168.0.1"), Leads::Home(ROUTER.into()));
    assert_eq!(leads("router.example"), Leads::Home(ROUTER.into()));
    for here in ["127.0.0.1", "::1", "192.168.0.9"] {
        assert_eq!(leads(here), Leads::Here, "{here}");
    }
    for elsewhere in ["nobody.example", "internet.example", "93.184.215.14"] {
        assert_eq!(leads(elsewhere), Leads::Elsewhere, "{elsewhere}");
    }
    // a name with an address here among others leads here
    house.leads_also("router.example", SELF);
    assert_eq!(leads("router.example"), Leads::Here);
}

/// The real network of the machine the test runs on: its own addresses are not taken for
/// another device, and a connection that would end here is not made.
#[test]
fn an_address_of_this_device_is_known_and_never_connected_to() {
    let here = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    let port = here.local_addr().unwrap().port();
    // the address this machine sends from (nothing is sent)
    let way = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    let out = way.connect((INTERNET, 9)).and_then(|()| way.local_addr());
    let mut own: Vec<IpAddr> = vec![Ipv4Addr::LOCALHOST.into()];
    own.extend(out.ok().map(|a| a.ip()));
    for ip in own {
        assert!(System.is_own(ip), "{ip}");
        assert!(System.connect(SocketAddr::new(ip, port)).is_err(), "{ip}");
        assert_eq!(leads(&System, &ip.to_string()), Leads::Here);
    }
    assert_eq!(leads(&System, "localhost"), Leads::Here);
    assert!(!System.is_own(INTERNET.into()));
    // (with IPv6 or without: a site is not next door, and the loopback is this device)
    let site = Ipv6Addr::new(0x2606, 0x4700, 0, 0, 0, 0, 0, 0x1111);
    assert!(!System.is_near(INTERNET.into()) && !System.is_near(site.into()));
    assert!(System.is_own(Ipv6Addr::LOCALHOST.into()));
}

/// Reads one message of HTTP/1: its head, and what is behind it, so long or in chunks. Empty: the
/// connection ended before.
fn message(stream: &mut impl BufRead) -> String {
    let (mut said, mut length, mut chunks) = (String::new(), 0, false);
    loop {
        let from = said.len();
        if stream.read_line(&mut said).unwrap_or(0) == 0 {
            return said;
        }
        let line = said[from..].trim_end().to_ascii_lowercase();
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        chunks |= line == "transfer-encoding: chunked";
        if line.is_empty() {
            break;
        }
    }
    while chunks && !said.ends_with("\r\n0\r\n\r\n") {
        assert!(stream.read_line(&mut said).unwrap() > 0, "{said:?}");
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).unwrap();
    said + &String::from_utf8(body).unwrap()
}

/// A small server that keeps every connection and does not say so, as the one in the test device
/// (ESP-IDF's) and in many a router; what it hears, message by message, and "" at the end of a
/// connection.
fn keeps_connections() -> (SocketAddr, Receiver<String>) {
    let device = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let at = device.local_addr().unwrap();
    let (tells, hears) = channel();
    std::thread::spawn(move || {
        for client in device.incoming().flatten() {
            let (mut client, tells) = (BufReader::new(client), tells.clone());
            std::thread::spawn(move || loop {
                let said = message(&mut client);
                let over = said.is_empty();
                if tells.send(said).is_err() || over {
                    return;
                }
                let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
                let _ = client.get_mut().write_all(answer);
            });
        }
    });
    (at, hears)
}

/// The engine's end of a connection through `gate`.
fn engine(gate: &Gate) -> BufReader<TcpStream> {
    let stream = TcpStream::connect(gate.addr()).unwrap();
    let wait = Some(Duration::from_secs(20));
    stream.set_read_timeout(wait).unwrap();
    BufReader::new(stream)
}

/// The engine keeps a connection for its next request when the answer does not say that it ends.
/// That request went to the device as the engine tells it a proxy, `GET http://192.168.77.1/`
/// (G1, 25.12.2026): many a device answers that with 400 or 404.
#[test]
fn a_device_that_keeps_the_connection_hears_every_request_in_its_own_form() {
    let (device, hears) = keeps_connections();
    let house = House::of(device);
    let gate = house.gate(ROUTER);
    for port in ["", ":8080"] {
        let host = format!("192.168.0.1{port}");
        let mut kept = None;
        for (method, path, length, body) in [
            ("GET", "/", "", ""),
            ("GET", "/status?x=http://a/", "", ""),
            ("POST", "/login", "Content-Length: 9\r\n", "user=mona"),
            ("GET", "/", "", ""),
        ] {
            let mut line = kept.take().unwrap_or_else(|| engine(&gate));
            let head = format!("{method} http://{host}{path} HTTP/1.1\r\nHost: {host}\r\n");
            let request = format!("{head}{length}Proxy-Connection: Keep-Alive\r\n\r\n{body}");
            line.get_mut().write_all(request.as_bytes()).unwrap();
            let answer = message(&mut line);
            assert!(answer.ends_with("\r\n\r\nok"), "{answer:?}");
            if !answer.contains("Connection: close\r\n") {
                kept = Some(line);
            }
            let heard = hears.iter().find(|said| !said.is_empty()).unwrap();
            let own = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\n");
            let wanted = format!("{own}{length}Connection: close\r\n\r\n{body}");
            assert_eq!(heard, wanted);
        }
        let went = format!("192.168.0.1:{}", port.strip_prefix(':').unwrap_or("80"));
        assert_eq!(house.went(), [went.as_str(); 4], "one connection for each");
    }
}

/// A second request on the same connection gets to nobody, whatever the engine makes of the
/// answer: not to the device in the form for a proxy, and not to a site it is not meant for.
#[test]
fn nothing_behind_a_request_gets_through() {
    let (device, hears) = keeps_connections();
    let house = House::of(device);
    house.leads("internet.example", Ipv4Addr::LOCALHOST);
    let home = house.gate(ROUTER);
    let internet = Gate::start_in(house.clone(), None, Pages::default()).unwrap();
    let site = format!("internet.example:{}", device.port());
    let next = "GET http://other.example/secret HTTP/1.1\r\nCookie: a=b\r\n\r\n";
    for (gate, host) in [(&home, "192.168.0.1"), (&internet, &site)] {
        for (about, body) in [
            ("", ""),
            ("Content-Length: 3\r\n", "abc"),
            ("Transfer-Encoding: chunked\r\n", "3\r\nabc\r\n0\r\n\r\n"),
        ] {
            let request = format!("POST http://{host}/ HTTP/1.1\r\n{about}\r\n{body}");
            for at_once in [true, false] {
                let mut line = engine(gate);
                let together = format!("{request}{next}");
                let first = if at_once { &together } else { &request };
                line.get_mut().write_all(first.as_bytes()).unwrap();
                if !at_once {
                    assert!(message(&mut line).ends_with("ok"));
                    let _ = line.get_mut().write_all(next.as_bytes());
                }
                let heard = hears.recv_timeout(Duration::from_secs(10)).unwrap();
                assert!(heard.starts_with("POST / HTTP/1.1\r\n"), "{heard:?}");
                assert!(!heard.contains("GET"), "{heard:?}");
                let behind = hears.recv_timeout(Duration::from_secs(10));
                assert_eq!(behind.as_deref(), Ok(""), "{host}: only the end");
                // and the engine sees the end, it does not wait for an answer
                while matches!(line.read(&mut [0u8; 64]), Ok(1..)) {}
            }
        }
    }
}

/// A device that serves one connection at a time, as `openssl s_server`: the next one waits until
/// this one has ended. It answers a handshake, and after `thinks` a request.
fn one_at_a_time(thinks: Duration) -> SocketAddr {
    let device = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let at = device.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut client in device.incoming().flatten() {
            let mut head = [0u8; 5];
            while client.read_exact(&mut head).is_ok() {
                let long = usize::from(u16::from_be_bytes([head[3], head[4]]));
                let _ = client.read_exact(&mut vec![0; long]);
                let request = head[0] == 23 && long > 128;
                std::thread::sleep(if request { thinks } else { Duration::ZERO });
                if request || head[0] == 22 {
                    let _ = client.write_all(&[head[0], 3, 3, 0, 1, 0]);
                }
            }
        }
    });
    at
}

/// One connection of the engine to the device, through its gate and over TLS.
struct Line(TcpStream);

impl Line {
    /// Through the gate at `gate` to the device, which has said nothing yet.
    fn open(gate: &Gate) -> Line {
        let mut stream = TcpStream::connect(gate.addr()).unwrap();
        let wait = Some(Duration::from_secs(8));
        stream.set_read_timeout(wait).unwrap();
        write!(stream, "CONNECT 192.168.0.1:443 HTTP/1.1\r\n\r\n").unwrap();
        let mut open = [0u8; b"HTTP/1.1 200 Connection established\r\n\r\n".len()];
        stream.read_exact(&mut open).unwrap();
        Line(stream)
    }

    /// Says a record of this kind and length.
    fn says(&mut self, kind: u8, long: u16) {
        let mut record = vec![kind, 3, 3];
        record.extend(long.to_be_bytes());
        record.resize(5 + usize::from(long), 0);
        self.0.write_all(&record).unwrap();
    }

    /// Whether the device says something, in time.
    fn hears(&mut self) -> bool {
        self.0.read_exact(&mut [0u8; 6]).is_ok()
    }
}

/// WebKit opens a connection in store for every page it loads over TLS. When a device that serves
/// one at a time took that one first, the page never came (found 25.12.2026).
#[test]
fn a_connection_in_store_does_not_keep_the_page_waiting() {
    let gate = House::of(one_at_a_time(Duration::ZERO)).gate(ROUTER);
    let mut store = Line::open(&gate);
    store.says(22, 300);
    assert!(store.hears());
    // (what ends the handshake of TLS 1.3 looks like data)
    store.says(23, 53);
    let begin = Instant::now();
    let mut page = Line::open(&gate);
    page.says(22, 300);
    assert!(page.hears(), "its turn never came");
    assert!(begin.elapsed() < Duration::from_secs(4));
    page.says(23, 700);
    assert!(page.hears(), "the request is answered");
    // and the engine sees that the other one ended
    assert!(matches!(store.0.read(&mut [0u8; 6]), Ok(0)));
}

#[test]
fn an_answer_that_is_due_is_waited_for() {
    let ms = Duration::from_millis;
    let home = Home {
        turns: Turns::with(super::super::turns::Patience {
            waits: ms(50),
            in_store: ms(50),
            used: ms(200),
        }),
        ..Home::new(ROUTER.into(), House::of(one_at_a_time(ms(1000)))).unwrap()
    };
    let gate = Gate::start_home(home, Pages::default()).unwrap();
    let mut slow = Line::open(&gate);
    slow.says(22, 300);
    assert!(slow.hears());
    slow.says(23, 700);
    let mut next = Line::open(&gate);
    next.says(22, 300);
    assert!(slow.hears(), "it was cut while the device was busy with it");
    let answered = Instant::now();
    assert!(next.hears(), "its turn never came");
    assert!(answered.elapsed() >= ms(150), "{:?}", answered.elapsed());
}
