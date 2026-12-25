//! `ultar-stampd`, the way to the time stamp provider (`timestamp.stamp`): it hands a request
//! over (HTTP POST, RFC 3161 §3.4) and gives the answer back as it came. It holds no key, sees
//! only the digest of a signature and judges nothing – the signing service does
//! ([`crate::tsp`]). It is a program of its own so that the one with the keys needs no network.

use crate::der;
use crate::provider::Provider;
use rustls_graviola::default_provider;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::timestamp::{
    Stamp, StampOutcome, StampReply, MAX_ANSWER, MAX_QUESTION, SERVICE,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::{Bus, Service};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// How long a request may take from the name lookup to the last byte.
const WHOLE: Duration = Duration::from_secs(10);

/// The time stamp service.
pub struct StampService {
    provider: Option<Provider>,
    busy: Arc<AtomicBool>,
}

impl StampService {
    /// Asks `provider` (`None`: nobody).
    pub fn new(provider: Option<Provider>) -> Self {
        Self {
            provider,
            busy: Arc::new(AtomicBool::new(false)),
        }
    }

    fn stamp(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let question = match request.decode::<Stamp>() {
            Ok(call) if is_question(&call.question) => call.question,
            _ => {
                let _ = request.fail(ErrorCode::BadPayload);
                return;
            }
        };
        let Some(provider) = self.provider.clone() else {
            let outcome = StampOutcome::NoProvider;
            let _ = request.reply(&StampReply { outcome });
            return;
        };
        if self.busy.swap(true, Ordering::SeqCst) {
            let outcome = StampOutcome::Busy;
            let _ = request.reply(&StampReply { outcome });
            return;
        }
        let busy = self.busy.clone();
        let slot = Arc::new(Mutex::new(Some(request)));
        let answer = slot.clone();
        let take = |slot: &Mutex<Option<IncomingRequest>>| slot.lock().ok()?.take();
        let started = bus.later(move |_| {
            let outcome = match ask(&provider.url, &question) {
                Some(bytes) => StampOutcome::Answer(bytes),
                None => StampOutcome::Unreachable,
            };
            let word = match outcome {
                StampOutcome::Answer(_) => "answered",
                _ => "unreachable",
            };
            // free before the answer is out: whoever has it may ask again at once
            busy.store(false, Ordering::SeqCst);
            if let Some(request) = take(&answer) {
                let _ = request.reply(&StampReply { outcome });
            }
            Box::new(move |_: &mut Self, bus: &Bus<'_, Self>| {
                bus.log(Record::new(Level::Info, "stampd.stamp").word("outcome", word));
            }) as Done<Self>
        });
        if !started {
            self.busy.store(false, Ordering::SeqCst);
            if let Some(request) = take(&slot) {
                let outcome = StampOutcome::Busy;
                let _ = request.reply(&StampReply { outcome });
            }
        }
    }
}

/// Whether this is a time stamp request (version 1, a digest): nothing else goes out.
fn is_question(question: &[u8]) -> bool {
    let read = || {
        let mut fields = der::Fields::of(question, der::SEQUENCE)?;
        let version = fields.next(der::INTEGER)?;
        fields.next(der::SEQUENCE)?;
        Some(version == [1])
    };
    question.len() <= MAX_QUESTION && read() == Some(true)
}

/// Asks the provider at `url`; `None` when it does not answer as one does.
fn ask(url: &str, question: &[u8]) -> Option<Vec<u8>> {
    if url.starts_with("https://") && !ultar_svckit::cpu::runs_graviola() {
        return None;
    }
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(default_provider()))
        .root_certs(RootCerts::WebPki)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent("ultar-stampd")
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(WHOLE))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let sent = agent
        .post(url)
        .header("Content-Type", "application/timestamp-query")
        .header("Accept", "application/timestamp-reply")
        .send(question);
    let mut answer = sent.ok().filter(|a| a.status().as_u16() == 200)?;
    let body = answer.body_mut().with_config().limit(MAX_ANSWER as u64);
    body.read_to_vec().ok().filter(|b| !b.is_empty())
}

impl Service for StampService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == Stamp::METHOD {
            self.stamp(request, bus);
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    }

    fn event(&mut self, _event: RawEvent, _bus: &Bus<'_, Self>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tsp;

    #[test]
    fn only_a_time_stamp_request_goes_out() {
        let question = tsp::question(&[7; 32], &[9; tsp::NONCE_LEN]);
        assert!(is_question(&question) && question.len() <= MAX_QUESTION);
        assert!(!is_question(b"GET / HTTP/1.1"));
        assert!(!is_question(&[]));
        assert!(!is_question(&der::seq(&[der::unsigned(&[2])])));
        let long = der::seq(&[
            der::unsigned(&[1]),
            der::seq(&[der::tlv(der::OCTET_STRING, &[0; MAX_QUESTION])]),
        ]);
        assert!(!is_question(&long));
    }
}
