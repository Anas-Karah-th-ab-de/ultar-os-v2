//! `eap` – the sign-in service (`ultar-eapd`, OFFEN-PLAN 8.5). It speaks EAP and TLS with a server
//! nobody has checked yet, so it has no right and no network of its own: the network service (the
//! only one that may call it) carries the packets.
//!
//! [`Begin`] opens a session for one attempt, [`Packet`] hands over what the server said and brings
//! back what to answer – and at the end the key; [`End`] forgets the session.

use super::net::{SignIn, SignInProblem};
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "eap";

/// `eap.begin` – a new attempt.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Begin {
    /// With this sign-in.
    pub sign_in: SignIn,
}

/// Answer to [`Begin`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Begun {
    /// The session's number.
    pub session: Option<u32>,
    /// Why there is none.
    pub problem: Option<SignInProblem>,
}

/// `eap.packet` – an EAP packet of the server.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Packet {
    /// The session.
    pub session: u32,
    /// The packet.
    pub packet: Vec<u8>,
}

/// The key of a finished sign-in: the pairwise master key of a Wi-Fi network. Never printed.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(transparent)]
pub struct MasterKey(pub [u8; 32]);

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(<hidden>)")
    }
}

impl Drop for MasterKey {
    fn drop(&mut self) {
        self.0.iter_mut().for_each(|b| *b = 0);
        std::hint::black_box(&self.0);
    }
}

/// Answer to [`Packet`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Said {
    /// Goes back to the server.
    pub answer: Option<Vec<u8>>,
    /// Signed in.
    pub key: Option<MasterKey>,
    /// Over, without success (`answer` still goes out first).
    pub problem: Option<SignInProblem>,
}

/// `eap.end` – the attempt is over.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct End {
    /// The session.
    pub session: u32,
}

/// Answer to [`End`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ended {}

macro_rules! call {
    ($c:ty, $method:literal, $reply:ty) => {
        impl Message for $c {
            const VERSION: u16 = 1;
        }
        impl Message for $reply {
            const VERSION: u16 = 1;
        }
        impl Call for $c {
            type Reply = $reply;
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
        }
    };
}
call!(Begin, "begin", Begun);
call!(Packet, "packet", Said);
call!(End, "end", Ended);
