//! Whole sign-ins against the partner of the tests: every method over both versions of TLS, and
//! every way a sign-in must fail.

mod partner;

use partner::{Certificates, Server, Wish, TLS12, TLS13};
use std::sync::OnceLock;
use ultar_eap::packet::{end, kind, packet, SUCCESS};
use ultar_eap::{Key, Method, Peer, Profile, Reason, Step, Trust};
use zeroize::Zeroizing;

const NAME: &str = "radius.firma.example";

fn certificates() -> &'static Certificates {
    static C: OnceLock<Certificates> = OnceLock::new();
    C.get_or_init(|| Certificates::make(NAME, false))
}

fn random() -> ultar_eap::Random {
    Box::new(|b| getrandom::getrandom(b).is_ok())
}

fn trust(c: &Certificates, domain: Option<&str>) -> Trust {
    Trust::Certificate {
        pem: c.authority.clone(),
        domain: domain.map(str::to_owned),
    }
}

fn profile(method: Method) -> Profile {
    Profile {
        method,
        identity: "mona@firma.example".into(),
        outer: None,
        trust: trust(certificates(), Some("firma.example")),
    }
}

fn password() -> Zeroizing<String> {
    Zeroizing::new("Sesam öffne dich".into())
}

fn methods() -> Vec<(u8, Method)> {
    let c = certificates();
    vec![
        (
            kind::TLS,
            Method::Tls {
                chain: c.device.clone(),
                key: Zeroizing::new(c.device_key.clone()),
            },
        ),
        (
            kind::PEAP,
            Method::Peap {
                password: password(),
            },
        ),
        (
            kind::TTLS,
            Method::TtlsPap {
                password: password(),
            },
        ),
        (
            kind::TTLS,
            Method::TtlsMschapV2 {
                password: password(),
            },
        ),
    ]
}

/// The conversation; the server's side of the key is compared.
fn talk(profile: &Profile, mut server: Server) -> Result<(Key, Server, usize), Reason> {
    let mut peer = Peer::new(profile, random())?;
    let mut say = server.begin();
    for n in 1..200 {
        match peer.receive(&say) {
            Step::Answer(a) => {
                let next = server.receive(&a).ok_or(Reason::Protocol)?;
                if let Some(r) = peer.failed() {
                    // over, whatever the server says now - also "success"
                    assert!(!matches!(peer.receive(&next), Step::Done(_)));
                    return Err(r);
                }
                say = next;
            }
            Step::Done(key) => {
                assert_eq!(
                    server.key.as_deref(),
                    Some(&key[..]),
                    "both have the same key"
                );
                return Ok((key, server, n));
            }
            Step::Failed(r) => return Err(r),
            Step::Nothing => panic!("no answer to {say:02x?}"),
        }
    }
    panic!("no end");
}

fn refused(p: &Profile, s: Server) -> Option<Reason> {
    talk(p, s).err()
}

#[test]
fn every_method_over_both_versions() {
    for versions in [TLS12, TLS13] {
        for (kind, method) in methods() {
            for (fragment, bind) in [(1000, true), (100, false)] {
                let wish = Wish {
                    versions,
                    fragment,
                    bind,
                    ..Wish::new(kind)
                };
                let r = talk(&profile(method.clone()), Server::new(wish, certificates()));
                let (key, server, _) = r.unwrap_or_else(|r| panic!("type {kind}: {r}"));
                assert_ne!(*key, [0; 64]);
                // before the tunnel stood nobody could read who it is (with a certificate the name
                // is in it)
                let outer = match kind {
                    kind::TLS => "mona@firma.example",
                    _ => "anonymous@firma.example",
                };
                assert_eq!(server.outer.as_deref(), Some(outer));
            }
        }
    }
}

#[test]
fn a_wrong_password_is_refused() {
    for versions in [TLS12, TLS13] {
        for (kind, method) in methods().into_iter().skip(1) {
            let wish = Wish {
                password: "ein anderes".into(),
                versions,
                ..Wish::new(kind)
            };
            let got = refused(&profile(method), Server::new(wish, certificates()));
            assert_eq!(got, Some(Reason::Refused), "type {kind}");
        }
    }
}

/// Whoever puts up an access point of the same name has no certificate for it: the password never
/// leaves the device.
#[test]
fn a_server_without_the_right_certificate() {
    let stranger = Certificates::make(NAME, false);
    let old = Certificates::make(NAME, true);
    let (kind, method) = methods().remove(2); // the password itself would go into the tunnel
    for versions in [TLS12, TLS13] {
        let wish = Wish {
            versions,
            ..Wish::new(kind)
        };
        let p = profile(method.clone());
        assert_eq!(
            refused(&p, Server::new(wish.clone(), &stranger)),
            Some(Reason::Untrusted)
        );
        let p = Profile {
            trust: trust(&old, None),
            ..p
        };
        assert_eq!(
            refused(&p, Server::new(wish.clone(), &old)),
            Some(Reason::Expired)
        );
        for (domain, fits) in [
            ("firma.example", true),
            (NAME, true),
            ("Radius.Firma.Example.", true),
            ("irma.example", false),
            ("mail.firma.example", false),
            ("example.firma", false),
        ] {
            let p = Profile {
                trust: trust(certificates(), Some(domain)),
                ..profile(method.clone())
            };
            let want = if fits { None } else { Some(Reason::WrongName) };
            assert_eq!(
                refused(&p, Server::new(wish.clone(), certificates())),
                want,
                "{domain}"
            );
        }
        let p = Profile {
            trust: Trust::Public {
                domain: NAME.into(),
            },
            ..profile(method.clone())
        };
        assert_eq!(
            refused(&p, Server::new(wish.clone(), certificates())),
            Some(Reason::Untrusted)
        );
    }
}

