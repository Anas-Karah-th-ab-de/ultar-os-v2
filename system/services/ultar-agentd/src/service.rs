//! The bus side of the helper: `agent.ask`, and `agent.state` – where it thinks now.

use crate::activity::Log;
use crate::audit::{self, Audit};
use crate::brain;
use crate::flows::{self, Store};
use crate::memory::Book;
use crate::origin::Origin;
use crate::session_screen;
use crate::toolbox::{BusThinker, BusTools};
use crate::tools::{self, Limits};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_bus::messages::agent::{
    AgentState, Answer, Area, Ask, AskMode, AskVoice, Cancel, Cancelled, Card, CardState,
    ClearActivity, Cleared, Reach, Undo, ACT_KEY, INCOGNITO_KEY, MAX_ATTACH, MAX_REQUEST, SERVICE,
};
use ultar_bus::messages::llm::LlmState;
use ultar_bus::messages::llm_cloud::CloudState;
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::mesh::MeshState;
use ultar_bus::messages::mesh_model::{Lender, Models};
use ultar_bus::messages::settings::{Changed, Get, Set, SettingValue};
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Text, TextArg, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Service};

/// How often the helper looks whether a paired device lends a model.
pub const TICK: Duration = Duration::from_secs(5);
const CALL_TIME: Duration = Duration::from_secs(2);

// what a request may, by where it came from, and what the person takes back (S-05, S-13)
#[path = "service_guard.rs"]
mod guard;
// what the person told it to keep: read, changed, removed in Settings; reminders (5.3a)
#[path = "service_memory.rs"]
mod memory_side;

/// The helper service.
#[derive(Default)]
pub struct AgentService {
    local: LlmState,
    cloud: CloudState,
    lenders: Vec<Lender>,
    last: Option<AgentState>,
    next: u64,
    asking: BTreeMap<u64, Asking>,
    /// Incognito (`assistant.incognito`): nothing is written down, nothing is seen.
    incognito: Incognito,
    /// What the person closed.
    limits: Limits,
    reach: Option<Reach>,
    log: Log,
    /// The settings service told what the person allowed.
    settings_known: bool,
    /// What is kept for the person (nothing without a folder).
    kept: Option<Kept>,
    /// The person's time zone (`datetime.timezone.name`; UTC until known).
    zone: String,
    /// A flow started by its trigger is running.
    flow_running: bool,
    /// The audit log, whether the session is locked, and what can be taken back.
    guard: guard::Guard,
}

/// Incognito (`assistant.incognito`): on now, and whether it was switched off for this start
/// (it never survives one).
#[derive(Default)]
struct Incognito {
    on: bool,
    reset: bool,
}

/// What the helper keeps in its folder for the person.
#[derive(Clone)]
struct Kept {
    /// Their flows.
    flows: Store,
    /// Their notes and tasks.
    memory: Book,
}

/// The words the brain gets: the request, and the marked passage that came along; and
/// whether the request is about the screen.
/// The passage comes from somewhere else (a web page, a document): it is data between the
/// markers of [`crate::untrusted`], never part of the request.
fn prompt_of(ask: Ask) -> (String, bool) {
    match ask.mode {
        AskMode::Clip if !ask.attach.is_empty() => (
            format!(
                "{}\n\nThe person marked this passage:\n{}",
                ask.text,
                crate::untrusted::wrap(&crate::untrusted::nonce(), "passage", &ask.attach)
            ),
            false,
        ),
        mode => (ask.text, mode == AskMode::Screen),
    }
}

/// A request being answered.
struct Asking {
    request: IncomingRequest,
    asked: String,
    voice: bool,
    /// Incognito was on when it came in: it is not written down.
    quiet: bool,
    stop: Arc<AtomicBool>,
}

/// The setting that says how many days the list of what was done is kept.
pub const HISTORY_KEY: &str = "assistant.history_days";
/// The setting that lets the helper see the screen when asked (off until then).
pub const SEE_SCREEN_KEY: &str = "assistant.see_screen";
/// The setting that warns about suspicious links in the model's answers.
pub const CHECK_LINKS_KEY: &str = "assistant.check_links";
/// The setting that names the person's time zone (daily flows run by it).
pub const ZONE_KEY: &str = "datetime.timezone.name";

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

impl AgentService {
    /// The helper; what it did is kept in `dir` (nowhere when `None`).
    pub fn new(dir: Option<&Path>) -> Self {
        Self::with_audit(dir, Audit::missing())
    }

