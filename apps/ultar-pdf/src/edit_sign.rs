//! Signing digitally (OFFEN-PLAN 11.3, `docs/integration/ultar-docsign.md`): the reader writes
//! the signature update with an invisible signature field on the shown page
//! (`ultar_office::pdfedit::sign`), sends only the SHA-256 of the covered bytes to the
//! signing service (`docsign.sign_pdf`) and puts the CMS signature it gets into the room
//! left for it. The person says yes in the system dialog, which the service opens; the key
//! never comes into the reader, which reads untrusted files.
//!
//! The signature is the last change: like every change it is in the file once saved, and
//! "undo" takes it back before that.

use crate::app::App;
use crate::edit::{error_key, now, ChangeWork, EditAsk};
use crate::look;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::docsign::{SignOutcome, SignPdf};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::Client;
use ultar_i18n::calendar::Date;
use ultar_i18n::datefmt::{format_date_ordered, format_time, ClockStyle, DateOrder};
use ultar_office::pdfedit::sign::{self, Prepared, Signing};
use ultar_office::pdfedit::{EditError, FieldId};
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
        self.system.signer = port;
    }

    /// "Sign digitally": the signature on the shown page, after the person's yes.
    pub(crate) fn digital_sign(&mut self) -> Result<(), UiError> {
        let page = self.view.page;
        self.sign_with(page, move |bytes, who| sign::prepare(bytes, page, who))
    }

    /// Signs what `prepare` writes, after the person's yes.
    fn sign_with(
        &mut self,
        page: usize,
        prepare: impl FnOnce(&Arc<Vec<u8>>, &Signing<'_>) -> Result<Prepared, EditError> + Send + 'static,
    ) -> Result<(), UiError> {
        let Some(port) = self.system.signer.clone() else {
            return Ok(());
        };
        let document = self.title_name().unwrap_or_default();
        let stamp = now();
        let work: ChangeWork = Box::new(move |bytes| {
            let who = Signing {
                name: "",
                stamp: &stamp,
            };
            let prepared = prepare(&bytes, &who).map_err(error_key)?;
            match port.sign(prepared.digest(), &document) {
                SignOutcome::Signed(cms) => prepared.finish(&cms).ok_or("pdf.sign.failed"),
                other => Err(refused_key(&other)),
            }
        });
        self.run_change(work, Some(page), ("pdf.sign.asking", "pdf.sign.done"));
        self.rebuild()
    }

    /// A click on a signature field of the document: an empty one asks for the name that is
    /// to be shown in it.
    pub(crate) fn signature_click(&mut self, id: FieldId) -> Result<(), UiError> {
        let field = self.doc.marks.signatures.iter().find(|s| s.id == id);
        let Some(signed) = field.map(|s| s.signed) else {
            return Ok(());
        };
        if signed {
            self.edit.status = Some("pdf.sign.field_signed");
        } else if self.system.signer.is_none() {
            self.edit.status = Some("pdf.sign.no_service");
        } else if self.can_edit() {
            self.edit.ask = Some(EditAsk::Signature(id));
        }
        // the answer stands in the edit bar
        self.edit.bar |= self.edit.ask.is_none();
        self.rebuild()
    }

    /// Signs the field of the question; it shows `name` (as the person typed it, or nothing)
    /// and when it was signed.
    pub(crate) fn sign_field(&mut self, name: &str) -> Result<(), UiError> {
        let Some(EditAsk::Signature(id)) = self.edit.ask.take() else {
            return self.rebuild();
        };
        let mut fields = self.doc.marks.signatures.iter();
        let Some((page, size)) = fields.find(|s| s.id == id).map(|s| (s.page, s.size)) else {
            return self.rebuild();
        };
        let when = self.signed_at();
        let name: String = name.trim().chars().filter(|c| !c.is_control()).collect();
        let look = match self.field_engine() {
            Some(engine) => look::signature(engine, &[name.as_str(), when.as_str()], size),
            None => Vec::new(),
        };
        self.edit.held = None;
        self.edit.bar = true;
        self.sign_with(page, move |bytes, who| {
            sign::prepare_field(bytes, id, who, &look)
        })
    }

    /// "Digitally signed", the date and the time as the person's locale writes them.
    fn signed_at(&self) -> String {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let offset = ultar_i18n::tz::session_offset(unix);
        let tr = self.ui.translator();
        let date = Date::from_unix_seconds(unix, offset)
            .map(|d| format_date_ordered(d, DateOrder::from_env(), tr))
            .unwrap_or_default();
        let secs = (unix + i64::from(offset)).rem_euclid(86_400);
        let (hour, minute) = ((secs / 3600) as u8, (secs / 60 % 60) as u8);
        let time = format_time(hour, minute, ClockStyle::H24, tr);
        let when = format!("{date} {time}");
        tr.t_args("pdf.sign.look", &[("when", ultar_i18n::Arg::Str(&when))])
    }
}
