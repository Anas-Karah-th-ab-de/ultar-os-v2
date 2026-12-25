//! Networks that ask for a sign-in, 802.1X (re-exported from `net`; OFFEN-PLAN 8.5): a company's or
//! a university's Wi-Fi ([`JoinSignIn`], `net.join_sign_in`) and a cable behind a switch that does
//! the same ([`SetWiredSignIn`], `net.set_wired_sign_in`; the retained topic [`WiredSignIn`],
//! `net.wired_sign_in`).
//!
//! Which server is the right one has to be said: [`SignIn::authority`] or [`SignIn::domain`].
//! Without either the answer is [`SignInProblem::Incomplete`]; there is no way to leave the check
//! out.

use super::{JoinOutcome, NetReply, SERVICE};
use crate::message::{Call, Message, Topic};
use crate::messages::auth::Secret;
use serde::{Deserialize, Serialize};

/// How the device shows who it is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SignInMethod {
    /// PEAP with MS-CHAPv2: Windows servers, most companies and universities.
    #[default]
    Peap,
    /// EAP-TTLS with MS-CHAPv2.
    TtlsMschapV2,
    /// EAP-TTLS with the password itself inside the tunnel (PAP).
    TtlsPap,
    /// EAP-TLS: a certificate of this device.
    Certificate,
}

/// What a person or an administrator says about the sign-in.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SignIn {
    /// How.
    pub method: SignInMethod,
    /// Name: `name`, `name@realm` or `DOMAIN\name`.
    pub identity: String,
    /// The name said before the server is checked (`None`: `anonymous`, with the realm).
    pub outer: Option<String>,
    /// Password (every method but [`SignInMethod::Certificate`]; never logged).
    pub password: Option<Secret>,
    /// The operator's certificate, PEM (`None`: the public authorities; then `domain` is needed).
    pub authority: Option<String>,
    /// The server's name or the domain it lies in.
    pub domain: Option<String>,
    /// With [`SignInMethod::Certificate`]: the device's certificate with its chain, PEM.
    pub certificate: Option<String>,
    /// Its key, PEM without a password (never logged).
    pub key: Option<Secret>,
}

/// Why a sign-in did not work, where [`JoinOutcome`] is too coarse.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum SignInProblem {
    /// Something is missing in [`SignIn`] or cannot be read.
    Incomplete,
    /// The server's certificate does not lead to the trusted one.
    Untrusted,
    /// It is for another name.
    WrongName,
    /// It is not valid now – or this device's clock is wrong.
    Expired,
    /// The server says no: name or password wrong, an account that is locked.
    Refused,
    /// The server does not know the password it asked for.
    Impostor,
    /// The server asks for another method.
    OtherMethod,
    /// The server broke the protocol, or did not answer.
    Protocol,
    /// The service that does the sign-in is not there.
    NoService,
}

/// `net.join_sign_in` – join a Wi-Fi network that asks for a sign-in.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct JoinSignIn {
    /// Name of the network.
    pub ssid: String,
    /// The sign-in.
    pub sign_in: SignIn,
    /// Save it (0600, reconnected automatically).
    pub remember: bool,
}

/// Answer to [`JoinSignIn`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct JoinSignInReply {
    /// The result.
    pub outcome: JoinOutcome,
    /// What the sign-in stopped at.
    pub problem: Option<SignInProblem>,
}

/// `net.set_wired_sign_in` – the sign-in for cables (`None`: none; it is asked for by the switch,
/// and a cable without one works as before).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SetWiredSignIn {
    /// The sign-in.
    pub sign_in: Option<SignIn>,
}

/// Where a cable's sign-in is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SignInPhase {
    /// None is set.
    #[default]
    Off,
    /// Set; no cable asks for it.
    Waiting,
    /// The server is being spoken to.
    Working,
    /// Signed in.
    Done,
    /// Refused; tried again after a while.
    Failed,
}

/// `net.wired_sign_in` – the sign-in at a cable (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct WiredSignIn {
    /// Where it is.
    pub phase: SignInPhase,
    /// The interface that asked.
    pub interface: Option<String>,
    /// The name it is done with.
    pub identity: Option<String>,
    /// How.
    pub method: Option<SignInMethod>,
    /// Why it failed.
    pub problem: Option<SignInProblem>,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    SignIn,
    JoinSignIn,
    JoinSignInReply,
    SetWiredSignIn,
    WiredSignIn
);

impl Call for JoinSignIn {
    type Reply = JoinSignInReply;
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "join_sign_in";
}

impl Call for SetWiredSignIn {
    type Reply = NetReply;
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "set_wired_sign_in";
}

impl Topic for WiredSignIn {
    const TOPIC: &'static str = "net.wired_sign_in";
    const RETAINED: bool = true;
}
