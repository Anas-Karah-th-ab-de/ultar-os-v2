use super::*;
use crate::dhcp::client::{Action, Client};

const SERVER: Ipv4Addr = Ipv4Addr::new(192, 168, 50, 1);

fn config() -> Config {
    Config {
        server: SERVER,
        prefix: 24,
        first: Ipv4Addr::new(192, 168, 50, 10),
        last: Ipv4Addr::new(192, 168, 50, 12),
        lease: 600,
        dns: Vec::new(),
    }
}

fn mac(n: u8) -> Mac {
    [2, 0, 0, 0, 0, n]
}

/// Runs this crate's own client against the server until it is configured (seconds).
fn join(server: &mut Server, client: &mut Client, now: u64) -> Option<crate::dhcp::Lease> {
    let mut out = client.poll(now * 1000);
    for _ in 0..8 {
        let mut next = Vec::new();
        for action in out {
            match action {
                Action::Configure(lease) => return Some(lease),
                Action::Broadcast(b) | Action::Unicast(_, b) => {
                    if let Some(reply) = server.handle(&b, now) {
                        next.extend(client.receive(&reply.bytes, now * 1000));
                    }
                }
                Action::Deconfigure => {}
            }
        }
        if next.is_empty() {
            return None;
        }
        out = next;
    }
    None
}

fn request(kind: MessageType, chaddr: Mac, ciaddr: Ipv4Addr, options: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut all = vec![(opt::TYPE, vec![kind as u8])];
    all.extend(options.iter().cloned());
    Message {
        op: 1,
        xid: 7,
        flags: 0,
        ciaddr,
        yiaddr: Ipv4Addr::UNSPECIFIED,
        chaddr,
        options: all,
    }
    .to_bytes()
}

fn kind(reply: &Reply) -> Option<MessageType> {
    Message::parse(&reply.bytes).ok()?.kind()
}

#[test]
fn the_crates_own_client_gets_an_address_router_and_name_server() {
    let mut server = Server::new(config()).unwrap();
    let mut client = Client::new(mac(1), 42, 0);
    let lease = join(&mut server, &mut client, 0).expect("configured");
    assert_eq!(lease.address, Ipv4Addr::new(192, 168, 50, 10));
    assert_eq!(lease.prefix, 24);
    assert_eq!(lease.router, Some(SERVER));
    assert_eq!(lease.dns, vec![SERVER]);
    assert_eq!((lease.server, lease.seconds), (SERVER, 600));
    assert_eq!(
        server.leases(),
        vec![(mac(1), Ipv4Addr::new(192, 168, 50, 10), 600)]
    );
    // renewal at T1 (unicast to the server, answered to the client's address)
    let renew = client.poll(300_000);
    let Some(Action::Unicast(to, bytes)) = renew.first().cloned() else {
        panic!("{renew:?}");
    };
    assert_eq!(to, SERVER);
    let reply = server.handle(&bytes, 300).unwrap();
    assert_eq!(reply.to, lease.address);
    assert_eq!(kind(&reply), Some(MessageType::Ack));
    assert_eq!(server.leases()[0].2, 900, "the lease runs on");
}

#[test]
fn clients_get_different_addresses_and_the_pool_bounds_them() {
    let mut server = Server::new(config()).unwrap();
    let mut got = Vec::new();
    for n in 1..=3 {
        let mut client = Client::new(mac(n), u32::from(n), 0);
        got.push(join(&mut server, &mut client, 0).unwrap().address);
    }
    got.sort();
    got.dedup();
    assert_eq!(got.len(), 3);
    // the fourth gets nothing: no offer at all
    let discover = request(MessageType::Discover, mac(4), Ipv4Addr::UNSPECIFIED, &[]);
    assert_eq!(server.handle(&discover, 1), None);
    // a client that comes again keeps its address
    let mut again = Client::new(mac(2), 99, 10_000);
    let lease = join(&mut server, &mut again, 10).unwrap();
    assert!(got.contains(&lease.address));
    assert_eq!(server.leases().len(), 3);
}

