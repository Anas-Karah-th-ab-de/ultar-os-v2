//! The retained topics of the system services the shell follows (docs/integration/
//! system-services.md): each report goes into [`Services`](crate::model::services::Services);
//! the presence flags of the quick settings follow from them.

use crate::model::Desktop;
use ultar_bus::messages::account_local::LocalUsers;
use ultar_bus::messages::agent_marks::Operating;
use ultar_bus::messages::audio::{AudioState, InputLevel, MicState};
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::calendar::Changed as CalendarChanged;
use ultar_bus::messages::display_service::Outputs;
use ultar_bus::messages::launcher::{FileUsed, LocalesChanged};
use ultar_bus::messages::media::MediaState;
use ultar_bus::messages::mesh::{HandoffProgress, MeshState};
use ultar_bus::messages::mesh_calls::{CallIncoming, CallProgress, MeshCallState};
use ultar_bus::messages::mesh_received::FileReceived;
use ultar_bus::messages::mesh_view::ViewState;
use ultar_bus::messages::net::{NetState, WifiLink};
use ultar_bus::messages::notify::Dismissed;
use ultar_bus::messages::power::PowerActions;
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::sensor::CameraUse;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::reader::ReaderState;
use ultar_bus::messages::settings::WriteState;
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::messages::vpn::VpnState;
use ultar_bus::{Client, Topic, TypedSubscription};

/// What the mesh reports: its state, how offers go and what arrived.
struct MeshFlow {
    state: Option<TypedSubscription<MeshState>>,
    progress: Option<TypedSubscription<HandoffProgress>>,
    arrived: Option<TypedSubscription<FileReceived>>,
}

/// Subscriptions of the service topics (each `None` when the bus refused it).
pub struct ServiceTopics {
    power: Option<TypedSubscription<PowerActions>>,
    people: PeopleTopics,
    audio: SoundTopics,
    net: NetTopics,
    bluetooth: Option<TypedSubscription<BluetoothState>>,
    volumes: Option<TypedSubscription<VolumesState>>,
    displays: Option<TypedSubscription<Outputs>>,
    media: Option<TypedSubscription<MediaState>>,
    dismissed: Option<TypedSubscription<Dismissed>>,
    again: AgainTopics,
    handoff: MeshFlow,
    signs: SignTopics,
    agent: AgentTopics,
    phone: CallTopics,
    standing: StandingTopics,
}

/// Who is in front, and how many people have an account.
struct PeopleTopics {
    session: Option<TypedSubscription<SessionState>>,
    accounts: Option<TypedSubscription<LocalUsers>>,
}

/// What a notice of the shell says as long as it is so.
struct StandingTopics {
    /// Whether changed settings reach the disk (`settings.write_state`, OFFEN-PLAN 1.6 c).
    written: Option<TypedSubscription<WriteState>>,
    /// The screen reader and whether it has a voice (`reader.state`).
    reader: Option<TypedSubscription<ReaderState>>,
}

/// The network: its state, the Wi-Fi link and the tunnel.
struct NetTopics {
    state: Option<TypedSubscription<NetState>>,
    wifi: Option<TypedSubscription<WifiLink>>,
    vpn: Option<TypedSubscription<VpnState>>,
}

/// The sound card's state and the microphone's level (`audio.level`: only while the sound
/// page watches it).
struct SoundTopics {
    state: Option<TypedSubscription<AudioState>>,
    level: Option<TypedSubscription<InputLevel>>,
}

/// What makes the shell ask again or build every text again: the calendar's day changed, a
/// language pack came or went (`launcher.locales`, OFFEN-PLAN 1.10), an app used a file.
struct AgainTopics {
    calendar: Option<TypedSubscription<CalendarChanged>>,
    locales: Option<TypedSubscription<LocalesChanged>>,
    /// Files that apps opened or saved: the start's "Recent" (OFFEN-PLAN 11.24 c).
    files: Option<TypedSubscription<FileUsed>>,
}

/// What the signs of the bar are built from (`model/signs.rs`).
struct SignTopics {
    mic: Option<TypedSubscription<MicState>>,
    camera: Option<TypedSubscription<CameraUse>>,
    view: Option<TypedSubscription<ViewState>>,
    facts: Option<TypedSubscription<SecurityFacts>>,
    operating: Option<TypedSubscription<Operating>>,
}