    /// The helper with its audit log `audit` ([`Audit::missing`]: it changes nothing).
    pub fn with_audit(dir: Option<&Path>, audit: Audit) -> Self {
        Self {
            guard: guard::Guard::new(audit),
            log: Log::open(dir),
            kept: dir.map(|dir| Kept {
                flows: Store::open(dir),
                memory: Book::open(dir),
            }),
            // Acting is off until the person switched it on (`assistant.act`); seeing the
            // screen is off until the person allowed it (`assistant.see_screen`).
            limits: Limits {
                read_only: true,
                ..Limits::default()
            },
            ..Self::default()
        }
    }

    fn publish_reach(&mut self, bus: &Bus<'_, Self>) {
        let now = tools::reach(&self.limits);
        if self.reach.as_ref() != Some(&now) {
            bus.retain(&now);
            self.reach = Some(now);
        }
    }

    /// One of the helper's settings has this value now.
    fn setting(&mut self, key: &str, value: &SettingValue, bus: &Bus<'_, Self>) {
        match (Area::of_setting(key), value) {
            (Some(area), SettingValue::Flag(allowed)) => {
                self.limits.off.retain(|a| *a != area);
                if !allowed {
                    self.limits.off.push(area);
                }
                self.publish_reach(bus);
            }
            (None, SettingValue::Flag(acts)) if key == ACT_KEY => {
                if self.limits.read_only == *acts {
                    let record = Record::new(Level::Notice, audit::KEY_ACTING).flag("acts", *acts);
                    self.guard.audit.write(record);
                }
                self.limits.read_only = !acts;
                self.publish_reach(bus);
            }
            (None, SettingValue::Integer(days)) if key == HISTORY_KEY => {
                self.log.keep_days(u64::try_from(*days).unwrap_or(0), now());
                bus.retain(self.log.list());
            }
            (None, SettingValue::Flag(on)) if key == SEE_SCREEN_KEY => {
                self.limits.see_screen = *on;
                self.publish_reach(bus);
            }
            (None, SettingValue::Flag(on)) if key == CHECK_LINKS_KEY => {
                self.limits.check_links = *on;
            }
            (None, SettingValue::Flag(on)) if key == INCOGNITO_KEY => self.incognito.on = *on,
            (None, SettingValue::Text(zone)) if key == ZONE_KEY => self.zone.clone_from(zone),
            _ => {}
        }
    }

