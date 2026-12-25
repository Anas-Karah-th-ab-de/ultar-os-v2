//! The bus side of the helper: `agent.ask`, and `agent.state` – where it thinks now.

use crate::activity::Log;
use crate::audit::{self, Audit};
use crate::brain;
use crate::flows::{self, Store};
use crate::habits::Habits;
use crate::memory::Book;
use crate::tools::{self, Limits};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_bus::messages::agent::{
    AgentState, Answer, Area, Ask, AskVoice, Brain, Cancel, Cancelled, Card, CardState,
    ClearActivity, Cleared, Reach, Undo, ACT_KEY, INCOGNITO_KEY, MAX_ATTACH, MAX_REQUEST, SERVICE,
};
use ultar_bus::messages::agent_suggest::SUGGEST_KEY;
use ultar_bus::messages::folder_watch::FolderAdded;
use ultar_bus::messages::llm::{CancelAnswers, LlmState};
use ultar_bus::messages::llm_cloud::CloudState;
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::mesh::MeshState;
use ultar_bus::messages::mesh_model::{Lender, Models};
use ultar_bus::messages::notify::Posted;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed, Get, PersonValues, Set, SettingValue};
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::{BusError, Call, ErrorCode, IncomingRequest, RawEvent, Text, TextArg, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Service};

/// How often the helper looks whether a paired device lends a model.
pub const TICK: Duration = Duration::from_secs(5);
const CALL_TIME: Duration = Duration::from_secs(2);

// what a request may, by where it came from, and what the person takes back (S-05, S-13)
#[path = "service_guard.rs"]
mod guard;

// answering one request: what its worker gets, and the entry of the one being answered
#[path = "service_ask.rs"]
mod asking;

// flows that start by themselves: time, message, device, file (OFFEN-PLAN 5.10)
#[path = "service_flows.rs"]
mod flows_side;

// another person is in front (OFFEN-PLAN 5.3a)
#[path = "service_person.rs"]
mod person_side;

// what the helper proposes by itself (OFFEN-PLAN 5.3b)
#[path = "service_suggest.rs"]
mod suggest_side;

/// The helper service.
#[derive(Default)]
pub struct AgentService {
    /// Whose helper it is right now.
    front: Front,
    local: LlmState,
    cloud: CloudState,
    mesh: Paired,
    told: Told,
    next: u64,
    asking: BTreeMap<u64, Asking>,
    /// Incognito (`assistant.incognito`): nothing is written down, nothing is seen.
    incognito: Incognito,
    /// What the person closed.
    limits: Limits,
    log: Log,
    /// What is kept for the person in front (nothing without a folder or a person).
    kept: Option<Kept>,
    /// The person's time zone (`datetime.timezone.name`; UTC until known).
    zone: String,
    /// The events that start flows, the flows they started that wait, and whether one runs.
    triggers: flows_side::Triggers,
    /// What it proposes by itself.
    suggest: suggest_side::Suggest,
    /// The audit log, whether the session is locked, and what can be taken back.
    guard: guard::Guard,
}

/// What the retained topics said last.
#[derive(Default)]
struct Told {
    state: Option<AgentState>,
    reach: Option<Reach>,
}

/// The person in front, and the folder of what is kept for each.
#[derive(Default)]
struct Front {
    /// The helper's own folder; what it keeps lies there in one folder per person.
    dir: Option<PathBuf>,
    /// The person in front (`session.state`; `None`: nobody, or not told yet).
    person: Option<String>,
    /// Counts the persons who came to the front: settings read for an earlier one are dropped.
    era: u64,
    /// The settings service told what this person allowed.
    settings_known: bool,
    /// Whose values the settings service has in effect (`settings.person`; `None`: it never
    /// said – then what it answers counts for whoever is in front).
    values: Option<Option<String>>,
}

/// The person's other devices.
#[derive(Default)]
struct Paired {
    /// Those that lend a model, best first.
    lenders: Vec<Lender>,
    /// A device is paired with this one (`mesh.state`; `false` while there is no mesh).
    any: bool,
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
    /// What they often ask for (counters; `assistant.suggest`).
    habits: Habits,
}

/// A request being answered.
struct Asking {
    request: IncomingRequest,
    asked: String,
    voice: bool,
    /// The person at this device asked, not a paired one.
    here: bool,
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
    /// The helper; what it keeps lies in `dir`, per person (nowhere when `None`).
    pub fn new(dir: Option<&Path>) -> Self {
        Self::with_audit(dir, Audit::missing())
    }

