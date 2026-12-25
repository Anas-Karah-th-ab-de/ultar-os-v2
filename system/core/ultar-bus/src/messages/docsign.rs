//! Contract of the document signing service (`ultar-docsignd`, OFFEN-PLAN 11.3): the person's
//! signing key stays in the service; an app gets a signature over the digest of a document,
//! never the key.
//!
//! * `docsign.sign_pdf` – the CMS signature (PAdES baseline B-B, ECDSA P-256 with SHA-256,
//!   detached) over the SHA-256 of a PDF's covered bytes; with a time stamp of the provider the
//!   person has entered ([`PROVIDER_SETTING`], baseline B-T), if there is one and it answers. The
//!   service asks the person in the system dialog first (`sysdialog.doc_sign`: the app and the
//!   document by name); without their yes nothing is signed.
//! * `docsign.forget_provider` – the person enters the provider anew: the next time stamp may
//!   come from another authority than those before.
//!
//! The bus policy decides which apps may ask (the PDF reader; forgetting: the Settings app). The
//! question of the system dialog, `sysdialog.doc_sign` ([`AskDocSign`]), is defined here, in one
//! place.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "docsign";
/// Length of the digest a signature covers (SHA-256).
pub const DIGEST_LEN: usize = 32;
/// Most bytes of a signature, with a time stamp and the certificates of its provider: the room
/// the document has to keep.
pub const MAX_SIGNATURE: usize = 16 * 1024;
/// The person's setting with the address of their provider of time stamps; empty: none.
pub const PROVIDER_SETTING: &str = "privacy.time_stamp";
/// Longest document name shown in the question.
pub const MAX_DOCUMENT_NAME: usize = 128;

/// `docsign.sign_pdf` – sign a PDF's digest.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SignPdf {
    /// SHA-256 of the bytes the signature covers (`/ByteRange`).
    pub digest: Vec<u8>,
    /// The document's name, shown in the question (cut to [`MAX_DOCUMENT_NAME`]).
    pub document: String,
}

/// Answer to [`SignPdf`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum SignOutcome {
    /// The CMS `ContentInfo` (DER) for the signature dictionary's `/Contents`.
    Signed(Vec<u8>),
    /// The person said no (or did not answer).
    Declined,
    /// Nobody is signed in.
    NoPerson,
    /// The digest does not have [`DIGEST_LEN`] bytes.
    BadDigest,
    /// Another signature is being asked for; one at a time.
    Busy,
    /// The key could not be made, read or used.
    Failed,
}

/// Whether a signature carries a time stamp.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub enum TimeStamp {
    /// The person has entered no provider: signatures are made without one.
    #[default]
    None,
    /// It does; the service has checked it.
    Made {
        /// Who made it, as its certificate says.
        by: String,
    },
    /// A provider is entered, but it did not answer or its answer was not in order: the
    /// signature is made without a time stamp.
    Missing,
    /// The answer leads to another authority than the time stamps before: the signature is made
    /// without it, until the person enters the provider anew.
    Changed,
}

/// Answer to [`SignPdf`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SignPdfReply {
    /// What happened.
    pub outcome: SignOutcome,
    /// The time stamp of a signature that was made.
    pub time_stamp: TimeStamp,
}

impl From<SignOutcome> for SignPdfReply {
    fn from(outcome: SignOutcome) -> SignPdfReply {
        let time_stamp = TimeStamp::None;
        SignPdfReply {
            outcome,
            time_stamp,
        }
    }
}

/// `docsign.forget_provider` – what is known of the person's provider of time stamps is no longer
/// asked for.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ForgetProvider {}

/// Answer to [`ForgetProvider`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ForgetProviderReply {
    /// Something was known.
    pub known: bool,
}

/// `sysdialog.doc_sign` – the signing service asks the person in front (system dialog,
/// trusted frame) whether `document` may be signed with their signature for `app_name`.
/// No answer in time counts as no.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AskDocSign {
    /// The app that asks for the signature (its identity on the bus, `app.pdf`).
    pub app_name: String,
    /// The document's name (data, shown as plain text).
    pub document: String,
    /// The name the signature carries.
    pub signer: String,
}

/// Answer to [`AskDocSign`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DocSignReply {
    /// The person said yes.
    pub accept: bool,
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(SignPdf, AskDocSign, DocSignReply, ForgetProvider);
version_one!(ForgetProviderReply);

// 2: who made the time stamp, and that its authority is another one
impl Message for SignPdfReply {
    const VERSION: u16 = 2;
}

impl Call for AskDocSign {
    const SERVICE: &'static str = super::sysdialog::SERVICE;
    const METHOD: &'static str = "doc_sign";
    type Reply = DocSignReply;
}

impl Call for ForgetProvider {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "forget_provider";
    type Reply = ForgetProviderReply;
}

impl Call for SignPdf {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "sign_pdf";
    type Reply = SignPdfReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn requests_and_answers_round_trip() {
        let s = SignPdf {
            digest: vec![7; DIGEST_LEN],
            document: "Vertrag.pdf".into(),
        };
        assert_eq!(decode::<SignPdf>(&encode(&s).unwrap()).unwrap(), s);
        let by = "Zeit Beispiel".to_owned();
        for (outcome, time_stamp) in [
            (SignOutcome::Signed(vec![0x30, 0]), TimeStamp::Made { by }),
            (SignOutcome::Signed(vec![0x30, 0]), TimeStamp::Changed),
            (SignOutcome::Declined, TimeStamp::None),
            (SignOutcome::NoPerson, TimeStamp::None),
            (SignOutcome::Busy, TimeStamp::Missing),
        ] {
            let r = SignPdfReply {
                outcome,
                time_stamp,
            };
            assert_eq!(decode::<SignPdfReply>(&encode(&r).unwrap()).unwrap(), r);
        }
        assert_eq!(<ForgetProvider as Call>::METHOD, "forget_provider");
        assert_eq!(<SignPdf as Call>::METHOD, "sign_pdf");
    }
}
