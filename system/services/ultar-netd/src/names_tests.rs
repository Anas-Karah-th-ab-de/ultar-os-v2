//! The name service against played name servers on the loopback; on this kernel nobody writes the
//! asking user into the sender's address, so the tests send from it (`127.128.0.0/9`).

use super::*;
use std::sync::Mutex;

/// A question for the A record of `name`.
fn ask(name: &str) -> Vec<u8> {
    let mut m = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for l in name.split('.') {
        m.push(l.len() as u8);
        m.extend_from_slice(l.as_bytes());
    }
    m.extend_from_slice(&[0, 0, 1, 0, 1]);
    m
}

/// A server that answers everything with its own number in the last byte.
struct Played {
    address: SocketAddr,
    asked: Arc<Mutex<Vec<(String, SocketAddr)>>>,
}

fn reply(m: &[u8], last: u8) -> Vec<u8> {
    let mut a = m.to_vec();
    a[2] |= 0x80;
    a[7] = 1;
    a.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 192, 0, 2, last]);
    a
}

impl Played {
    /// `lies`: before the right answer comes one with another number and one to another question.
    fn start(last: u8, lies: bool) -> Played {
        // (another program may have the same number for TCP: then the next one)
        let (udp, tcp) = loop {
            let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
            if let Ok(tcp) = TcpListener::bind(udp.local_addr().unwrap()) {
                break (udp, tcp);
            }
        };
        let address = udp.local_addr().unwrap();
        let asked: Arc<Mutex<Vec<(String, SocketAddr)>>> = Arc::default();
        let note = asked.clone();
        std::thread::spawn(move || {
            let mut b = [0; 2000];
            while let Ok((n, from)) = udp.recv_from(&mut b) {
                let m = &b[..n];
                note.lock().unwrap().push((question(m).unwrap().name, from));
                if lies {
                    let mut wrong = reply(m, 66);
                    wrong[0] ^= 1;
                    udp.send_to(&wrong, from).unwrap();
                    let mut other = reply(m, 66);
                    other[13] ^= 1;
                    udp.send_to(&other, from).unwrap();
                }
                udp.send_to(&reply(m, last), from).unwrap();
            }
        });
        std::thread::spawn(move || {
            while let Ok((mut c, _)) = tcp.accept() {
                while let Ok(m) = read_message(&mut c) {
                    write_message(&mut c, &reply(&m, last)).unwrap();
                }
            }
        });
        Played { address, asked }
    }

    fn upstream(&self) -> Upstream {
        Upstream {
            servers: vec![self.address],
            from: None,
        }
    }

    fn names(&self) -> Vec<String> {
        let asked = self.asked.lock().unwrap();
        asked.iter().map(|a| a.0.clone()).collect()
    }
}

/// The service with `plan`, and where it listens.
fn service(plan: Plan) -> (NameService, SocketAddr) {
    let free = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr();
    let at = free.unwrap();
    let mut s = NameService::at(at);
    assert!(s.set(plan));
    (s, at)
}

/// Asks from `from`; the whole answer.
fn query(at: SocketAddr, from: &str, name: &str) -> Vec<u8> {
    let s = UdpSocket::bind((from, 0)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
    s.send_to(&ask(name), at).unwrap();
    let mut b = [0; 2000];
    let (n, who) = s.recv_from(&mut b).unwrap();
    assert_eq!(
        (who, &b[..2]),
        (at, &[0x12, 0x34][..]),
        "the number the client gave"
    );
    b[..n].to_vec()
}

fn last(answer: &[u8]) -> u8 {
    *answer.last().unwrap()
}

/// User 20003 as the kernel writes it.
const APP: &str = "127.128.78.35";

#[test]
fn each_name_is_asked_where_it_is_known() {
    let (net, firm, vpn) = (
        Played::start(1, false),
        Played::start(2, false),
        Played::start(3, false),
    );
    let plan = Plan {
        endings: vec![
            ("firma.example".into(), firm.upstream()),
            ("intern.firma.example".into(), vpn.upstream()),
        ],
        rest: net.upstream(),
        apps: vec![(20003, vpn.upstream())],
    };
    let (mut s, at) = service(plan.clone());
    for (from, name, who) in [
        ("127.0.0.1", "ultar.example", 1),
        ("127.0.0.1", "Mail.Firma.example", 2),
        ("127.0.0.1", "a.intern.firma.example", 3),
        ("127.0.0.1", "meinefirma.example", 1),
        (APP, "ultar.example", 3),
        ("127.128.78.36", "ultar.example", 1),
    ] {
        assert_eq!(last(&query(at, from, name)), who, "{from} {name}");
    }
    assert_eq!(firm.names(), ["mail.firma.example"], "nobody else's names");
    let ports: Vec<_> = net
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|a| a.1.port())
        .collect();
    assert!(
        ports.windows(2).all(|w| w[0] != w[1]),
        "a port of its own for each: {ports:?}"
    );
    // the plan changes while it runs, and it ends when it is not needed any more
    let other = Plan {
        endings: vec![("firma.example".into(), vpn.upstream())],
        ..Plan::default()
    };
    assert!(s.set(other));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(last(&query(at, "127.0.0.1", "mail.firma.example")), 3);
    assert!(!s.set(Plan {
        rest: net.upstream(),
        ..Plan::default()
    }));
    std::thread::sleep(Duration::from_millis(200));
    assert!(UdpSocket::bind(at).is_ok(), "the address is free again");
}