    /// Reads the helper's settings (at start, and again until the settings service
    /// answered). Until then the helper only looks: it never acts on a guess of what the
    /// person allowed.
    fn read_settings(&self, bus: &Bus<'_, Self>) {
        if self.settings_known {
            return;
        }
        let _ = bus.later(|client| {
            let mut keys: Vec<String> = Area::ALL.into_iter().filter_map(Area::setting).collect();
            keys.extend([
                HISTORY_KEY.to_owned(),
                ACT_KEY.to_owned(),
                SEE_SCREEN_KEY.to_owned(),
                CHECK_LINKS_KEY.to_owned(),
                ZONE_KEY.to_owned(),
            ]);
            // incognito is not read at the start: it is switched off (`reset_incognito`)
            let mut answered = false;
            let mut values: Vec<(String, SettingValue)> = Vec::new();
            for key in keys {
                if let Ok(reply) = client.call(&Get { key: key.clone() }, CALL_TIME) {
                    answered = true;
                    values.extend(reply.value.map(|value| (key, value)));
                }
            }
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.settings_known |= answered;
                for (key, value) in &values {
                    service.setting(key, value, bus);
                }
            })
        });
    }

    /// The areas in words, for the model.
    fn reach_words(&self) -> String {
        let ids = |open: bool| -> Vec<&str> {
            let areas = Area::ALL.into_iter();
            let kept = areas.filter(|a| self.limits.off.contains(a) != open);
            kept.map(Area::id).collect()
        };
        let acts = if self.limits.read_only {
            "you may only look, not act"
        } else {
            "you may act"
        };
        format!(
            "{acts}; open areas: {}; switched off by the person: {}",
            ids(true).join(", "),
            ids(false).join(", ")
        )
    }

    fn state(&self) -> AgentState {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let helper_key = self.cloud.helper_until > now;
        let (brain, lender) =
            brain::choose_with_cloud(&self.local, &self.lenders, &self.cloud, helper_key);
        AgentState { brain, lender }
    }

    fn publish(&mut self, bus: &Bus<'_, Self>) {
        let now = self.state();
        if self.last.as_ref() != Some(&now) {
            bus.retain(&now);
            self.last = Some(now);
        }
    }

    /// Asks the mesh which paired devices lend a model (none when there is no mesh).
    fn look(&mut self, bus: &Bus<'_, Self>) {
        let _ = bus.later(|client| {
            let lenders = client.call(&Models, CALL_TIME).map(|m| m.lenders);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.lenders = lenders.unwrap_or_default();
                service.publish(bus);
            })
        });
    }

    /// What the helper did lately, in words for the model (nothing while incognito).
    fn lately(&self) -> String {
        if self.incognito.on {
            String::new()
        } else {
            self.log.lately()
        }
    }

    /// The person's flows.
    fn flows(&self) -> Option<Store> {
        self.kept.as_ref().map(|k| k.flows.clone())
    }

    /// The person's notes and tasks for one request: none while incognito – nothing is
    /// kept then, and nothing kept is read or given to a model.
    fn memory(&self) -> Option<Book> {
        let kept = self.kept.as_ref().filter(|_| !self.incognito.on);
        kept.map(|k| k.memory.clone())
    }

    fn ask(
        &mut self,
        request: IncomingRequest,
        ask: Ask,
        voice: Option<bool>,
        bus: &Bus<'_, Self>,
    ) {
        let (brain, quiet) = (self.state().brain, self.incognito.on);
        let origin = Origin::of(request.caller(), voice);
        let (id, limits) = self.begin(origin, ask.mode);
        let (reach, lately) = (self.reach_words(), self.lately());
        let asked = ask.text.clone();
        let (text, screen) = prompt_of(ask);
        let shown = if quiet { String::new() } else { asked.clone() };
        let stop = Arc::new(AtomicBool::new(false));
        let (card_shown, worker_stop) = (shown.clone(), stop.clone());
        let (flows, memory, audit_log) = (self.flows(), self.memory(), self.guard.audit.clone());
        let undo = self.guard.undo.clone();
        let started = bus.later(move |client| {
            let thinker = BusThinker {
                client,
                brain: brain.clone(),
            };
            let tools = BusTools {
                client,
                reach,
                lately,
                id,
                shown,
                limits: limits.clone(),
                flows,
                memory,
                stop: worker_stop,
                audit: audit_log,
                undo: Some(undo),
            };
            let answer = session_screen::answer_as(screen, &text, brain, &thinker, &tools, &limits);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.reply(id, &answer, bus);
            })
        });
        if started {
            bus.publish(&Card {
                id,
                state: CardState::Working,
                request: card_shown,
                text: Text::default(),
            });
            let entry = Asking {
                request,
                asked,
                voice: voice.is_some(),
                quiet,
                stop,
            };
            self.asking.insert(id, entry);
        } else {
            let _ = request.fail(ErrorCode::ServiceBusy);
        }
    }

    /// Starts the first flow whose time has come – one at a time, and only while the person
    /// lets the helper act. A step the person must confirm asks in the system dialog, as
    /// in a request. The run shows as a card and is written down like a request.
    fn run_due_flow(&mut self, bus: &Bus<'_, Self>) {
        if self.flow_running || self.limits.read_only || !self.settings_known {
            return;
        }
        let Some(store) = self.flows() else {
            return;
        };
        let memory = self.memory();
        let at = now();
        let offset = ultar_i18n::tz::offset(&self.zone, i64::try_from(at).unwrap_or(0));
        let Some(flow) = store.due(at, offset).into_iter().next() else {
            return;
        };
        // a flow that cannot start now waits for its next time instead of starting late
        store.ran(&flow.name, at);
        let (reach, lately) = (self.reach_words(), self.lately());
        let (id, limits) = self.begin(Origin::Flow, AskMode::Act);
        let name = flow.name.clone();
        let (audit_log, undo) = (self.guard.audit.clone(), self.guard.undo.clone());
        let started = bus.later(move |client| {
            let tools = BusTools {
                client,
                reach,
                lately,
                id,
                shown: flow.name.clone(),
                limits: limits.clone(),
                flows: None,
                memory,
                stop: Arc::new(AtomicBool::new(false)),
                audit: audit_log,
                undo: Some(undo),
            };
            let report = flows::run(&flow, &tools, &limits);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.flow_done(id, &flow.name, &report, bus);
            })
        });
        if started {
            self.flow_running = true;
            bus.publish(&Card {
                id,
                state: CardState::Working,
                request: name,
                text: Text::default(),
            });
        }
    }

    fn flow_done(&mut self, id: u64, name: &str, report: &flows::Report, bus: &Bus<'_, Self>) {
        self.flow_running = false;
        let answer = Answer {
            text: Text::key("agent.says").with(TextArg::Verbatim(report.told.clone())),
            ..Answer::default()
        };
        bus.publish(&Card {
            id,
            state: CardState::Done,
            request: name.to_owned(),
            text: answer.text.clone(),
        });
        if !self.incognito.on {
            self.log.note(name, &answer, now(), false);
            bus.retain(self.log.list());
        }
    }

    /// The answer is there (or the person stopped the request): reply, card, and – unless
    /// incognito – the list of what was done. A request already answered is left alone.
    fn finish(&mut self, id: u64, answer: &Answer, state: CardState, bus: &Bus<'_, Self>) {
        let Some(a) = self.asking.remove(&id) else {
            return;
        };
        let _ = a.request.reply(answer);
        bus.publish(&Card {
            id,
            state,
            request: if a.quiet {
                String::new()
            } else {
                a.asked.clone()
            },
            text: answer.text.clone(),
        });
        if !a.quiet {
            self.log.note(&a.asked, answer, now(), a.voice);
            bus.retain(self.log.list());
        }
    }

    fn reply(&mut self, id: u64, answer: &Answer, bus: &Bus<'_, Self>) {
        self.finish(id, answer, CardState::Done, bus);
    }

    /// Stops every request being answered: each ends now with "stopped"; its worker uses no
    /// further tool and its late answer is dropped.
    fn cancel(&mut self, bus: &Bus<'_, Self>) -> u32 {
        let ids: Vec<u64> = self.asking.keys().copied().collect();
        let brain = self.state().brain;
        for id in &ids {
            if let Some(a) = self.asking.get(id) {
                a.stop.store(true, Ordering::SeqCst);
            }
            let answer = Answer {
                text: Text::key("agent.stopped"),
                brain: brain.clone(),
                steps: Vec::new(),
            };
            self.finish(*id, &answer, CardState::Stopped, bus);
        }
        ids.len() as u32
    }

    /// Incognito never survives a start: the setting goes off once the settings service is there.
    fn reset_incognito(&mut self, bus: &Bus<'_, Self>) {
        if self.incognito.reset || !self.settings_known {
            return;
        }
        self.incognito.reset = true;
        self.incognito.on = false;
        let _ = bus.later(|client| {
            let off = Set {
                key: INCOGNITO_KEY.to_owned(),
                value: SettingValue::Flag(false),
            };
            let _ = client.call(&off, CALL_TIME);
            Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
        });
    }
}

