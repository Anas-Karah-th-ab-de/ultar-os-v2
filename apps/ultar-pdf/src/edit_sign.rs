//! Signing digitally (OFFEN-PLAN 11.3, `docs/archiv/integration/ultar-docsign.md`): the reader writes
//! the signature update with an invisible signature field on the shown page
//! (`ultar_office::pdfedit::sign`), sends only the SHA-256 of the covered bytes to the
//! signing service (`docsign.sign_pdf`) and puts the CMS signature it gets into the room
//! left for it. The person says yes in the system dialog, which the service opens; the key
//! never comes into the reader, which reads untrusted files.
//!
//! The signature is the last change: like every change it is in the file once saved, and
//! "undo" takes it back before that.

use crate::app::App;
use crate::edit::{error_key, now, ChangeWork};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::docsign::{SignOutcome, SignPdf};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::Client;
use ultar_office::pdfedit::sign::{self, Signing};
use ultar_ui::ui::UiError;

/// Who makes the signature: the signing service on the bus, a stand-in in tests.
pub trait SignPort: Send + Sync {
    /// The CMS signature over `digest` for the document named `document` (asks the person).
    fn sign(&self, digest: [u8; 32], document: &str) -> SignOutcome;
}

/// The signing service on the bus.
pub struct BusSigner(pub Client);

impl SignPort for BusSigner {
    fn sign(&self, digest: [u8; 32], document: &str) -> SignOutcome {
        let call = SignPdf {
            digest: digest.to_vec(),
            document: document.to_owned(),
        };
        // the service waits for the person in the system dialog: a little longer than it
        let wait = Duration::from_millis(CALL_TIMEOUT_MS + 5_000);
        self.0
            .call(&call, wait)
            .map_or(SignOutcome::Failed, |r| r.outcome)
    }
}

/// The message key of a signature that was not made.
pub fn refused_key(outcome: &SignOutcome) -> &'static str {
    match outcome {
        SignOutcome::Signed(_) => "pdf.sign.done",
        SignOutcome::Declined => "pdf.sign.declined",
        SignOutcome::NoPerson => "pdf.sign.no_person",
        SignOutcome::Busy => "pdf.sign.busy",
        SignOutcome::BadDigest | SignOutcome::Failed => "pdf.sign.failed",
    }
}

impl App {
    /// The signing service (`None`: no bus; the button is not shown).
    pub fn set_signer(&mut self, port: Option<Arc<dyn SignPort>>) {
        self.edit.writing.signer = port;
    }

    /// "Sign digitally": the signature on the shown page, after the person's yes.
    pub(crate) fn digital_sign(&mut self) -> Result<(), UiError> {
        let Some(port) = self.edit.writing.signer.clone() else {
            return Ok(());
        };
        let page = self.view.page;
        let document = self.title_name().unwrap_or_default();
        let stamp = now();
        let work: ChangeWork = Box::new(move |bytes| {
            let who = Signing {
                name: "",
                stamp: &stamp,
            };
            let prepared = sign::prepare(&bytes, page, &who).map_err(error_key)?;
            match port.sign(prepared.digest(), &document) {
                SignOutcome::Signed(cms) => prepared.finish(&cms).ok_or("pdf.sign.failed"),
                other => Err(refused_key(&other)),
            }
        });
        self.run_change(work, Some(page), ("pdf.sign.asking", "pdf.sign.done"));
        self.rebuild()
    }
}
