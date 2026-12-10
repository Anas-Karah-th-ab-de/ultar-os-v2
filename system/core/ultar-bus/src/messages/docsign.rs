//! Contract of the document signing service (`ultar-docsignd`, OFFEN-PLAN 11.3): the person's
//! signing key stays in the service; an app gets a signature over the digest of a document,
//! never the key.
//!
//! * `docsign.signer` – the person in front, their signing certificate (made with the key at
//!   the first signature; empty before) and the name it carries;
//! * `docsign.sign_pdf` – the CMS signature (PAdES baseline B-B, ECDSA P-256 with SHA-256,
//!   detached) over the SHA-256 of a PDF's covered bytes. The service asks the person in the
//!   system dialog first (`sysdialog.doc_sign`: the app and the document by name); without
//!   their yes nothing is signed.
//!
//! The bus policy decides which apps may ask (the PDF reader). The question of the system
//! dialog, `sysdialog.doc_sign` ([`AskDocSign`]), is defined here, in one place.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "docsign";
/// Length of the digest a signature covers (SHA-256).
pub const DIGEST_LEN: usize = 32;
/// Longest document name shown in the question.
pub const MAX_DOCUMENT_NAME: usize = 128;

/// `docsign.signer` – who signs here.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Signer;

/// Answer to [`Signer`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SignerReply {
    /// The name the signature carries (the person in front); empty when nobody is.
    pub name: String,
    /// The certificate (X.509, DER); empty until the first signature made the key.
    pub certificate: Vec<u8>,
}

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
    /// The key could not be made, read or used.
    Failed,
}

/// Answer to [`SignPdf`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SignPdfReply {
    /// What happened.
    pub outcome: SignOutcome,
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
version_one!(Signer, SignerReply, SignPdf, SignPdfReply, AskDocSign, DocSignReply);

impl Call for AskDocSign {
    const SERVICE: &'static str = super::sysdialog::SERVICE;
    const METHOD: &'static str = "doc_sign";
    type Reply = DocSignReply;
}

impl Call for Signer {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "signer";
    type Reply = SignerReply;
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
        for outcome in [
            SignOutcome::Signed(vec![0x30, 0]),
            SignOutcome::Declined,
            SignOutcome::NoPerson,
        ] {
            let r = SignPdfReply { outcome };
            assert_eq!(decode::<SignPdfReply>(&encode(&r).unwrap()).unwrap(), r);
        }
        assert_eq!(<SignPdf as Call>::METHOD, "sign_pdf");
    }
}