#[test]
fn a_released_address_is_free_at_once_and_an_expired_one_after_its_lease() {
    let mut server = Server::new(config()).unwrap();
    let mut one = Client::new(mac(1), 1, 0);
    let first = join(&mut server, &mut one, 0).unwrap().address;
    let (to, bytes) = one.release().unwrap();
    assert_eq!(to, SERVER);
    assert_eq!(server.handle(&bytes, 5), None);
    assert!(server.leases().is_empty());
    let mut two = Client::new(mac(2), 2, 6_000);
    assert_eq!(join(&mut server, &mut two, 6).unwrap().address, first);
    // its lease ends at 606: then the address is another client's
    server.expire(607);
    assert!(server.leases().is_empty());
    let mut three = Client::new(mac(3), 3, 607_000);
    assert_eq!(join(&mut server, &mut three, 607).unwrap().address, first);
}

#[test]
fn a_declined_address_is_left_out_for_a_while() {
    let mut server = Server::new(config()).unwrap();
    let mut client = Client::new(mac(1), 1, 0);
    let lease = join(&mut server, &mut client, 0).unwrap();
    let decline = request(
        MessageType::Decline,
        mac(1),
        Ipv4Addr::UNSPECIFIED,
        &[
            (opt::REQUESTED, lease.address.octets().to_vec()),
            (opt::SERVER, SERVER.octets().to_vec()),
        ],
    );
    assert_eq!(server.handle(&decline, 1), None);
    let mut again = Client::new(mac(1), 5, 2_000);
    let next = join(&mut server, &mut again, 2).unwrap().address;
    assert_ne!(next, lease.address, "not offered again at once");
    // a decline of an address that was never this client's changes nothing
    let stranger = request(
        MessageType::Decline,
        mac(9),
        Ipv4Addr::UNSPECIFIED,
        &[
            (opt::REQUESTED, next.octets().to_vec()),
            (opt::SERVER, SERVER.octets().to_vec()),
        ],
    );
    server.handle(&stranger, 3);
    assert_eq!(server.leases(), vec![(mac(1), next, 602)]);
    // after the pause it is offered again
    server.expire(2 + DECLINED_SECONDS);
    let discover = request(MessageType::Discover, mac(7), Ipv4Addr::UNSPECIFIED, &[]);
    let offer = server.handle(&discover, 2 + DECLINED_SECONDS).unwrap();
    assert_eq!(Message::parse(&offer.bytes).unwrap().yiaddr, lease.address);
}

#[test]
fn a_request_for_someone_elses_or_a_foreign_address_is_refused() {
    let mut server = Server::new(config()).unwrap();
    let mut one = Client::new(mac(1), 1, 0);
    let held = join(&mut server, &mut one, 0).unwrap().address;
    // another client asks for the held address by name (init-reboot): NAK
    let steal = request(
        MessageType::Request,
        mac(2),
        Ipv4Addr::UNSPECIFIED,
        &[(opt::REQUESTED, held.octets().to_vec())],
    );
    let nak = server.handle(&steal, 1).unwrap();
    assert_eq!(kind(&nak), Some(MessageType::Nak));
    assert_eq!(nak.to, Ipv4Addr::BROADCAST);
    // a client from another network: NAK, so it asks anew at once
    let foreign = request(
        MessageType::Request,
        mac(3),
        Ipv4Addr::UNSPECIFIED,
        &[(opt::REQUESTED, vec![10, 0, 0, 5])],
    );
    assert_eq!(
        kind(&server.handle(&foreign, 1).unwrap()),
        Some(MessageType::Nak)
    );
    // a client this server has no record of, for a free address of the pool: silent
    let unknown = request(
        MessageType::Request,
        mac(4),
        Ipv4Addr::UNSPECIFIED,
        &[(opt::REQUESTED, vec![192, 168, 50, 12])],
    );
    assert_eq!(server.handle(&unknown, 1), None);
    assert_eq!(server.leases(), vec![(mac(1), held, 600)]);
}

#[test]
fn a_client_that_renews_keeps_its_address_after_the_server_started_anew() {
    let mut server = Server::new(config()).unwrap();
    let free = Ipv4Addr::new(192, 168, 50, 11);
    let renews = |n: u8, a: Ipv4Addr| request(MessageType::Request, mac(n), a, &[]);
    let ack = server.handle(&renews(1, free), 0).unwrap();
    assert_eq!((kind(&ack), ack.to), (Some(MessageType::Ack), free));
    assert_eq!(server.leases(), vec![(mac(1), free, 600)]);
    // somebody else who believes to have it, and one who has an address from elsewhere: anew
    for other in [renews(2, free), renews(3, Ipv4Addr::new(10, 0, 0, 5))] {
        assert_eq!(
            kind(&server.handle(&other, 1).unwrap()),
            Some(MessageType::Nak)
        );
    }
    assert_eq!(server.leases().len(), 1);
}