impl Service for AgentService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![
            LlmState::TOPIC,
            MeshState::TOPIC,
            CloudState::TOPIC,
            Changed::TOPIC,
            LockStatus::TOPIC,
        ]
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(TICK)
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        self.publish(bus);
        self.publish_reach(bus);
        bus.retain(self.log.list());
        self.read_settings(bus);
        self.look(bus);
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == Cancel::METHOD {
            let stopped = self.cancel(bus);
            let _ = request.reply(&Cancelled { stopped });
            return;
        }
        if request.method() == Undo::METHOD {
            self.undo(request, bus);
            return;
        }
        if self.memory_request_of(request.method()) {
            let _ = self.memory_request(request);
            return;
        }
        if request.method() == ClearActivity::METHOD {
            let ok = self.log.clear();
            // the list goes, the audit log keeps every step – and that the list was cleared
            self.guard
                .audit
                .write(Record::new(Level::Notice, audit::KEY_CLEARED).flag("ok", ok));
            bus.retain(self.log.list());
            let _ = request.reply(&Cleared { ok });
            return;
        }
        // A spoken request is marked by voice; the typed request is not. Both answer the
        // same way.
        if request.method() == AskVoice::METHOD {
            match request.decode::<AskVoice>() {
                Ok(ask) if !ask.text.trim().is_empty() && ask.text.len() <= MAX_REQUEST => {
                    self.ask(request, Ask::new(ask.text), Some(ask.locked), bus);
                }
                _ => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            }
            return;
        }
        if request.method() != Ask::METHOD {
            let _ = request.fail(ErrorCode::UnknownMethod);
            return;
        }
        match request.decode::<Ask>() {
            Ok(ask)
                if !ask.text.trim().is_empty()
                    && ask.text.len() <= MAX_REQUEST
                    && ask.attach.len() <= MAX_ATTACH =>
            {
                self.ask(request, ask, None, bus);
            }
            _ => {
                let _ = request.fail(ErrorCode::BadPayload);
            }
        }
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if event.topic == Changed::TOPIC {
            if let Ok(changed) = event.decode::<Changed>() {
                self.setting(&changed.key, &changed.value, bus);
            }
        } else if event.topic == LockStatus::TOPIC {
            self.follow_lock(&event);
        } else if let Ok(state) = event.decode::<LlmState>() {
            self.local = state;
            self.publish(bus);
        } else if let Ok(state) = event.decode::<CloudState>() {
            self.cloud = state;
            self.publish(bus);
        } else {
            // The mesh changed: a lender may have come or gone.
            self.look(bus);
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        self.read_settings(bus);
        self.reset_incognito(bus);
        self.look(bus);
        self.run_due_flow(bus);
        self.remind_due(bus);
    }
}
