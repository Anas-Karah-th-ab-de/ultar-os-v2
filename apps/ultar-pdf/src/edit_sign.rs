//! Signing digitally (OFFEN-PLAN 11.3, `docs/archiv/integration/ultar-docsign.md`): the reader has the
//! signature update written, with an invisible signature field on the shown page
//! (`ultar_office::pdfedit::sign`, in the process that reads the document), sends only the
//! SHA-256 of the covered bytes to the signing service (`docsign.sign_pdf`) and puts the CMS
//! signature it gets into the room left for it. The person says yes in the system dialog, which
//! the service opens; the key never comes into the reader, which reads untrusted files.
//!
//! The signature is the last change: like every change it is in the file once saved, and
//! "undo" takes it back before that.

use crate::apart;
use crate::app::App;
use crate::edit::{error_key, now, ChangeWork, Changed, EditAsk};
use crate::look;
use crate::wire::Work;
use std::sync::Arc;
use std::time::Duration;
use ultar_apart::Kept;
use ultar_bus::messages::docsign::{SignOutcome, SignPdf, SignPdfReply, TimeStamp};
use ultar_bus::messages::{sysdialog, timestamp};
use ultar_bus::Client;
use ultar_office::pdfedit::sign::Prepared;
use ultar_office::pdfedit::FieldId;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

/// Who makes the signature: the signing service on the bus, a stand-in in tests.
pub trait SignPort: Send + Sync {
    /// The CMS signature over `digest` for the document named `document` (asks the person),
    /// and whether it carries a time stamp.
    fn sign(&self, digest: [u8; 32], document: &str) -> SignPdfReply;
}

/// The signing service on the bus.
pub struct BusSigner(pub Client);

impl SignPort for BusSigner {
    fn sign(&self, digest: [u8; 32], document: &str) -> SignPdfReply {
        let call = SignPdf {
            digest: digest.to_vec(),
            document: document.to_owned(),
        };
        // the service waits for the person in the system dialog and then for the time stamp:
        // a little longer than both
        let both = sysdialog::CALL_TIMEOUT_MS + timestamp::CALL_TIMEOUT_MS;
        let reply = self.0.call(&call, Duration::from_millis(both + 5_000));
        reply.unwrap_or_else(|_| SignOutcome::Failed.into())
    }
}

/// The message of a signature with a time stamp: it names who made that.
const STAMPED: &str = "pdf.sign.done_stamped";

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

    /// The message `key`, with the name of who made the time stamp where it has one.
    pub(crate) fn status_label(&self, key: &str) -> Label {
        if key == STAMPED {
            return Label::key_with(key, &[("by", &self.edit.stamped_by)]);
        }
        Label::key(key)
    }

    /// "Sign digitally": the signature on the shown page, after the person's yes.
    pub(crate) fn digital_sign(&mut self) -> Result<(), UiError> {
        let (page, stamp) = (self.view.page, now());
        self.sign_with(page, Work::Sign { page, stamp })
    }

    /// Signs the document with the room `prepare` makes on `page`, after the person's yes.
    fn sign_with(&mut self, page: usize, prepare: Work) -> Result<(), UiError> {
        let Some(port) = self.system.signer.clone() else {
            return Ok(());
        };
        let document = self.title_name().unwrap_or_default();
        let work: ChangeWork = Box::new(move |bytes| {
            let made = apart::change(&bytes, prepare).map_err(error_key)?;
            let whole = made.bytes.to_vec();
            let room = made.hole.and_then(|hole| Prepared::of(whole, hole));
            let prepared = room.ok_or("pdf.sign.failed")?;
            let reply = port.sign(prepared.digest(), &document);
            let SignOutcome::Signed(cms) = reply.outcome else {
                return Err(refused_key(&reply.outcome));
            };
            let bytes = prepared.finish(&cms).ok_or("pdf.sign.failed")?;
            let mut new = Changed::from(Arc::new(Kept::whole(&[&bytes])));
            new.say = match reply.time_stamp {
                TimeStamp::None => None,
                TimeStamp::Made { by } => {
                    new.stamped_by = by;
                    Some(STAMPED)
                }
                TimeStamp::Missing => Some("pdf.sign.done_unstamped"),
                TimeStamp::Changed => Some("pdf.sign.done_changed"),
            };
            Ok(new)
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
        let (field, stamp) = (id, now());
        self.sign_with(page, Work::SignField { field, look, stamp })
    }

    /// "Digitally signed", the date and the time as the person's locale writes them.
    fn signed_at(&self) -> String {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let tr = self.ui.translator();
        let when = ultar_i18n::session::moment(unix, tr);
        tr.t_args("pdf.sign.look", &[("when", ultar_i18n::Arg::Str(&when))])
    }
}