#[test]
fn over_tcp_too() {
    let (net, firm) = (Played::start(1, false), Played::start(2, false));
    let plan = Plan {
        endings: vec![("firma.example".into(), firm.upstream())],
        rest: net.upstream(),
        apps: vec![],
    };
    let (_s, at) = service(plan);
    let mut c = TcpStream::connect(at).unwrap();
    for (name, who) in [("a.firma.example", 2), ("ultar.example", 1)] {
        write_message(&mut c, &ask(name)).unwrap();
        let a = read_message(&mut c).unwrap();
        assert_eq!((last(&a), &a[..2]), (who, &[0x12, 0x34][..]));
    }
}

/// There are places for sixteen connections: a byte now and then keeps none of them.
#[test]
fn who_dawdles_over_tcp_loses_the_place() {
    let net = Played::start(1, false);
    let plan = Plan {
        endings: vec![("x".into(), net.upstream())],
        ..Plan::default()
    };
    let (_s, at) = service(plan);
    let mut c = TcpStream::connect(at).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    c.write_all(&[0, 200]).unwrap();
    let closed = |c: &mut TcpStream| {
        use std::io::ErrorKind::{TimedOut, WouldBlock};
        let _ = c.write(&[1]);
        let read = c.read(&mut [0]);
        !read.is_err_and(|e| matches!(e.kind(), WouldBlock | TimedOut))
    };
    assert!((0..10).any(|_| closed(&mut c)), "still there after 10 s");
}

#[test]
fn a_forged_answer_is_not_passed_on() {
    let liar = Played::start(7, true);
    let plan = Plan {
        endings: vec![("example".into(), liar.upstream())],
        ..Plan::default()
    };
    let (_s, at) = service(plan);
    assert_eq!(last(&query(at, "127.0.0.1", "a.example")), 7);
}

#[test]
fn a_silent_server_and_none_at_all() {
    let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
    let good = Played::start(9, false);
    let two = Upstream {
        servers: vec![silent.local_addr().unwrap(), good.address],
        from: Some(Ipv4Addr::LOCALHOST),
    };
    let plan = Plan {
        endings: vec![
            ("zwei.example".into(), two),
            ("leer.example".into(), Upstream::default()),
        ],
        rest: Upstream {
            servers: vec![silent.local_addr().unwrap()],
            from: None,
        },
        apps: vec![],
    };
    let (_s, at) = service(plan);
    assert_eq!(
        last(&query(at, "127.0.0.1", "a.zwei.example")),
        9,
        "the second one"
    );
    assert_eq!(query(at, "127.0.0.1", "leer.example")[3] & 15, REFUSED);
    let begun = Instant::now();
    assert_eq!(query(at, "127.0.0.1", "still.example")[3] & 15, SERVFAIL);
    assert!(begun.elapsed() < Duration::from_secs(6));
}

#[test]
fn what_is_no_question_gets_nothing() {
    let net = Played::start(1, false);
    let plan = Plan {
        endings: vec![("x".into(), net.upstream())],
        rest: net.upstream(),
        apps: vec![],
    };
    let (_s, at) = service(plan);
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    s.set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    for bad in [&b"x"[..], &[0; 12], &reply(&ask("a.example"), 1)] {
        s.send_to(bad, at).unwrap();
    }
    assert!(s.recv(&mut [0; 100]).is_err());
    assert_eq!(
        last(&query(at, "127.0.0.1", "a.example")),
        1,
        "and it goes on"
    );
}
