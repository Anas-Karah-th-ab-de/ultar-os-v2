//! The bus side: `llmcloud.state` (retained), the choice of provider and model, the key,
//! and one answer per call.

use crate::config::{Config, ConfigFile};
use crate::key::{clean, KeyStore};
use crate::provider::{
    endpoint_ok, pick_model, Answer, Ask, Failure, HelperHttp, HelperWay, Provider, Target,
};
use crate::usage::{Counter, Payer};
use std::sync::Arc;
use ultar_bus::messages::account_service::{AccountFeatures, HelperTicket};
use ultar_bus::messages::llm::{Completion, Trouble, MAX_PROMPT};
use ultar_bus::messages::llm_cloud::{
    ClearKey, CloudComplete, CloudState, Configure, ModelInfo, ProviderInfo, Refusal, Saved,
    SetKey, SetLimits, SERVICE,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_svckit::{Bus, Service};

/// Longest wait for a ticket of the account service.
const TICKET_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// A ticket for the bought helper key, as the account service gave it.
#[derive(Clone)]
struct Ticket {
    server: String,
    ticket: String,
    until: u64,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Asks the account service for a ticket.
fn fetch_ticket(client: &ultar_bus::Client) -> Option<Ticket> {
    let r = client.call(&HelperTicket {}, TICKET_WAIT).ok()?;
    (r.ok && endpoint_ok(&r.server)).then_some(Ticket {
        server: r.server,
        ticket: r.ticket,
        until: r.until,
    })
}

type Checked = Result<Vec<ModelInfo>, Failure>;

/// The cloud model on the bus.
pub struct LlmCloud {
    keys: KeyStore,
    file: ConfigFile,
    config: Config,
    providers: Vec<Arc<dyn Provider>>,
    verified: bool,
    models: Vec<ModelInfo>,
    next: u64,
    waiting: Vec<(u64, IncomingRequest)>,
    /// End of the account's bought helper key (0: none), from `account.features`.
    helper_until: u64,
    /// The last ticket for it (kept until it ends or is refused).
    ticket: Option<Ticket>,
    helper: Arc<dyn HelperWay>,
    /// What was asked, against the limits.
    counter: Counter,
}

fn saved(refusal: Refusal) -> Saved {
    Saved {
        ok: refusal == Refusal::None,
        refusal,
    }
}

impl LlmCloud {
    /// The service with its key store, its stored choice and the providers it can ask
    /// (the first one is the default).
    pub fn new(
        keys: KeyStore,
        file: ConfigFile,
        counter: Counter,
        providers: Vec<Arc<dyn Provider>>,
    ) -> Self {
        let config = file.read();
        Self {
            keys,
            file,
            config,
            providers,
            verified: false,
            models: Vec::new(),
            next: 0,
            waiting: Vec::new(),
            helper_until: 0,
            ticket: None,
            helper: Arc::new(HelperHttp),
            counter,
        }
    }

    /// Another way to the account server (tests).
    #[must_use]
    pub fn with_helper(mut self, helper: Arc<dyn HelperWay>) -> Self {
        self.helper = helper;
        self
    }

    /// The account's bought helper key runs now.
    fn helper_runs(&self) -> bool {
        self.helper_runs_at(self.helper_until)
    }

    /// A bought helper key ending at `until` runs now.
    fn helper_runs_at(&self, until: u64) -> bool {
        until > unix_now()
    }

    /// One answer with the bought helper key: the account service gives a ticket (kept while it
    /// lasts), the account server asks the model. A refused ticket is replaced once.
    fn complete_with_helper(
        &mut self,
        request: IncomingRequest,
        ask: CloudComplete,
        bus: &Bus<'_, Self>,
    ) {
        let kept = self.ticket.clone().filter(|t| t.until > unix_now() + 30);
        let helper = self.helper.clone();
        self.counter
            .begin(Payer::Helper, &self.config.limits, unix_now());
        self.next += 1;
        let id = self.next;
        let started = bus.later(move |client| {
            let asked = Ask {
                system: &ask.system,
                prompt: &ask.prompt,
                tokens: ask.max_tokens,
            };
            let mut ticket = kept;
            let mut said = Err(Failure::NotSent);
            for first in [true, false] {
                let Some(t) = ticket.take().or_else(|| fetch_ticket(client)) else {
                    break;
                };
                said = helper.complete(&t.server, &t.ticket, &asked);
                if said == Err(Failure::Key) && first {
                    continue; // ended or refused: a new ticket, once
                }
                if said != Err(Failure::Key) {
                    ticket = Some(t);
                }
                break;
            }
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.ticket = ticket;
                // no ticket, no connection or a refused ticket: nothing was answered for it
                if matches!(said, Err(Failure::NotSent | Failure::Key)) {
                    service.counter.not_sent(Payer::Helper);
                }
                service.publish(bus);
                if let Some(request) = service.take(id) {
                    let _ = request.reply(&Completion::of(said.map_err(|_| Trouble::Other)));
                }
            })
        });
        if started {
            self.waiting.push((id, request));
        } else {
            self.counter.not_sent(Payer::Helper);
            let _ = request.fail(ErrorCode::ServiceBusy);
        }
    }

    fn provider(&self) -> Option<Arc<dyn Provider>> {
        let chosen = self
            .providers
            .iter()
            .find(|p| p.id() == self.config.provider);
        chosen.or(self.providers.first()).cloned()
    }

    fn target(&self, provider: &dyn Provider) -> Target {
        let endpoint = provider.endpoint().unwrap_or(&self.config.endpoint);
        Target {
            endpoint: endpoint.to_owned(),
            model: pick_model(&self.models, &self.config.model, provider.small()),
        }
    }

    fn publish(&mut self, bus: &Bus<'_, Self>) {
        let usage = self.counter.usage(unix_now());
        let provider = self.provider();
        let info = |p: &Arc<dyn Provider>| ProviderInfo {
            id: p.id().to_owned(),
            name: p.name().to_owned(),
            needs_endpoint: p.endpoint().is_none(),
        };
        bus.retain(&CloudState {
            configured: self.keys.read().is_some(),
            verified: self.verified,
            provider: provider.as_ref().map_or("", |p| p.id()).to_owned(),
            endpoint: self.config.endpoint.clone(),
            model: provider.map_or_else(String::new, |p| self.target(&*p).model),
            providers: self.providers.iter().map(info).collect(),
            models: self.models.clone(),
            helper_until: self.helper_until,
            usage,
            limits: self.config.limits,
        });
    }

    fn take(&mut self, id: u64) -> Option<IncomingRequest> {
        let at = self.waiting.iter().position(|(i, _)| *i == id)?;
        Some(self.waiting.remove(at).1)
    }

    /// Asks the provider for the models of `key` in the background; `then` gets the
    /// outcome. `false`: nothing was started.
    fn check(
        &mut self,
        key: String,
        bus: &Bus<'_, Self>,
        then: impl FnOnce(&mut Self, Checked, &str, &Bus<'_, Self>) + Send + 'static,
    ) -> bool {
        let Some(provider) = self.provider() else {
            return false;
        };
        let target = self.target(&*provider);
        if !endpoint_ok(&target.endpoint) {
            return false;
        }
        bus.later(move |_| {
            let checked = provider.models(&target, &key);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                then(service, checked, &key, bus);
            })
        })
    }

    fn checked(&mut self, checked: &Checked) {
        self.verified = checked.is_ok();
        if let Ok(models) = checked {
            self.models.clone_from(models);
        }
    }

    /// A key the provider refuses is not stored; one it accepts, or cannot be asked
    /// about now, is.
    fn set_key(&mut self, request: IncomingRequest, key: &str, bus: &Bus<'_, Self>) {
        let Some(key) = clean(key).map(str::to_owned) else {
            let _ = request.reply(&saved(Refusal::Invalid));
            return;
        };
        self.next += 1;
        let id = self.next;
        let started = self.check(key, bus, move |service, checked, key, bus| {
            let refusal = match &checked {
                Err(Failure::Key) => Refusal::KeyRefused,
                _ if service.keys.write(key) => Refusal::None,
                _ => Refusal::Storage,
            };
            if refusal == Refusal::None {
                service.checked(&checked);
            }
            if let Some(request) = service.take(id) {
                let _ = request.reply(&saved(refusal));
            }
            service.publish(bus);
        });
        if started {
            self.waiting.push((id, request));
        } else {
            // no provider chosen or no address yet
            let _ = request.reply(&saved(Refusal::Invalid));
        }
    }

    fn configure(&mut self, want: Configure) -> Refusal {
        let Some(provider) = self.providers.iter().find(|p| p.id() == want.provider) else {
            return Refusal::Invalid;
        };
        let endpoint = if provider.endpoint().is_some() {
            String::new()
        } else {
            want.endpoint.trim().to_owned()
        };
        let model = want.model.trim();
        let plain = model.len() <= 128 && model.bytes().all(|b| b.is_ascii_graphic());
        if !plain || (provider.endpoint().is_none() && !endpoint_ok(&endpoint)) {
            return Refusal::Invalid;
        }
        let same = self.provider().is_some_and(|p| p.id() == want.provider)
            && endpoint == self.config.endpoint;
        let config = Config {
            provider: want.provider,
            endpoint,
            model: model.to_owned(),
            limits: self.config.limits,
        };
        if !self.file.write(&config) {
            return Refusal::Storage;
        }
        self.config = config;
        if !same {
            // a key is never sent to a server it was not entered for
            self.keys.clear();
            self.models.clear();
            self.verified = false;
        }
        Refusal::None
    }

    fn complete(&mut self, request: IncomingRequest, ask: CloudComplete, bus: &Bus<'_, Self>) {
        // the bought helper key comes first: it is paid already, the person's own key costs
        if self.helper_runs() {
            self.complete_with_helper(request, ask, bus);
            return;
        }
        // Without the person's key nothing leaves the device.
        let (Some(key), Some(provider)) = (self.keys.read(), self.provider()) else {
            let _ = request.reply(&Completion::default());
            return;
        };
        if !self
            .counter
            .begin(Payer::OwnKey, &self.config.limits, unix_now())
        {
            let _ = request.reply(&Completion::of(Err(Trouble::Limit)));
            return;
        }
        let target = self.target(&*provider);
        self.next += 1;
        let id = self.next;
        let started = bus.later(move |_| {
            let asked = Ask {
                system: &ask.system,
                prompt: &ask.prompt,
                tokens: ask.max_tokens,
            };
            let said = provider.complete(&target, &key, &asked);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.said(&said, bus);
                // a key kept unchecked (no network then) is checked again once an answer
                // shows the provider can be reached, as at the start
                if said.is_ok() && !service.verified {
                    if let Some(key) = service.keys.read() {
                        service.check(key, bus, |service, checked, _, bus| {
                            service.checked(&checked);
                            service.publish(bus);
                        });
                    }
                }
                if let Some(request) = service.take(id) {
                    let said = said.map(|a| a.text).map_err(|_| Trouble::Other);
                    let _ = request.reply(&Completion::of(said));
                }
            })
        });
        if started {
            self.waiting.push((id, request));
        } else {
            self.counter.not_sent(Payer::OwnKey);
            let _ = request.fail(ErrorCode::ServiceBusy);
        }
    }

    /// What an answer with the person's key means for the counter and the key.
    fn said(&mut self, said: &Result<Answer, Failure>, bus: &Bus<'_, Self>) {
        match said {
            Ok(answer) => self.counter.answered(answer.tokens, unix_now()),
            // refused at the door or never there: the provider bills nothing
            Err(Failure::Key | Failure::NotSent) => self.counter.not_sent(Payer::OwnKey),
            Err(Failure::Unreachable) => {}
        }
        if *said == Err(Failure::Key) {
            self.verified = false;
        }
        self.publish(bus);
    }

    fn set_limits(&mut self, want: SetLimits) -> Refusal {
        let config = Config {
            limits: want.limits,
            ..self.config.clone()
        };
        if !self.file.write(&config) {
            return Refusal::Storage;
        }
        self.config = config;
        Refusal::None
    }
}