#[test]
fn clients_are_listed_with_the_names_they_gave_themselves() {
    let mut server = Server::new(config()).unwrap();
    let mut comes = |n: u8, name: &str| {
        let a = Ipv4Addr::new(192, 168, 50, 9 + n);
        let name = (opt::NAME, name.as_bytes().to_vec());
        server
            .handle(&request(MessageType::Request, mac(n), a, &[name]), 0)
            .unwrap();
        server
            .guests()
            .into_iter()
            .find(|g| g.mac == mac(n))
            .unwrap()
            .name
    };
    assert_eq!(
        comes(2, "Pixel-9 von Mona").as_deref(),
        Some("Pixel-9 von Mona")
    );
    // nothing in a name steers a terminal or turns the writing
    assert_eq!(comes(1, " \u{202e}a\x1b[2Jb\n").as_deref(), Some("a2Jb"));
    assert_eq!(comes(3, "\n\u{202e}"), None);
    let listed: Vec<Mac> = server.guests().iter().map(|g| g.mac).collect();
    assert_eq!(
        listed,
        [mac(1), mac(2), mac(3)],
        "in the order of their addresses"
    );
    server.expire(601);
    assert!(server.guests().is_empty() && server.names.is_empty());
}

#[test]
fn a_client_that_chose_another_server_ends_the_offer() {
    let mut server = Server::new(config()).unwrap();
    let discover = request(MessageType::Discover, mac(1), Ipv4Addr::UNSPECIFIED, &[]);
    let offer = server.handle(&discover, 0).unwrap();
    assert_eq!(kind(&offer), Some(MessageType::Offer));
    let offered = Message::parse(&offer.bytes).unwrap().yiaddr;
    let elsewhere = request(
        MessageType::Request,
        mac(1),
        Ipv4Addr::UNSPECIFIED,
        &[
            (opt::REQUESTED, vec![10, 1, 1, 9]),
            (opt::SERVER, vec![10, 1, 1, 1]),
        ],
    );
    assert_eq!(server.handle(&elsewhere, 1), None);
    // the address is free for the next one
    let other = request(MessageType::Discover, mac(2), Ipv4Addr::UNSPECIFIED, &[]);
    let offer = server.handle(&other, 2).unwrap();
    assert_eq!(Message::parse(&offer.bytes).unwrap().yiaddr, offered);
    // an offer nobody took ends after a minute
    server.expire(2 + OFFER_SECONDS);
    assert!(server.leases().is_empty());
}

#[test]
fn replies_garbage_and_bad_configurations_are_not_taken() {
    let mut server = Server::new(config()).unwrap();
    assert_eq!(server.handle(&[0u8; 10], 0), None);
    assert_eq!(server.handle(&[], 0), None);
    let mut reply = Message::parse(&request(
        MessageType::Discover,
        mac(1),
        Ipv4Addr::UNSPECIFIED,
        &[],
    ))
    .unwrap();
    reply.op = 2;
    assert_eq!(server.handle(&reply.to_bytes(), 0), None, "only requests");
    let untyped = Message {
        options: Vec::new(),
        ..reply.clone()
    };
    let mut untyped = untyped;
    untyped.op = 1;
    assert_eq!(server.handle(&untyped.to_bytes(), 0), None);
    let bad = |f: fn(&mut Config)| {
        let mut c = config();
        f(&mut c);
        Server::new(c).err()
    };
    assert_eq!(bad(|c| c.prefix = 31), Some(ConfigError::Prefix));
    assert_eq!(bad(|c| c.lease = 10), Some(ConfigError::Lease));
    assert_eq!(
        bad(|c| c.first = Ipv4Addr::new(192, 168, 50, 0)),
        Some(ConfigError::Pool)
    );
    assert_eq!(
        bad(|c| c.last = Ipv4Addr::new(192, 168, 50, 255)),
        Some(ConfigError::Pool)
    );
    assert_eq!(
        bad(|c| c.last = Ipv4Addr::new(192, 168, 51, 3)),
        Some(ConfigError::Pool)
    );
    assert_eq!(
        bad(|c| c.first = Ipv4Addr::new(192, 168, 50, 1)),
        Some(ConfigError::Pool)
    );
    assert_eq!(
        bad(|c| c.first = Ipv4Addr::new(192, 168, 50, 20)),
        Some(ConfigError::Pool)
    );
}
