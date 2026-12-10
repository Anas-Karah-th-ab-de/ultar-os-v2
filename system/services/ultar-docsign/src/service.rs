//! The bus side of the signing service.

use crate::cms;
use crate::keys::{valid_account, Identity, KeyError, Keys};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::docsign::{
    AskDocSign, SignOutcome, SignPdf, SignPdfReply, DIGEST_LEN, MAX_DOCUMENT_NAME, SERVICE,
};
use ultar_bus::messages::session::{SessionState, Users};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::{Bus, Service};

/// How long the shown name of the person is waited for.
const NAME_WAIT: Duration = Duration::from_secs(2);

/// The signing service.
pub struct DocSignService {
    keys: Arc<Keys>,
    /// The person in front (`session.state`); read again after the dialog.
    front: Arc<Mutex<Option<String>>>,
    /// A signature is being asked for.
    busy: Arc<AtomicBool>,
}

/// What one request asks for, taken from it before the work starts.
struct Ask {
    account: String,
    app: String,
    document: String,
    digest: [u8; DIGEST_LEN],
}

/// Direction overrides and isolates: they could make `fdp.exe` look like `exe.pdf`.
fn steers_direction(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// The document's name as the question shows it: no control characters, no direction
/// overrides, cut.
pub fn shown_document(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !steers_direction(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean.trim().chars().take(MAX_DOCUMENT_NAME).collect()
}

/// The name of `account` as the session shows it (its account name when unknown).
fn shown_name(client: &Client, account: &str) -> String {
    client
        .call(&Users {}, NAME_WAIT)
        .ok()
        .and_then(|reply| reply.users.into_iter().find(|u| u.name == account))
        .map(|u| u.display_name)
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| account.to_owned())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Asks the person, makes their key at the first yes, signs. Runs beside the loop: the
/// question waits for a person.
fn work(client: &Client, keys: &Keys, front: &Mutex<Option<String>>, ask: Ask) -> SignOutcome {
    let known = match keys.load(&ask.account) {
        Ok(known) => known,
        Err(_) => return SignOutcome::Failed,
    };
    let signer = known
        .as_ref()
        .map_or_else(|| shown_name(client, &ask.account), |id| id.name.clone());
    let question = AskDocSign {
        app_name: ask.app,
        document: ask.document,
        signer: signer.clone(),
    };
    let wait = Duration::from_millis(CALL_TIMEOUT_MS);
    if !client.call(&question, wait).is_ok_and(|r| r.accept) {
        return SignOutcome::Declined;
    }
    // the yes counts for the person it was asked for
    if front.lock().ok().and_then(|f| f.clone()).as_deref() != Some(ask.account.as_str()) {
        return SignOutcome::Declined;
    }
    let identity: Result<Identity, KeyError> = match known {
        Some(id) => Ok(id),
        None => keys.create(&ask.account, &signer, now()),
    };
    match identity
        .ok()
        .and_then(|id| cms::sign(&id.key, &id.certificate, &ask.digest))
    {
        Some(cms) => SignOutcome::Signed(cms),
        None => SignOutcome::Failed,
    }
}

fn outcome_word(outcome: &SignOutcome) -> &'static str {
    match outcome {
        SignOutcome::Signed(_) => "signed",
        SignOutcome::Declined => "declined",
        SignOutcome::NoPerson => "no_person",
        SignOutcome::BadDigest => "bad_digest",
        SignOutcome::Busy => "busy",
        SignOutcome::Failed => "failed",
    }
}

impl DocSignService {
    /// The keys are kept in `keys`.
    pub fn new(keys: Keys) -> Self {
        Self {
            keys: Arc::new(keys),
            front: Arc::new(Mutex::new(None)),
            busy: Arc::new(AtomicBool::new(false)),
        }
    }

    fn front(&self) -> Option<String> {
        self.front.lock().ok().and_then(|f| f.clone())
    }

    fn sign_pdf(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(call) = request.decode::<SignPdf>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let early = match (
            self.front(),
            <[u8; DIGEST_LEN]>::try_from(call.digest.as_slice()),
        ) {
            (None, _) => Err(SignOutcome::NoPerson),
            (_, Err(_)) => Err(SignOutcome::BadDigest),
            (Some(account), Ok(digest)) => Ok((digest, account)),
        };
        let (digest, account) = match early {
            Ok(go) => go,
            Err(outcome) => {
                let _ = request.reply(&SignPdfReply { outcome });
                return;
            }
        };
        if self.busy.swap(true, Ordering::SeqCst) {
            let outcome = SignOutcome::Busy;
            let _ = request.reply(&SignPdfReply { outcome });
            return;
        }
        let ask = Ask {
            account,
            app: request.caller().to_owned(),
            document: shown_document(&call.document),
            digest,
        };
        let app = ask.app.clone();
        let (keys, front, busy) = (self.keys.clone(), self.front.clone(), self.busy.clone());
        let slot = Arc::new(Mutex::new(Some(request)));
        let answer = slot.clone();
        let started = bus.later(move |client| {
            let outcome = work(client, &keys, &front, ask);
            let word = outcome_word(&outcome);
            if let Some(request) = answer.lock().ok().and_then(|mut s| s.take()) {
                let _ = request.reply(&SignPdfReply { outcome });
            }
            busy.store(false, Ordering::SeqCst);
            Box::new(move |_: &mut Self, bus: &Bus<'_, Self>| {
                let level = if word == "failed" {
                    Level::Error
                } else {
                    Level::Info
                };
                let record = Record::new(level, "docsignd.sign_pdf").word("outcome", word);
                bus.log(record.id_or_invalid("app", &app));
            }) as Done<Self>
        });
        if !started {
            self.busy.store(false, Ordering::SeqCst);
            if let Some(request) = slot.lock().ok().and_then(|mut s| s.take()) {
                let outcome = SignOutcome::Busy;
                let _ = request.reply(&SignPdfReply { outcome });
            }
        }
    }
}

impl Service for DocSignService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![SessionState::TOPIC]
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == SignPdf::METHOD {
            self.sign_pdf(request, bus);
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    }

    fn event(&mut self, event: RawEvent, _bus: &Bus<'_, Self>) {
        if let Ok(state) = event.decode::<SessionState>() {
            // a name that is no safe file name is nobody: nothing is signed
            let user = state.user.filter(|u| valid_account(u));
            if let Ok(mut front) = self.front.lock() {
                *front = user;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_names_are_shown_as_plain_short_text() {
        assert_eq!(shown_document(" Vertrag\n2026.pdf "), "Vertrag 2026.pdf");
        let long = "a".repeat(MAX_DOCUMENT_NAME + 10);
        assert_eq!(shown_document(&long).chars().count(), MAX_DOCUMENT_NAME);
        assert_eq!(shown_document("\u{202e}fdp.exe"), "fdp.exe");
    }
}
