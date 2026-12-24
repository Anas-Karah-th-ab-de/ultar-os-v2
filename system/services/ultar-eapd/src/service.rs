//! The sessions, and the bus side.

use std::time::{Duration, Instant};
use ultar_bus::messages::eap::{Begin, Begun, End, Ended, MasterKey, Packet, Said, SERVICE};
use ultar_bus::messages::net::{SignIn, SignInMethod, SignInProblem};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_eap::{Method, Peer, Profile, Reason, Step, Trust};
use ultar_svckit::{Bus, Service};
use zeroize::Zeroizing;

/// Attempts at once: the Wi-Fi cards and the cables of one device.
const MAX_SESSIONS: usize = 8;
/// An attempt nobody goes on with is forgotten after this long.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(90);

/// What the bus calls a reason.
pub fn problem(r: Reason) -> SignInProblem {
    match r {
        Reason::Profile => SignInProblem::Incomplete,
        Reason::Untrusted => SignInProblem::Untrusted,
        Reason::WrongName => SignInProblem::WrongName,
        Reason::Expired => SignInProblem::Expired,
        Reason::Refused => SignInProblem::Refused,
        Reason::Impostor => SignInProblem::Impostor,
        Reason::NoCommonMethod => SignInProblem::OtherMethod,
        Reason::Protocol => SignInProblem::Protocol,
    }
}

/// The sign-in as the protocol part takes it; `None`: something is missing.
pub fn profile(s: &SignIn) -> Option<Profile> {
    let filled = |t: &Option<String>| t.clone().filter(|t| !t.trim().is_empty());
    let secret = |s: &Option<ultar_bus::messages::auth::Secret>| {
        let s = s.as_ref().filter(|s| !s.is_empty())?;
        Some(Zeroizing::new(s.expose().to_owned()))
    };
    let password = || secret(&s.password);
    let trust = match (filled(&s.authority), filled(&s.domain)) {
        (Some(pem), domain) => Trust::Certificate { pem, domain },
        (None, Some(domain)) => Trust::Public { domain },
        (None, None) => return None,
    };
    let method = match s.method {
        SignInMethod::Peap => Method::Peap {
            password: password()?,
        },
        SignInMethod::TtlsMschapV2 => Method::TtlsMschapV2 {
            password: password()?,
        },
        SignInMethod::TtlsPap => Method::TtlsPap {
            password: password()?,
        },
        SignInMethod::Certificate => Method::Tls {
            chain: filled(&s.certificate)?,
            key: secret(&s.key)?,
        },
    };
    Some(Profile {
        method,
        identity: Some(s.identity.trim().to_owned()).filter(|i| !i.is_empty())?,
        outer: filled(&s.outer),
        trust,
    })
}

struct Session {
    number: u32,
    peer: Peer,
    used: Instant,
}

/// The sign-in service.
#[derive(Default)]
pub struct EapService {
    sessions: Vec<Session>,
    last: u32,
}

impl EapService {
    /// Opens a session.
    pub fn begin(&mut self, s: &SignIn) -> Begun {
        let refuse = |p| Begun {
            session: None,
            problem: Some(p),
        };
        let Some(profile) = profile(s) else {
            return refuse(SignInProblem::Incomplete);
        };
        let random = Box::new(|b: &mut [u8]| getrandom::getrandom(b).is_ok());
        let peer = match Peer::new(&profile, random) {
            Ok(p) => p,
            Err(r) => return refuse(problem(r)),
        };
        self.sessions.retain(|s| s.used.elapsed() < FORGOTTEN_AFTER);
        if self.sessions.len() >= MAX_SESSIONS {
            self.sessions.remove(0);
        }
        self.last = self.last.wrapping_add(1);
        self.sessions.push(Session {
            number: self.last,
            peer,
            used: Instant::now(),
        });
        Begun {
            session: Some(self.last),
            problem: None,
        }
    }

