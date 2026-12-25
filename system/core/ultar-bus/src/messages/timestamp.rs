//! Contract of the time stamp service (`ultar-stampd`, OFFEN-PLAN 11.3): the way of a time
//! stamp request (RFC 3161) to the provider the owner of the device has entered, and of the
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
/// Longest answer: a signature with the provider's certificates.
pub const MAX_ANSWER: usize = 32 * 1024;
/// How long the caller waits for the answer.
pub const CALL_TIMEOUT_MS: u64 = 12_000;

/// `timestamp.stamp` – ask the provider.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Stamp {
    /// The `TimeStampReq` (DER).
    pub question: Vec<u8>,
}

/// What came of it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum StampOutcome {
    /// The provider's `TimeStampResp` (DER), not checked.
    Answer(Vec<u8>),
    /// No provider is entered.
    NoProvider,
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

impl Message for Stamp {
    const VERSION: u16 = 1;
}

impl Message for StampReply {
    const VERSION: u16 = 1;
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
    fn a_question_and_every_answer_round_trip() {
        let q = Stamp {
            question: vec![0x30; MAX_QUESTION],
        };
        assert_eq!(decode::<Stamp>(&encode(&q).unwrap()).unwrap(), q);
        for outcome in [
            StampOutcome::Answer(vec![1; MAX_ANSWER]),
            StampOutcome::NoProvider,
            StampOutcome::Unreachable,
            StampOutcome::Busy,
        ] {
            let r = StampReply { outcome };
            assert_eq!(decode::<StampReply>(&encode(&r).unwrap()).unwrap(), r);
        }
    }
}