impl SignTopics {
    fn poll(&self, signs: &mut crate::model::signs::Signs) -> bool {
        let mut any = drain(&self.mic, |m| signs.mic = m);
        any |= drain(&self.camera, |m| signs.set_camera(m));
        any |= drain(&self.view, |m| signs.view = m);
        any |= drain(&self.facts, |m| signs.facts = Some(m));
        any |= drain(&self.operating, |m| signs.set_operating(&m));
        any
    }
}

/// The helper's reports.
struct AgentTopics {
    helper: Option<TypedSubscription<ultar_bus::messages::agent::AgentState>>,
    progress: Option<TypedSubscription<ultar_bus::messages::agent::Progress>>,
    cards: Option<TypedSubscription<ultar_bus::messages::agent::Card>>,
    /// The model packs (`model.state`, board HelperModelSheet).
    models: Option<TypedSubscription<ultar_bus::messages::model::ModelState>>,
    /// The handbook asks about a section (`shell.ask_about`, board ManualReader).
    about: Option<TypedSubscription<ultar_bus::messages::shell::AskAbout>>,
    /// What the helper proposes by itself (board HelperSuggestion).
    proposed: Option<TypedSubscription<ultar_bus::messages::agent_suggest::Suggestion>>,
    /// Voice control hears a request (board HelperGlow).
    voice: Option<TypedSubscription<ultar_bus::messages::voice::VoiceState>>,
}

/// The calls of the person's other devices.
struct CallTopics {
    ringing: Option<TypedSubscription<CallIncoming>>,
    ring_end: Option<TypedSubscription<CallProgress>>,
    led: Option<TypedSubscription<MeshCallState>>,
}

/// Takes every waiting message of `sub`; `true` when there was one.
fn drain<T: Topic>(sub: &Option<TypedSubscription<T>>, mut take: impl FnMut(T)) -> bool {
    let mut any = false;
    while let Some(Ok(Some(m))) = sub.as_ref().map(|s| s.try_recv()) {
        take(m);
        any = true;
    }
    any
}

impl ServiceTopics {
    /// Subscribes to every topic.
    pub fn subscribe(client: &Client) -> ServiceTopics {
        ServiceTopics {
            power: client.subscribe().ok(),
            people: PeopleTopics {
                session: client.subscribe().ok(),
                accounts: client.subscribe().ok(),
            },
            audio: SoundTopics {
                state: client.subscribe().ok(),
                level: client.subscribe().ok(),
            },
            net: NetTopics {
                state: client.subscribe().ok(),
                wifi: client.subscribe().ok(),
                vpn: client.subscribe().ok(),
            },
            bluetooth: client.subscribe().ok(),
            volumes: client.subscribe().ok(),
            displays: client.subscribe().ok(),
            media: client.subscribe().ok(),
            dismissed: client.subscribe().ok(),
            again: AgainTopics {
                calendar: client.subscribe().ok(),
                locales: client.subscribe().ok(),
                files: client.subscribe().ok(),
            },
            handoff: MeshFlow {
                state: client.subscribe().ok(),
                progress: client.subscribe().ok(),
                arrived: client.subscribe().ok(),
            },
            signs: SignTopics {
                mic: client.subscribe().ok(),
                camera: client.subscribe().ok(),
                view: client.subscribe().ok(),
                facts: client.subscribe().ok(),
                operating: client.subscribe().ok(),
            },
            agent: AgentTopics {
                helper: client.subscribe().ok(),
                progress: client.subscribe().ok(),
                cards: client.subscribe().ok(),
                models: client.subscribe().ok(),
                about: client.subscribe().ok(),
                proposed: client.subscribe().ok(),
                voice: client.subscribe().ok(),
            },
            phone: CallTopics {
                ringing: client.subscribe().ok(),
                ring_end: client.subscribe().ok(),
                led: client.subscribe().ok(),
            },
            standing: StandingTopics {
                written: client.subscribe().ok(),
                reader: client.subscribe().ok(),
            },
        }
    }

