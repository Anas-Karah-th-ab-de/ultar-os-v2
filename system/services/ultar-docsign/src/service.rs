//! The bus side of the signing service.

use crate::cms::{self, Signed};
use crate::keys::{valid_account, Identity, KeyError, Keys};
use crate::provider::{Authorities, Damaged};
use crate::tsp::{self, NoStamp, Stamped, Trust, NONCE_LEN};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::docsign::{
    AskDocSign, ForgetProvider, ForgetProviderReply, SignOutcome, SignPdf, SignPdfReply, TimeStamp,
    DIGEST_LEN, MAX_DOCUMENT_NAME, MAX_SIGNATURE, PROVIDER_SETTING, SERVICE,
};
use ultar_bus::messages::session::{SessionState, Users};
use ultar_bus::messages::settings::{Get, SettingValue};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::messages::timestamp::{self, Stamp, StampOutcome};
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::{Bus, Service};

/// How long the shown name of the person and their setting are waited for.
const NAME_WAIT: Duration = Duration::from_secs(2);

/// The signing service.
pub struct DocSignService {
    keys: Arc<Keys>,
    /// What is known of the persons' providers of time stamps.
    authorities: Arc<Authorities>,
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

/// The answer to a question that was asked of a provider, with what it was about.
struct Answer {
    bytes: Vec<u8>,
    imprint: [u8; 32],
    nonce: [u8; NONCE_LEN],
}

impl Answer {
    /// Asks the provider at `address` for a time stamp of `made`.
    fn to(client: &Client, address: &str, made: &Signed) -> Result<Answer, &'static str> {
        if !ultar_svckit::cpu::runs_graviola() {
            return Err("processor");
        }
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::getrandom(&mut nonce).map_err(|_| "random")?;
        let ask = Stamp {
            question: tsp::question(made.imprint(), &nonce),
            address: address.to_owned(),
        };
        let wait = Duration::from_millis(timestamp::CALL_TIMEOUT_MS);
        match client.call(&ask, wait).map_err(|_| "service")?.outcome {
            StampOutcome::Answer(bytes) => Ok(Answer {
                bytes,
                imprint: *made.imprint(),
                nonce,
            }),
            _ => Err("unreachable"),
        }
    }

    fn judged(&self, trust: Option<&Trust>) -> Result<Stamped<'_>, NoStamp> {
        tsp::judge(&self.bytes, (&self.imprint, &self.nonce), trust, now())
    }
}

/// Why there is no time stamp, for the log.
fn why(no: NoStamp) -> &'static str {
    match no {
        NoStamp::Refused => "refused",
        NoStamp::Unreadable => "unreadable",
        NoStamp::OtherQuestion => "other_question",
        NoStamp::NotSigned => "not_signed",
        NoStamp::NotTrusted => "not_trusted",
    }
}

/// The address of the provider the person has entered; empty: none. `None`: nobody says.
fn provider(client: &Client) -> Option<String> {
    let key = PROVIDER_SETTING.to_owned();
    match client.call(&Get { key }, NAME_WAIT).ok()?.value {
        Some(SettingValue::Text(address)) => Some(address.trim().to_owned()),
        _ => Some(String::new()),
    }
}

/// The signature with its time stamp when the person has entered a provider, and what became of
/// that (a word for the log).
fn finish(
    client: &Client,
    authorities: &Authorities,
    account: &str,
    made: &Signed,
) -> (SignPdfReply, &'static str) {
    let without = |time_stamp| SignPdfReply {
        outcome: SignOutcome::Signed(made.build(None)),
        time_stamp,
    };
    let missing = |why| (without(TimeStamp::Missing), why);
    let address = match provider(client) {
        None => return missing("settings"),
        Some(address) if address.is_empty() => {
            authorities.forget(account);
            return (without(TimeStamp::None), "none");
        }
        Some(address) => address,
    };
    let known = match authorities.of(account, &address) {
        Ok(known) => known,
        Err(Damaged) => return missing("authority"),
    };
    let answer = match Answer::to(client, &address, made) {
        Ok(answer) => answer,
        Err(why) => return missing(why),
    };
    let stamp = match answer.judged(known.as_ref()) {
        Ok(stamp) => stamp,
        // it would do for a provider nobody knows yet: only the authority is another one
        Err(NoStamp::NotTrusted) if known.is_some() && answer.judged(None).is_ok() => {
            return (without(TimeStamp::Changed), "changed");
        }
        Err(no) => return missing(why(no)),
    };
    let signature = made.build(Some(stamp.token));
    if signature.len() > MAX_SIGNATURE {
        return missing("too_long");
    }
    // what is not kept could not be missed the next time
    if known.is_none() && !authorities.keep(account, &address, &stamp.authority) {
        return missing("not_kept");
    }
    let reply = SignPdfReply {
        outcome: SignOutcome::Signed(signature),
        time_stamp: TimeStamp::Made { by: stamp.by },
    };
    (reply, "made")
}

