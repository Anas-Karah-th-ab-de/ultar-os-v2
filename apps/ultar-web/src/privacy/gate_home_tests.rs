//! Who gets through the gate of one address in the home network, and that the gate of the
//! internet lets nobody into it, whatever the person allowed.

use super::super::{pages::Pages, sites::Why, Gate};
use super::*;
use std::io::{Read, Write};
use std::net::{SocketAddrV4, TcpListener};
use std::sync::Mutex;
use std::time::Instant;

const ROUTER: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 1);
const STORE: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 2);
const SELF: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 9);
const INTERNET: Ipv4Addr = Ipv4Addr::new(93, 184, 215, 14);

/// A home network of the test: every device in it is one listener here, the names lead where the
/// test says, and what was connected to is remembered.
struct House {
    names: Mutex<Vec<(&'static str, IpAddr)>>,
    device: SocketAddr,
    went: Mutex<Vec<SocketAddr>>,
}

impl House {
    /// `router.example` is the router, `store.example` the store of files.
    fn new() -> Arc<House> {
        let device = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = device.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut client in device.incoming().flatten() {
                let mut asked = [0u8; 1024];
                let _ = client.read(&mut asked);
                let _ = client.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\ndevice");
            }
        });
        let names = vec![
            ("router.example", ROUTER.into()),
            ("store.example", STORE.into()),
            ("internet.example", INTERNET.into()),
        ];
        Arc::new(House {
            names: Mutex::new(names),
            device: at,
            went: Mutex::default(),
        })
    }

    /// From now on `name` leads to `ip` alone.
    fn leads(&self, name: &'static str, ip: impl Into<IpAddr>) {
        let mut names = self.names.lock().unwrap();
        names.retain(|(n, _)| *n != name);
        names.push((name, ip.into()));
    }

    fn went(&self) -> Vec<String> {
        let went = std::mem::take(&mut *self.went.lock().unwrap());
        went.iter().map(SocketAddr::to_string).collect()
    }

    fn gate(self: &Arc<House>, ip: Ipv4Addr) -> Gate {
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
        ip.is_loopback() || ip == SELF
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
    house.names.lock().unwrap().push(("router.example", ROUTER.into()));
    assert_eq!(ask(gate.addr(), request), "200");
    assert_eq!(house.went(), ["192.168.0.1:80", "192.168.0.1:80"]);
}

/// What the person allowed is a gate of its own. The one the pages of the internet go through is
/// as closed after it as before: no request of any kind gets into the home network, to this
/// device, or to the other gate.
#[test]
fn the_internets_gate_stays_closed_after_an_address_was_allowed() {
    let house = House::new();
    let internet = Gate::start().unwrap();
    let closed = |when: &str, other: SocketAddrV4| {
        let through = format!("GET http://{other}/");
        for line in [
            "GET http://192.168.0.1/",
            "POST http://192.168.0.1/reboot",
            "GET http://192.168.0.1:8080/picture.png",
            "CONNECT 192.168.0.1:443",
            // a WebSocket without TLS is a tunnel, too
            "CONNECT 192.168.0.1:80",
            "GET http://[::ffff:192.168.0.1]/",
            "GET http://127.0.0.1/",
            "GET http://localhost/",
            through.as_str(),
        ] {
            assert_eq!(ask(internet.addr(), line), "403", "{when}: {line}");
        }
    };
    closed("before", internet.addr());
    let home = house.gate(ROUTER);
    assert_eq!(ask(home.addr(), "GET http://192.168.0.1/"), "200");
    closed("after", home.addr());
    assert_eq!(house.went(), ["192.168.0.1:80"], "only through its own");
}

#[test]
fn only_a_device_of_the_home_network_gets_a_gate() {
    let house = House::new();
    for no in ["127.0.0.1", "192.168.0.9", "93.184.215.14", "::1", "0.0.0.0"] {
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
    house.names.lock().unwrap().push(("router.example", SELF.into()));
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
}