    /// Takes what arrived; returns whether anything changed and whether the shown calendar
    /// day must be asked for again (`calendar.changed`).
    pub fn poll(&self, d: &mut Desktop, now: u64) -> (bool, bool) {
        let svc = &mut d.svc;
        let mut any = drain(&self.power, |m| svc.power.actions = Some(m));
        any |= drain(&self.people.session, |m| svc.power.session = Some(m));
        any |= drain(&self.people.accounts, |m| svc.power.accounts = m.users.len());
        any |= drain(&self.audio.state, |m| svc.audio = Some(m));
        any |= drain(&self.audio.level, |m| {
            svc.more.mic_level = Some(m.percent.min(100));
        });
        any |= drain(&self.net.state, |m| svc.net = Some(m));
        any |= drain(&self.bluetooth, |m| {
            // a scan ran: an empty list after it reads "no devices found"
            svc.bt_found.searched |= m.scanning;
            svc.bluetooth = Some(m);
        });
        any |= drain(&self.volumes, |m| svc.set_drives(m.mounted));
        any |= drain(&self.displays, |m| svc.displays = m.outputs);
        any |= drain(&self.media, |m| svc.media = m.now);
        any |= drain(&self.net.wifi, |m| svc.wifi.link = Some(m));
        any |= drain(&self.net.vpn, |m| svc.vpn = Some(m));
        any |= drain(&self.handoff.state, |m| svc.mesh.state = Some(m));
        any |= self.signs.poll(&mut svc.signs);
        any |= self.poll_people(d, now);
        let standing = &self.standing;
        any |= drain(&standing.written, |m| d.notes.unsaved(m.failed, now));
        any |= drain(&standing.reader, |m| {
            d.notes.reader_without_voice(m.on && !m.voice, now);
        });
        let overview = &mut d.overview;
        any |= drain(&self.again.files, |used| {
            if overview.sources.history {
                overview.history.file_used(&used);
            }
        });
        let calendar = drain(&self.again.calendar, |_| {});
        // the rebuild switches every text when the pack of the language in use is gone
        if drain(&self.again.locales, |_| {}) {
            d.lang = super::locales::lang_after_packs_changed(d.lang);
            any = true;
        }
        follow_presence(d);
        (any || calendar, calendar)
    }

    /// The mesh, the helper, dismissed notes and calls; whether anything changed.
    fn poll_people(&self, d: &mut Desktop, now: u64) -> bool {
        let mut any = false;
        let mut progress = Vec::new();
        any |= drain(&self.handoff.progress, |m| progress.push(m));
        crate::model::mesh::report(d, &progress);
        let mut files = Vec::new();
        any |= drain(&self.handoff.arrived, |m| files.push(m));
        for file in files {
            d.svc
                .mesh
                .received(&file.from_name, &file.title, Some(file.uri));
        }
        let overview = &mut d.overview;
        let (sources, helper) = (&mut overview.sources, &mut overview.helper);
        any |= drain(&self.agent.helper, |m| {
            sources.helper = true;
            helper.loading = m.loading;
            helper.brain = Some(m.brain);
            helper.lender = m.lender.chars().take(64).collect();
        });
        any |= drain(&self.agent.progress, |m| {
            helper.progress(m);
        });
        any |= drain(&self.agent.models, |m| helper.set_models(m));
        any |= drain(&self.agent.about, |m| {
            // only the shape of a section id: no text of an app becomes a request
            if m.is_valid() {
                helper.about = Some(m.section);
            }
        });
        let mut cards = Vec::new();
        any |= drain(&self.agent.cards, |m| cards.push(m));
        for card in cards {
            crate::model::helper::show(d, card, now);
        }
        any |= drain(&self.agent.proposed, |m| crate::model::suggest::show(d, m, now));
        // (only the glow follows it: nothing of the shell is built again)
        drain(&self.agent.voice, |m| {
            use ultar_bus::messages::voice::Phase;
            d.overview.helper.glow.set_voice(match m.phase {
                Phase::Recording => ultar_surface::proto::Glow::Listens,
                Phase::Thinking => ultar_surface::proto::Glow::Works,
                _ => ultar_surface::proto::Glow::Off,
            });
        });
        let notes = &mut d.notes;
        any |= drain(&self.dismissed, |m| {
            notes.dismiss(m.id);
        });
        any |= drain(&self.phone.ringing, |m| {
            crate::model::calls::incoming(d, m, now)
        });
        any |= drain(&self.phone.ring_end, |m| {
            crate::model::calls::progress(d, &m)
        });
        any |= drain(&self.phone.led, |m| crate::model::calls::led(d, &m, now));
        crate::model::calls::keep(d, now);
        any
    }
}

/// The quick settings' presence flags from the reports: the network tiles need `net.state`,
/// the sound controls an audio device with a volume.
pub fn follow_presence(d: &mut Desktop) {
    d.presence.net_service = d.svc.net.is_some();
    d.presence.mesh = d.svc.mesh.state.is_some();
    d.presence.audio_service = d
        .svc
        .audio
        .as_ref()
        .is_some_and(|a| a.present && a.has_volume);
}