    /// The helper with its audit log `audit` ([`Audit::missing`]: it changes nothing).
    pub fn with_audit(dir: Option<&Path>, audit: Audit) -> Self {
        Self {
            guard: guard::Guard::new(audit),
            front: Front {
                dir: dir.map(Path::to_owned),
                ..Front::default()
            },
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
        if self.told.reach.as_ref() != Some(&now) {
            bus.retain(&now);
            self.told.reach = Some(now);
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
            (None, SettingValue::Flag(on)) if key == SUGGEST_KEY => {
                self.suggest_switched(*on, bus);
            }
            (None, SettingValue::Flag(on)) if key == INCOGNITO_KEY => {
                self.incognito.on = *on;
                if *on {
                    self.take_suggestion_back(bus);
                }
            }
            (None, SettingValue::Text(zone)) if key == ZONE_KEY => self.zone.clone_from(zone),
            _ => {}
        }
    }

    /// Reads the helper's settings (at start, and again until the settings service
    /// answered). Until then the helper only looks: it never acts on a guess of what the
    /// person allowed.
    fn read_settings(&self, bus: &Bus<'_, Self>) {
        if self.front.settings_known || !self.front.has_own_values() {
            return;
        }
        // incognito is not read at the start: it is switched off (`reset_incognito`)
        let (era, hidden) = (self.front.era, self.incognito.reset);
        let _ = bus.later(move |client| {
            let mut keys: Vec<String> = Area::ALL.into_iter().filter_map(Area::setting).collect();
            keys.extend([
                HISTORY_KEY.to_owned(),
                ACT_KEY.to_owned(),
                SEE_SCREEN_KEY.to_owned(),
                CHECK_LINKS_KEY.to_owned(),
                ZONE_KEY.to_owned(),
                SUGGEST_KEY.to_owned(),
            ]);
            if hidden {
                keys.push(INCOGNITO_KEY.to_owned());
            }
            // every key, not one: at the start the settings service may come up between two of these
            // calls, and "the helper may act" would stay unasked for good (CI 24.12.2026)
            let mut answered = true;
            let mut values: Vec<(String, SettingValue)> = Vec::new();
            for key in keys {
                match client.call(&Get { key: key.clone() }, CALL_TIME) {
                    Ok(reply) => {
                        // (a value nobody set ends "nothing is written down" of `follow_person`)
                        let shown = (key == INCOGNITO_KEY).then_some(SettingValue::Flag(false));
                        values.extend(reply.value.or(shown).map(|value| (key, value)));
                    }
                    // the service refuses this key: asking again changes nothing
                    Err(BusError::Remote(code)) if code != ErrorCode::UnknownService => {}
                    Err(_) => answered = false,
                }
            }
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if service.front.era != era {
                    return; // the settings of the person before
                }
                service.front.settings_known |= answered;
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
            brain::choose_with_cloud(&self.local, &self.mesh.lenders, &self.cloud, helper_key);
        let loading = brain == Brain::Local && self.local.loading;
        AgentState {
            brain,
            lender,
            loading,
        }
    }

    fn publish(&mut self, bus: &Bus<'_, Self>) {
        let now = self.state();
        if self.told.state.as_ref() != Some(&now) {
            bus.retain(&now);
            self.told.state = Some(now);
        }
    }

    /// Asks the mesh which paired devices lend a model (none when there is no mesh).
    fn look(&mut self, bus: &Bus<'_, Self>) {
        let _ = bus.later(|client| {
            let lenders = client.call(&Models, CALL_TIME).map(|m| m.lenders);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.mesh.lenders = lenders.unwrap_or_default();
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

    fn flow_done(&mut self, id: u64, name: &str, report: &flows::Report, bus: &Bus<'_, Self>) {
        self.triggers.running = false;
        // a flow an event started that waited for this one comes next
        self.run_waiting_flow(bus);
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
        let done = state == CardState::Done;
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
        if a.here && done {
            self.count_habits(&answer.steps);
        }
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
        // the model of this device stops computing the answers nobody waits for any more
        if !ids.is_empty() && brain == Brain::Local {
            let _ = bus.later(|client| {
                let _ = client.call(&CancelAnswers {}, CALL_TIME);
                Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
            });
        }
        ids.len() as u32
    }

    /// Incognito never survives a start: the setting goes off once the settings service is there.
    fn reset_incognito(&mut self, bus: &Bus<'_, Self>) {
        // (what is set while nobody is in front is nobody's: it would still be on for them)
        if self.incognito.reset || !self.front.settings_known || self.front.person.is_none() {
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
            // whose notes, flows and settings count, and whose values the settings are now
            SessionState::TOPIC,
            PersonValues::TOPIC,
            // events that start flows (5.10)
            Posted::TOPIC,
            VolumesState::TOPIC,
            FolderAdded::TOPIC,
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
        let Some(request) = self.memory_request(request) else {
            return;
        };
        let Some(request) = self.flows_request(request, bus) else {
            return;
        };
        let Some(request) = self.suggestion_request(request, bus) else {
            return;
        };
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
            // (what somebody else allowed is not what the person in front allows)
            if let (true, Ok(new)) = (self.front.has_own_values(), event.decode::<Changed>()) {
                self.setting(&new.key, &new.value, bus);
            }
        } else if event.topic == SessionState::TOPIC {
            self.follow_person(&event, bus);
        } else if event.topic == PersonValues::TOPIC {
            self.follow_values(&event, bus);
        } else if event.topic == LockStatus::TOPIC {
            self.follow_lock(&event);
            if !self.guard.session_open() {
                self.take_suggestion_back(bus);
            }
            // a flow that waited for the person to be back may start now
            self.run_waiting_flow(bus);
        } else if [Posted::TOPIC, VolumesState::TOPIC, FolderAdded::TOPIC]
            .contains(&event.topic.as_str())
        {
            self.flow_event(&event, bus);
        } else if let Ok(state) = event.decode::<LlmState>() {
            self.local = state;
            self.publish(bus);
        } else if let Ok(state) = event.decode::<CloudState>() {
            self.cloud = state;
            self.publish(bus);
        } else {
            // The mesh changed: a lender may have come or gone, a paired device come in reach.
            if let Ok(state) = event.decode::<MeshState>() {
                self.mesh.any = state.peers.iter().any(|p| p.paired);
            }
            self.flow_event(&event, bus);
            self.look(bus);
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        self.read_settings(bus);
        self.reset_incognito(bus);
        self.look(bus);
        self.run_due_flow(bus);
        self.run_waiting_flow(bus);
        self.remind_due(bus);
        self.suggest_due(bus);
    }
}