    /// A packet of the server.
    pub fn packet(&mut self, p: &Packet) -> Said {
        let Some(s) = self.sessions.iter_mut().find(|s| s.number == p.session) else {
            return Said {
                problem: Some(SignInProblem::Protocol),
                ..Said::default()
            };
        };
        s.used = Instant::now();
        let step = s.peer.receive(&p.packet);
        let mut said = Said {
            problem: s.peer.failed().map(problem),
            ..Said::default()
        };
        match step {
            Step::Answer(a) => said.answer = Some(a),
            Step::Done(key) => {
                let mut half = MasterKey([0; 32]);
                half.0.copy_from_slice(&key[..32]);
                said.key = Some(half);
            }
            Step::Failed(r) => said.problem = Some(problem(r)),
            Step::Nothing => {}
        }
        if said.key.is_some() || said.problem.is_some() {
            self.end(p.session);
        }
        said
    }

    /// Forgets a session.
    pub fn end(&mut self, session: u32) {
        self.sessions.retain(|s| s.number != session);
    }
}

impl Service for EapService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, _bus: &Bus<'_, Self>) {
        let m = request.method();
        let _ = if m == Begin::METHOD {
            request.respond::<Begin>(|b| Ok(self.begin(&b.sign_in)))
        } else if m == Packet::METHOD {
            request.respond::<Packet>(|p| Ok(self.packet(&p)))
        } else if m == End::METHOD {
            request.respond::<End>(|e| {
                self.end(e.session);
                Ok(Ended {})
            })
        } else {
            request.fail(ErrorCode::UnknownMethod)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::auth::Secret;

    fn sign_in() -> SignIn {
        SignIn {
            identity: "mona@firma.example".into(),
            password: Some(Secret::new("geheim".into())),
            domain: Some("firma.example".into()),
            ..SignIn::default()
        }
    }

    #[test]
    fn what_is_missing_is_said_before_anything_is_sent() {
        let mut s = EapService::default();
        assert!(s.begin(&sign_in()).session.is_some());
        let none = |f: fn(&mut SignIn)| {
            let mut i = sign_in();
            f(&mut i);
            i
        };
        for i in [
            none(|i| i.domain = None),
            none(|i| i.domain = Some("  ".into())),
            none(|i| i.identity = " ".into()),
            none(|i| i.password = None),
            none(|i| i.password = Some(Secret::default())),
            none(|i| i.method = SignInMethod::Certificate),
            none(|i| i.authority = Some("not a certificate".into())),
        ] {
            let b = s.begin(&i);
            assert_eq!(
                (b.session, b.problem),
                (None, Some(SignInProblem::Incomplete))
            );
        }
    }

    #[test]
    fn sessions_are_apart_and_do_not_pile_up() {
        let mut s = EapService::default();
        let first = s.begin(&sign_in()).session.unwrap_or_default();
        let ask = |session| Packet {
            session,
            packet: vec![1, 7, 0, 5, 1],
        };
        let said = s.packet(&ask(first));
        let answer = said.answer.unwrap_or_default();
        assert_eq!(answer[..5], [2, 7, 0, 28, 1], "the outer name");
        assert!(answer.ends_with(b"anonymous@firma.example"));
        for _ in 0..MAX_SESSIONS {
            s.begin(&sign_in());
        }
        assert_eq!(s.sessions.len(), MAX_SESSIONS);
        assert_eq!(
            s.packet(&ask(first)).problem,
            Some(SignInProblem::Protocol),
            "the oldest made room"
        );
        s.end(s.last);
        assert_eq!(s.sessions.len(), MAX_SESSIONS - 1);
    }

    #[test]
    fn a_failure_of_the_server_ends_the_session() {
        let mut s = EapService::default();
        let session = s.begin(&sign_in()).session.unwrap_or_default();
        let said = s.packet(&Packet {
            session,
            packet: vec![4, 1, 0, 4],
        });
        assert_eq!(said.problem, Some(SignInProblem::Refused));
        assert!(s.sessions.is_empty());
    }
}