/// A small network without an authority: the server's own certificate is the one that is trusted.
#[test]
fn the_servers_own_certificate_as_the_trusted_one() {
    let c = certificates();
    let p = |pem: &str| Profile {
        trust: Trust::Certificate {
            pem: pem.into(),
            domain: None,
        },
        ..profile(methods().remove(1).1)
    };
    assert_eq!(
        refused(&p(&c.server), Server::new(Wish::new(kind::PEAP), c)),
        None
    );
    let other = Certificates::make(NAME, false);
    let got = refused(&p(&other.server), Server::new(Wish::new(kind::PEAP), c));
    assert_eq!(got, Some(Reason::Untrusted));
}

#[test]
fn a_server_that_does_not_know_the_password() {
    for i in [1, 3] {
        let (kind, method) = methods().remove(i);
        let wish = Wish {
            impostor: true,
            ..Wish::new(kind)
        };
        let got = refused(&profile(method), Server::new(wish, certificates()));
        assert_eq!(got, Some(Reason::Impostor), "type {kind}");
    }
}

#[test]
fn a_certificate_of_a_stranger_is_refused_by_the_server() {
    let other = Certificates::make(NAME, false);
    let method = Method::Tls {
        chain: other.device.clone(),
        key: Zeroizing::new(other.device_key.clone()),
    };
    for versions in [TLS12, TLS13] {
        let wish = Wish {
            versions,
            ..Wish::new(kind::TLS)
        };
        let got = refused(&profile(method.clone()), Server::new(wish, certificates()));
        assert_eq!(got, Some(Reason::Refused));
    }
}

#[test]
fn profiles_that_check_nothing_cannot_be_made() {
    let p = |trust| Profile {
        trust,
        ..profile(methods().remove(1).1)
    };
    for t in [
        Trust::Public {
            domain: String::new(),
        },
        Trust::Public {
            domain: " . ".into(),
        },
        Trust::Certificate {
            pem: String::new(),
            domain: None,
        },
        Trust::Certificate {
            pem: "-----BEGIN CERTIFICATE-----\nxx\n".into(),
            domain: None,
        },
        Trust::Certificate {
            pem: certificates().authority.clone(),
            domain: Some(".".into()),
        },
    ] {
        assert_eq!(
            Peer::new(&p(t.clone()), random()).err(),
            Some(Reason::Profile),
            "{t:?}"
        );
    }
    let no_key = Method::Tls {
        chain: certificates().device.clone(),
        key: Zeroizing::new("x".into()),
    };
    assert_eq!(
        Peer::new(&profile(no_key), random()).err(),
        Some(Reason::Profile)
    );
}

/// Four bytes anybody can send: a success counts only once this side is satisfied.
#[test]
fn a_success_too_early_is_none() {
    let mut server = Server::new(Wish::new(kind::PEAP), certificates());
    let mut peer = Peer::new(&profile(methods().remove(1).1), random()).unwrap();
    let mut say = server.begin();
    let mut steps = 0;
    loop {
        if server.key.is_none() {
            for id in 0..=255 {
                assert!(
                    matches!(peer.receive(&end(SUCCESS, id)), Step::Nothing),
                    "step {steps}"
                );
            }
        }
        match peer.receive(&say) {
            Step::Answer(a) => say = server.receive(&a).unwrap(),
            Step::Done(_) => break,
            _ => panic!("step {steps}"),
        }
        steps += 1;
    }
    assert!(steps > 6);
}

#[test]
fn a_repeated_request_gets_the_same_answer_and_another_method_a_no() {
    let mut server = Server::new(Wish::new(kind::PEAP), certificates());
    let mut peer = Peer::new(&profile(methods().remove(1).1), random()).unwrap();
    let mut answer = |b: &[u8]| match peer.receive(b) {
        Step::Answer(a) => a,
        _ => vec![],
    };
    assert_eq!(
        answer(&packet(1, 5, kind::TLS, &[0x20])),
        packet(2, 5, kind::NAK, &[kind::PEAP])
    );
    let hello = packet(1, 6, kind::NOTIFICATION, b"hello");
    assert_eq!(answer(&hello), packet(2, 6, kind::NOTIFICATION, &[]));
    let start = {
        let a = answer(&server.begin());
        server.receive(&a).unwrap()
    };
    let hello = answer(&start);
    assert!(hello.len() > 100);
    assert_eq!(answer(&start), hello, "not a second conversation");
    assert!(
        answer(&packet(1, 77, kind::TLS, &[0x20])).is_empty(),
        "once begun no other method"
    );
}
