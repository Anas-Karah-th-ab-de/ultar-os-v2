//! The gate as a test mode would use it: what is approved goes out, everything else does not,
//! and every decision is in the journal.

use std::net::IpAddr;
use ultar_prueffreigabe::gate::MAX_REDIRECTS;
use ultar_prueffreigabe::{
    Denied, Draft, Entry, Gate, Grant, Journal, Net, Place, Target, Verdict,
};

#[derive(Default)]
struct Book {
    entries: Vec<Entry>,
    full: bool,
}

impl Journal for Book {
    fn write(&mut self, entry: &Entry) -> bool {
        if !self.full {
            self.entries.push(entry.clone());
        }
        !self.full
    }
}

fn grant(rate: u32, requests: u32) -> Grant {
    let target = |host: &str, net: &str, ports| Target {
        host: host.into(),
        nets: vec![Net::parse(net).unwrap()],
        ports: vec![ports],
    };
    Draft {
        targets: vec![
            target("shop.test", "10.0.0.0/30", 8000..=8010),
            target("127.0.0.1", "127.0.0.1", 9000..=9000),
        ],
        rate,
        requests,
        minutes: 10,
    }
    .check()
    .unwrap()
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn shop() -> Place {
    Place::of_url("http://shop.test:8000/login?password=geheim").unwrap()
}

#[test]
fn without_an_approval_nothing_goes_out() {
    let mut gate = Gate::closed(Book::default(), 0);
    let asked = gate.ask(&shop(), &[ip("10.0.0.1")], 1);
    assert_eq!(asked.unwrap_err(), Denied::NoGrant);
    assert_eq!(gate.journal().entries.len(), 1);
}

#[test]
fn only_the_approved_host_port_and_addresses_pass() {
    let mut gate = Gate::open(grant(50, 100), Book::default(), 0);
    let permit = gate.ask(&shop(), &[ip("10.0.0.1")], 1).unwrap();
    assert_eq!(permit.addr.to_string(), "10.0.0.1:8000");
    let mut refused = |url: &str, addrs: &[&str]| {
        let addrs: Vec<IpAddr> = addrs.iter().map(|a| ip(a)).collect();
        gate.ask(&Place::of_url(url).unwrap(), &addrs, 2)
            .unwrap_err()
    };
    assert_eq!(
        refused("http://other.test:8000", &["10.0.0.1"]),
        Denied::Host
    );
    assert_eq!(
        refused("http://a.shop.test:8000", &["10.0.0.1"]),
        Denied::Host
    );
    assert_eq!(refused("http://shop.test:22", &["10.0.0.1"]), Denied::Port);
    // the name leads elsewhere now, wholly or in part (DNS rebinding), or nowhere
    for elsewhere in [
        &["10.0.0.9"][..],
        &["10.0.0.1", "192.168.1.1"],
        &["10.0.0.1", "169.254.169.254"],
        &["::ffff:192.168.1.1"],
        &["127.0.0.1"],
        &[],
    ] {
        assert_eq!(refused("http://shop.test:8000", elsewhere), Denied::Address);
    }
    // an address as host leads only to itself
    assert_eq!(
        refused("http://127.0.0.1:9000", &["10.0.0.1"]),
        Denied::Address
    );
    assert_eq!(gate.used(), 1, "what is refused does not count as sent");
}

#[test]
fn every_redirect_is_checked_as_a_new_target() {
    let mut gate = Gate::open(grant(50, 100), Book::default(), 0);
    let next = gate.redirect(&shop(), "/home", 1).unwrap();
    assert_eq!(next, shop());
    let own = gate
        .redirect(&shop(), "http://127.0.0.1:9000/x", 1)
        .unwrap();
    assert_eq!(own.port, 9000);
    for (location, why) in [
        ("https://evil.example/", Denied::Host),
        ("//evil.example/", Denied::Host),
        ("http://shop.test:22/", Denied::Port),
        ("http://shop.test@evil.example/", Denied::Unreadable),
        ("file:///etc/passwd", Denied::Unreadable),
    ] {
        gate.answered();
        assert_eq!(
            gate.redirect(&shop(), location, 1).unwrap_err(),
            why,
            "{location}"
        );
    }
    gate.answered();
    for _ in 0..MAX_REDIRECTS {
        gate.redirect(&shop(), "/again", 1).unwrap();
    }
    let endless = gate.redirect(&shop(), "/again", 1);
    assert_eq!(endless.unwrap_err(), Denied::Redirects);
}

#[test]
fn pace_number_and_time_are_kept() {
    let mut gate = Gate::open(grant(2, 3), Book::default(), 5_000);
    let mut ask = |now| gate.ask(&shop(), &[ip("10.0.0.1")], now).map(|_| ());
    assert_eq!(ask(5_900), Ok(()));
    assert_eq!(ask(5_950), Ok(()));
    // no burst over the edge of a second
    assert_eq!(ask(6_000), Err(Denied::Wait(900)));
    assert_eq!(ask(6_900), Ok(()));
    assert_eq!(ask(9_000), Err(Denied::UsedUp));
    let mut gate = Gate::open(grant(2, 3), Book::default(), 5_000);
    let mut ask = |now| gate.ask(&shop(), &[ip("10.0.0.1")], now).map(|_| ());
    assert_eq!(ask(5_000 + 599_999), Ok(()));
    assert_eq!(ask(5_000 + 600_000), Err(Denied::Over));
    assert_eq!(
        ask(4_000),
        Err(Denied::Over),
        "a clock that went back is no more time"
    );
}

#[test]
fn a_stop_from_another_thread_ends_it_for_good() {
    let mut gate = Gate::open(grant(50, 100), Book::default(), 0);
    let running = gate.ask(&shop(), &[ip("10.0.0.1")], 1).unwrap();
    assert!(running.holds());
    let stop = gate.stop();
    std::thread::spawn(move || stop.now()).join().unwrap();
    assert!(!running.holds(), "the request under way learns it too");
    let asked = gate.ask(&shop(), &[ip("10.0.0.1")], 2);
    assert_eq!(asked.unwrap_err(), Denied::Stopped);
    assert_eq!(
        gate.redirect(&shop(), "/x", 2).unwrap_err(),
        Denied::Stopped
    );
    gate.end(3);
    let last = gate.journal().entries.last().unwrap();
    assert_eq!((last.at_ms, last.verdict), (3, Verdict::Stopped));
}

#[test]
fn what_cannot_be_written_down_does_not_go_out_and_no_secret_is_written() {
    let mut gate = Gate::open(grant(50, 100), Book::default(), 0);
    let _ = gate.ask(&shop(), &[ip("10.0.0.1")], 7).unwrap();
    let _ = gate.ask(&shop(), &[ip("10.9.9.9")], 8);
    let _ = gate.redirect(&shop(), "https://evil.example/?token=geheim", 9);
    let book = format!("{:?}", gate.journal().entries);
    assert!(
        !book.contains("geheim") && !book.contains("login"),
        "{book}"
    );
    assert!(book.contains("shop.test:8000") && book.contains("evil.example:443"));
    assert_eq!(gate.journal().entries.len(), 3);

    let full = Book {
        full: true,
        ..Book::default()
    };
    let mut gate = Gate::open(grant(50, 100), full, 0);
    let asked = gate.ask(&shop(), &[ip("10.0.0.1")], 1);
    assert_eq!(asked.unwrap_err(), Denied::Journal);
    assert_eq!(gate.used(), 0);
}