/// Asks the person, makes their key at the first yes, signs. Runs beside the loop: the
/// question waits for a person.
fn work(
    client: &Client,
    keys: &Keys,
    front: &Mutex<Option<String>>,
    ask: Ask,
) -> Result<Signed, SignOutcome> {
    let known = keys.load(&ask.account).map_err(|_| SignOutcome::Failed)?;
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
        return Err(SignOutcome::Declined);
    }
    // the yes counts for the person it was asked for
    if front.lock().ok().and_then(|f| f.clone()).as_deref() != Some(ask.account.as_str()) {
        return Err(SignOutcome::Declined);
    }
    let identity: Result<Identity, KeyError> = match known {
        Some(id) => Ok(id),
        None => keys.create(&ask.account, &signer, now()),
    };
    let identity = identity.map_err(|_| SignOutcome::Failed)?;
    let made = cms::sign(&identity.key, &identity.certificate, &ask.digest);
    made.ok_or(SignOutcome::Failed)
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
    /// The keys are kept in `keys`, what is known of the persons' providers beside them.
    pub fn new(keys: Keys) -> Self {
        let authorities = Authorities::new(keys.dir().to_owned());
        Self {
            keys: Arc::new(keys),
            authorities: Arc::new(authorities),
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
                let _ = request.reply(&SignPdfReply::from(outcome));
                return;
            }
        };
        if self.busy.swap(true, Ordering::SeqCst) {
            let _ = request.reply(&SignPdfReply::from(SignOutcome::Busy));
            return;
        }
        let ask = Ask {
            account,
            app: request.caller().to_owned(),
            document: shown_document(&call.document),
            digest,
        };
        self.start_work(request, ask, bus);
    }

    /// Asks and signs on a thread of its own; `request` gets the answer.
    fn start_work(&mut self, request: IncomingRequest, ask: Ask, bus: &Bus<'_, Self>) {
        let app = ask.app.clone();
        let (keys, front, busy) = (self.keys.clone(), self.front.clone(), self.busy.clone());
        let (authorities, account) = (self.authorities.clone(), ask.account.clone());
        let slot = Arc::new(Mutex::new(Some(request)));
        let answer = slot.clone();
        let started = bus.later(move |client| {
            let (reply, stamp) = match work(client, &keys, &front, ask) {
                Ok(made) => finish(client, &authorities, &account, &made),
                Err(outcome) => (outcome.into(), "none"),
            };
            let word = outcome_word(&reply.outcome);
            // free before the answer is out: whoever has it may ask again at once
            busy.store(false, Ordering::SeqCst);
            if let Some(request) = answer.lock().ok().and_then(|mut s| s.take()) {
                let _ = request.reply(&reply);
            }
            Box::new(move |_: &mut Self, bus: &Bus<'_, Self>| {
                let level = if word == "failed" {
                    Level::Error
                } else {
                    Level::Info
                };
                let record = Record::new(level, "docsignd.sign_pdf").word("outcome", word);
                let record = record.word("time_stamp", stamp);
                bus.log(record.id_or_invalid("app", &app));
            }) as Done<Self>
        });
        if !started {
            self.busy.store(false, Ordering::SeqCst);
            if let Some(request) = slot.lock().ok().and_then(|mut s| s.take()) {
                let _ = request.reply(&SignPdfReply::from(SignOutcome::Busy));
            }
        }
    }
}

impl Service for DocSignService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![SessionState::TOPIC, RemovedAccounts::TOPIC]
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            SignPdf::METHOD => self.sign_pdf(request, bus),
            ForgetProvider::METHOD => {
                let account = self.front();
                let known = account.is_some_and(|a| self.authorities.forget(&a));
                let _ = request.reply(&ForgetProviderReply { known });
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }

    fn event(&mut self, event: RawEvent, _bus: &Bus<'_, Self>) {
        if let Some(names) = ultar_svckit::person::removed(&event) {
            for name in &names {
                self.keys.forget(name);
                self.authorities.forget(name);
            }
        } else if let Ok(state) = event.decode::<SessionState>() {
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
