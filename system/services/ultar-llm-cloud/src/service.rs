//! The bus side: `llmcloud.state` (retained), the choice of provider and model, the key,
//! and one answer per call.

use crate::config::{Config, ConfigFile};
use crate::key::{clean, KeyStore};
use crate::provider::{
    endpoint_ok, pick_model, Answer, Ask, Failure, HelperHttp, HelperWay, Provider, Target,
};
use crate::usage::{Counter, Payer};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::account_service::{AccountFeatures, HelperTicket};
use ultar_bus::messages::llm::{Completion, Trouble, MAX_PROMPT};
use ultar_bus::messages::llm_cloud::{
    ClearKey, CloudComplete, CloudState, Configure, ModelInfo, ProviderInfo, Refusal, Saved,
    SetKey, SetLimits, SERVICE,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_svckit::person::{forget_removed, own_folder, InFront};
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

/// Whose key it is (OFFEN-PLAN 1.6): key, choice and count lie in a folder per person. What one
/// person entered is paid by them and sends their words to the provider they chose – for nobody
/// else.
struct Whose {
    state: PathBuf,
    seal: PathBuf,
    front: InFront,
    /// Counts the changes: what was asked for the person before does not count for the next.
    era: u64,
}

impl Whose {
    /// The folder of the person in front; one that is never there while nobody is.
    fn folder(&self) -> PathBuf {
        let before = ["key", "config.json", "usage.json"];
        let own = own_folder(&self.state, self.front.user(), &before);
        own.unwrap_or_else(|| self.state.join("people/.nobody"))
    }
}

/// The cloud model on the bus.
pub struct LlmCloud {
    whose: Whose,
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
    /// The service with its folders – what people stored in `state`, what opens their keys in
    /// `seal` – and the providers it can ask (the first one is the default).
    pub fn new(state: &Path, seal: &Path, providers: Vec<Arc<dyn Provider>>) -> Self {
        let whose = Whose {
            state: state.to_owned(),
            seal: seal.to_owned(),
            front: InFront::default(),
            era: 0,
        };
        let own = whose.folder();
        let file = ConfigFile::new(&own);
        Self {
            keys: KeyStore::new(&own, seal),
            config: file.read(),
            counter: Counter::new(&own),
            whose,
            file,
            providers,
            verified: false,
            models: Vec::new(),
            next: 0,
            waiting: Vec::new(),
            helper_until: 0,
            ticket: None,
            helper: Arc::new(HelperHttp),
        }
    }

    /// Another person is in front, or nobody: their key, their choice and their count. What the
    /// person before still waits for ends here.
    fn follow_person(&mut self, state: SessionState, bus: &Bus<'_, Self>) {
        if !self.whose.front.follow(state) {
            return;
        }
        self.whose.era += 1;
        for (_, request) in self.waiting.drain(..) {
            let _ = request.fail(ErrorCode::NoReply);
        }
        let own = self.whose.folder();
        self.keys = KeyStore::new(&own, &self.whose.seal);
        self.file = ConfigFile::new(&own);
        self.config = self.file.read();
        self.counter = Counter::new(&own);
        self.verified = false;
        self.models.clear();
        self.publish(bus);
        self.check_stored(bus);
    }

    /// Asks once which models the stored key may use (no answer changes nothing).
    fn check_stored(&mut self, bus: &Bus<'_, Self>) {
        if let Some(key) = self.keys.read() {
            self.check(key, bus, |service, checked, _, bus| {
                service.checked(&checked);
                service.publish(bus);
            });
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
        let (helper, era) = (self.helper.clone(), self.whose.era);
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
                let nothing = matches!(said, Err(Failure::NotSent | Failure::Key));
                if nothing && service.whose.era == era {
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
    /// outcome, unless somebody else is in front by then. `false`: nothing was started.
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
        let era = self.whose.era;
        bus.later(move |_| {
            let checked = provider.models(&target, &key);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if service.whose.era == era {
                    then(service, checked, &key, bus);
                }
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
        let (id, era) = (self.next, self.whose.era);
        let started = bus.later(move |_| {
            let asked = Ask {
                system: &ask.system,
                prompt: &ask.prompt,
                tokens: ask.max_tokens,
            };
            let said = provider.complete(&target, &key, &asked);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if service.whose.era != era {
                    return; // the person who asked is no longer in front
                }
                service.said(&said, bus);
                // a key kept unchecked (no network then) is checked again once an answer
                // shows the provider can be reached, as at the start
                if said.is_ok() && !service.verified {
                    service.check_stored(bus);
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
        vec![
            AccountFeatures::TOPIC,
            SessionState::TOPIC,
            RemovedAccounts::TOPIC,
        ]
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if event.topic == SessionState::TOPIC {
            if let Ok(state) = event.decode::<SessionState>() {
                self.follow_person(state, bus);
            }
            return;
        }
        // (the key of a removed account goes: nobody pays for what they no longer see)
        if forget_removed(Some(&self.whose.state), &event)
            || event.topic != AccountFeatures::TOPIC
        {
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
        self.check_stored(bus);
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
