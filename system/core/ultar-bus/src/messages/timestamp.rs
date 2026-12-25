//! Contract of the time stamp service (`ultar-stampd`, OFFEN-PLAN 11.3): the way of a time
//! stamp request (RFC 3161) to the provider the person has entered in the settings, and of the
//! answer back.
//!
//! * `timestamp.stamp` – hands a request over and gives the provider's answer as it came. The
//!   service judges nothing: who asks has to check the answer (its signature, the digest and
//!   the number asked with).
//!
//! The bus policy lets only the signing service ask (`system.docsignd`): it holds the keys and
//! has no way into the network, this service has the way and holds nothing.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "timestamp";
/// Longest request (a digest, a number and their names).
pub const MAX_QUESTION: usize = 256;
/// Longest address of a provider.
pub const MAX_ADDRESS: usize = 512;
/// Longest answer: a signature with the provider's certificates.
pub const MAX_ANSWER: usize = 32 * 1024;
/// How long the caller waits for the answer.
pub const CALL_TIMEOUT_MS: u64 = 12_000;

/// Whether `text` is an address a provider can have: `http://` or `https://`, a host, no space
/// and no control character. (Without `https` nobody can read or change more than the digest and
/// the answer, and the answer is signed.)
pub fn is_address(text: &str) -> bool {
    let rest = text.strip_prefix("https://");
    let rest = rest.or_else(|| text.strip_prefix("http://"));
    let host = rest.and_then(|r| r.split(['/', '?', '#']).next());
    let begins = |c: char| c.is_ascii_alphanumeric() || c == '[';
    let named = host.is_some_and(|h| h.starts_with(begins));
    // (a name before "@" could pass for the host)
    named && !text.contains('@') && plain(text)
}

fn plain(text: &str) -> bool {
    text.len() <= MAX_ADDRESS && text.bytes().all(|b| b.is_ascii_graphic())
}

/// `timestamp.stamp` – ask the provider.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Stamp {
    /// The `TimeStampReq` (DER).
    pub question: Vec<u8>,
    /// The provider's address ([`is_address`]).
    pub address: String,
}

/// What came of it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum StampOutcome {
    /// The provider's `TimeStampResp` (DER), not checked.
    Answer(Vec<u8>),
    /// The provider could not be reached, or what it said was no answer to such a request.
    Unreachable,
    /// Another request is under way; one at a time.
    Busy,
}

/// Answer to [`Stamp`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct StampReply {
    /// What happened.
    pub outcome: StampOutcome,
}

// 2: the address stands in the request (it was in a file of the system)
impl Message for Stamp {
    const VERSION: u16 = 2;
}

impl Message for StampReply {
    const VERSION: u16 = 2;
}

impl Call for Stamp {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "stamp";
    type Reply = StampReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn an_address_names_a_host_on_the_web() {
        for good in [
            "https://stamp.example",
            "http://stamp.example:3161/tsr?a=1",
            "https://[2001:db8::1]/tsr",
        ] {
            assert!(is_address(good), "{good}");
        }
        let long = format!("https://stamp.example/{}", "a".repeat(MAX_ADDRESS));
        for bad in [
            "",
            "stamp.example/tsr",
            "ftp://stamp.example",
            "https://",
            "https:///tsr",
            "https://stamp.example/a b",
            "https://stamp.example\n",
            "https://bank.example@stamp.example",
            "https://zeit.ä.example",
            &long,
        ] {
            assert!(!is_address(bad), "{bad}");
        }
    }

    #[test]
    fn a_question_and_every_answer_round_trip() {
        let q = Stamp {
            question: vec![0x30; MAX_QUESTION],
            address: "https://stamp.example/tsr".into(),
        };
        assert_eq!(decode::<Stamp>(&encode(&q).unwrap()).unwrap(), q);
        for outcome in [
            StampOutcome::Answer(vec![1; MAX_ANSWER]),
            StampOutcome::Unreachable,
            StampOutcome::Busy,
        ] {
            let r = StampReply { outcome };
            assert_eq!(decode::<StampReply>(&encode(&r).unwrap()).unwrap(), r);
        }
    }
}