impl Service for LlmCloud {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![AccountFeatures::TOPIC]
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if event.topic != AccountFeatures::TOPIC {
            return;
        }
        let Ok(features) = event.decode::<AccountFeatures>() else {
            return;
        };
        let until = features.until("helper");
        if !self.helper_runs_at(until) {
            // the function ended or the account signed out: the ticket goes with it
            self.ticket = None;
        }
        if until != self.helper_until {
            self.helper_until = until;
            self.publish(bus); // the helper sees it in `llmcloud.state`
        }
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        self.publish(bus);
        // a stored key: ask once which models it may use (no answer changes nothing)
        if let Some(key) = self.keys.read() {
            self.check(key, bus, |service, checked, _, bus| {
                service.checked(&checked);
                service.publish(bus);
            });
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            SetKey::METHOD => match request.decode::<SetKey>() {
                Ok(set) => self.set_key(request, &set.key, bus),
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            },
            ClearKey::METHOD => {
                let done = self.keys.clear();
                self.verified = false;
                self.models.clear();
                let refusal = if done {
                    Refusal::None
                } else {
                    Refusal::Storage
                };
                let _ = request.reply(&saved(refusal));
                self.publish(bus);
            }
            Configure::METHOD => match request.decode::<Configure>() {
                Ok(want) => {
                    let refusal = self.configure(want);
                    let _ = request.reply(&saved(refusal));
                    self.publish(bus);
                }
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            },
            SetLimits::METHOD => match request.decode::<SetLimits>() {
                Ok(want) => {
                    let refusal = self.set_limits(want);
                    let _ = request.reply(&saved(refusal));
                    self.publish(bus);
                }
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            },
            CloudComplete::METHOD => match request.decode::<CloudComplete>() {
                Ok(ask) if ask.system.len() + ask.prompt.len() <= MAX_PROMPT => {
                    self.complete(request, ask, bus);
                }
                _ => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            },
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }
}
