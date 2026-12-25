//! The phone shell on the bus: what the services report goes into the [`Mobile`] model, what the shell
//! asks ([`Effect`]) goes out as one best-effort call: a missing service never stops the shell.
//!
//! The pure parts (`bus_map`) are functions of their own, tested without a bus.

pub use super::bus_map::{
    apply_modem, apply_net, apply_vpn, apps_from, bars, launcher_id, next_of, note_from, shell_id,
    text_of,
};
#[path = "bus_load.rs"]
mod load;

use super::bus_topics::store_uri;
use crate::app::Effect;
use crate::model::quick::Toggle;
use crate::model::Mobile;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::messages::agent::Answer;
use ultar_bus::messages::agent_words;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::mesh_view::{ViewState, ViewStop};
use ultar_bus::messages::net::{JoinOutcome, NetworkInfo, WifiLink};
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::sensor::CameraUse;
use ultar_bus::messages::shell::{ShellPerson, ShellWindows};
use ultar_bus::messages::vpn::VpnState;
use ultar_bus::messages::{
    audio, bluetooth, calendar, launcher, lock, mesh, modem, net, notify, power, settings,
};
use ultar_bus::{BusError, Client, ClientOptions, ErrorCode, Kept, TypedSubscription};
use ultar_i18n::Translator;
use ultar_surface::proto::ShellWindow;

/// How long one call may take.
pub const CALL: Duration = Duration::from_secs(3);
/// The mesh may look for devices before it answers.
const MESH_CALL: Duration = Duration::from_secs(5);
/// Looking for networks takes a few seconds.
const SCAN: Duration = Duration::from_secs(10);
/// Joining a network (association, address) takes longer.
const JOIN: Duration = Duration::from_secs(40);
/// Bus name of the shell.
pub const NAME: &str = "org.ultar.mobile";

/// Settings the quick settings switch directly.
const DND: &str = "notifications.do_not_disturb";
const NIGHT: &str = "display.night_light.enabled";
const LOCATION: &str = "privacy.location";
const POWER_MODE: &str = "power.mode";
const ZONE: &str = "datetime.timezone.name";

/// The topics the shell follows.
struct Topics {
    net: Option<TypedSubscription<net::NetState>>,
    bt: Option<TypedSubscription<bluetooth::BluetoothState>>,
    audio: Option<TypedSubscription<audio::AudioState>>,
    power: Option<TypedSubscription<power::PowerState>>,
    posted: Option<TypedSubscription<notify::Posted>>,
    dismissed: Option<TypedSubscription<notify::Dismissed>>,
    changed: Option<TypedSubscription<settings::Changed>>,
    calendar: Option<TypedSubscription<calendar::Changed>>,
    /// `modem.summary`: the line without any call data (the shell may not read `modem.state`).
    modem: Option<TypedSubscription<modem::ModemSummary>>,
    wifi: Option<TypedSubscription<WifiLink>>,
    vpn: Option<TypedSubscription<VpnState>>,
    signs: SignTopics,
    /// The mesh and the helper's model packs.
    others: super::bus_topics::Others,
}

/// What the signs are built from (system services only, rule R8).
struct SignTopics {
    mic: Option<TypedSubscription<MicState>>,
    camera: Option<TypedSubscription<CameraUse>>,
    view: Option<TypedSubscription<ViewState>>,
    facts: Option<TypedSubscription<SecurityFacts>>,
}

impl SignTopics {
    fn poll(&self, signs: &mut crate::model::signs::Signs) -> bool {
        let mut any = false;
        while let Some(m) = next(&self.mic) {
            signs.mic = m;
            any = true;
        }
        while let Some(c) = next(&self.camera) {
            signs.set_camera(c);
            any = true;
        }
        while let Some(v) = next(&self.view) {
            signs.view = v;
            any = true;
        }
        while let Some(f) = next(&self.facts) {
            signs.facts = Some(f);
            any = true;
        }
        any
    }
}

/// An answer of the network service, from the thread that waited for it.
enum NetAnswer {
    /// `net.networks` (`None`: no list) and `net.known`.
    Networks(Option<Vec<NetworkInfo>>, Vec<String>),
    /// `net.join` for a network (`None`: no answer).
    Joined(String, Option<JoinOutcome>),
    /// The helper's answer to this request (`None`: it could not be asked).
    Helper(String, Option<Answer>),
}

/// The shell's bus connection.
pub struct Link {
    client: Client,
    topics: Topics,
    /// `display.<id>.brightness` of the phone's panel, once the settings service named it.
    brightness: Option<String>,
    /// The time zone's name (`datetime.timezone.name`).
    zone: String,
    /// `shell.windows` as last told: the apps that show a window (the launcher's light sleep).
    shown: Kept<ShellWindows>,
    /// `shell.person` as last told: whose home screen this is (the lock screen waits for it).
    person: Kept<ShellPerson>,
    /// The person's look (`ultar-look`: theme in effect, accent, text size, theme pack).
    look: super::look::Follow,
    /// Answers of the network service that took their time.
    net_tx: Sender<NetAnswer>,
    net_rx: Receiver<NetAnswer>,
    /// What the services still have to say about the start.
    start: load::Start,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link").finish_non_exhaustive()
    }
}

impl Link {
    /// Connects and subscribes; `None` without a bus.
    pub fn connect(path: &Path) -> Option<Link> {
        let client = Client::connect(path, ClientOptions::named(NAME)).ok()?;
        let topics = Topics {
            net: client.subscribe().ok(),
            bt: client.subscribe().ok(),
            audio: client.subscribe().ok(),
            power: client.subscribe().ok(),
            posted: client.subscribe().ok(),
            dismissed: client.subscribe().ok(),
            changed: client.subscribe().ok(),
            calendar: client.subscribe().ok(),
            modem: client.subscribe().ok(),
            wifi: client.subscribe().ok(),
            vpn: client.subscribe().ok(),
            signs: SignTopics {
                mic: client.subscribe().ok(),
                camera: client.subscribe().ok(),
                view: client.subscribe().ok(),
                facts: client.subscribe().ok(),
            },
            others: super::bus_topics::Others::subscribe(&client),
        };
        let (net_tx, net_rx) = channel();
        Some(Link {
            client,
            topics,
            brightness: None,
            zone: super::tz::DEFAULT.into(),
            shown: Kept::default(),
            person: Kept::default(),
            look: super::look::Follow::default(),
            net_tx,
            net_rx,
            start: load::Start::default(),
        })
    }

    /// The compositor's window list changed: tells the launcher which apps show a window
    /// (`shell.windows`), only when that set changed.
    pub fn show(&mut self, windows: &[ShellWindow]) {
        self.shown
            .set(&self.client, super::bus_map::shown_apps(windows));
    }

    /// The first picture for `user` (`None`: nobody) is drawn: the lock may lift for them.
    pub fn drawn_for(&mut self, user: &Option<String>) {
        let user = user.clone();
        self.person.set(&self.client, ShellPerson { user });
    }

    /// The accounts that were removed, when that was said anew.
    pub fn removed(&self) -> Vec<String> {
        self.topics.others.removed()
    }

    /// The time zone's name.
    pub fn zone(&self) -> &str {
        &self.zone
    }

    fn get(&self, key: &str) -> Option<settings::SettingValue> {
        let r = self
            .client
            .call(&settings::Get { key: key.into() }, CALL)
            .ok()?;
        r.value
    }

    /// Today's next appointment; `true` when it has to be asked again: nobody offers the calendar
    /// yet, or the shell does not know the date yet.
    fn load_next(&self, m: &mut Mobile, tr: &Translator) -> bool {
        let Some(now) = m.now else { return true };
        let date = calendar::Date {
            year: u16::try_from(now.date.year()).unwrap_or(0),
            month: now.date.month(),
            day: now.date.day(),
        };
        match self.client.call(&calendar::Day { date }, CALL) {
            Ok(r) => {
                m.status.next = next_of(&r.events, now.minute_of_day(), tr);
                false
            }
            Err(e) => matches!(e, BusError::Remote(ErrorCode::UnknownService)),
        }
    }

    /// Takes what the services reported since the last call; `true` when the model changed.
    pub fn poll(&mut self, m: &mut Mobile, tr: &Translator) -> bool {
        // told again where a restarted broker does not have it (one comparison otherwise)
        self.shown.flush(&self.client);
        self.person.flush(&self.client);
        let mut changed = self.ask_again(m, tr);
        let t = &self.topics;
        while let Some(n) = next(&t.net) {
            apply_net(m, &n);
            changed = true;
        }
        while let Some(b) = next(&t.bt) {
            m.hardware.bluetooth = b.present;
            m.quick.set(Toggle::Bluetooth, b.on);
            changed = true;
        }
        while let Some(a) = next(&t.audio) {
            m.hardware.sound = true;
            m.quick.volume = a.volume_percent.min(100);
            changed = true;
        }
        while let Some(w) = next(&t.wifi) {
            m.wifi.link = Some(w);
            changed = true;
        }
        while let Some(v) = next(&t.vpn) {
            apply_vpn(m, &v);
            changed = true;
        }
        changed |= t.signs.poll(&mut m.status.signs);
        changed |= self.poll_net(m, tr);
        while let Some(p) = next(&t.power) {
            m.status.battery = p.battery_percent;
            m.status.charging = p.charging;
            m.hardware.battery = p.battery_percent.is_some();
            changed = true;
        }
        while let Some(s) = next(&t.modem) {
            apply_modem(m, &s);
            changed = true;
        }
        changed |= t.others.poll(m, tr);
        changed |= self.poll_notes(m, tr);
        changed |= self.poll_settings(m);
        if next(&self.topics.calendar).is_some() {
            self.load_next(m, tr);
            changed = true;
        }
        changed
    }

    /// The answers of `net.networks` / `net.join` that arrived.
    fn poll_net(&self, m: &mut Mobile, tr: &Translator) -> bool {
        let mut changed = false;
        while let Ok(answer) = self.net_rx.try_recv() {
            changed = true;
            match answer {
                NetAnswer::Networks(list, known) => {
                    // no list is nothing in range: the page offers to search again
                    m.wifi.set_networks(list.unwrap_or_default());
                    m.wifi.set_known(known);
                }
                NetAnswer::Joined(ssid, outcome) => {
                    m.wifi.joined(&ssid, outcome);
                }
                NetAnswer::Helper(asked, answer) => {
                    let question = &mut m.status.assistant.question;
                    if question.sent && question.answer.is_none() && question.text == asked {
                        let say = |t: &ultar_bus::Text| {
                            super::bus_map::text_of(t, tr).unwrap_or_default()
                        };
                        let parts = answer.map(|a| agent_words::parts(&a.text, &say));
                        question.answer = Some(parts);
                    } else {
                        m.status.helper.answered(&asked, answer);
                    }
                }
            }
        }
        changed
    }

    fn poll_notes(&self, m: &mut Mobile, tr: &Translator) -> bool {
        let mut changed = false;
        let off = super::zone_offset(&self.zone);
        while let Some(p) = next(&self.topics.posted) {
            m.notes.retain(|n| n.id != p.id);
            m.notes.insert(0, note_from(&p, tr, off));
            m.notes.truncate(MAX_NOTES);
            changed = true;
        }
        while let Some(d) = next(&self.topics.dismissed) {
            m.dismiss(d.id);
            changed = true;
        }
        changed
    }

    fn poll_settings(&mut self, m: &mut Mobile) -> bool {
        let mut changed = false;
        while let Some(c) = next(&self.topics.changed) {
            changed = true;
            match (c.key.as_str(), &c.value) {
                (DND, settings::SettingValue::Flag(on)) => m.quick.set(Toggle::Dnd, *on),
                (NIGHT, settings::SettingValue::Flag(on)) => m.quick.set(Toggle::NightLight, *on),
                (LOCATION, settings::SettingValue::Flag(on)) => m.quick.set(Toggle::Location, *on),
                (POWER_MODE, settings::SettingValue::Text(v)) => {
                    m.quick.set(Toggle::Saver, v == "saver");
                }
                (ZONE, settings::SettingValue::Text(zone)) => {
                    self.zone.clone_from(zone);
                    self.write_again();
                }
                // language, theme, accent, text size, pack: everything is drawn again
                (k, v) if super::look::follows(k) => changed = self.follow_look(k, v),
                (k, settings::SettingValue::Integer(v))
                    if Some(k) == self.brightness.as_deref() =>
                {
                    m.quick.brightness = (*v).clamp(0, 100) as u8;
                }
                (k, v) => changed = m.status.helper.setting(k, v),
            }
        }
        changed
    }

    /// The person's look and language as the settings service says them; until it does, the
    /// theme of the start flag.
    pub fn start_look(&mut self, theme: ultar_ui::tokens::ThemeKind) -> &super::look::Follow {
        self.look = super::look::Follow::starting(theme);
        self.look.read(&self.client);
        &self.look
    }

    /// The person's look as last told.
    pub fn look(&self) -> &super::look::Follow {
        &self.look
    }

    /// Takes one setting of the look (`ultar-look`) or of how the person reads; a new theme
    /// pack holds for this program from the next frame on. `true` when it changed.
    fn follow_look(&mut self, key: &str, value: &settings::SettingValue) -> bool {
        let changed = self.look.apply(key, value);
        if changed && !ultar_look::keys::is_followed(key) {
            self.write_again();
        }
        changed
    }

    /// Asks for the networks around and the saved ones, off the loop (a scan takes seconds).
    fn scan(&self) {
        let (client, tx) = (self.client.clone(), self.net_tx.clone());
        std::thread::spawn(move || {
            let list = client
                .call(&net::Networks {}, SCAN)
                .ok()
                .filter(|r| r.outcome == net::NetOutcome::Done)
                .map(|r| r.networks);
            let known = client
                .call(&net::Known {}, CALL)
                .map(|r| r.ssids)
                .unwrap_or_default();
            let _ = tx.send(NetAnswer::Networks(list, known));
        });
    }

    /// Joins a network off the loop; the typed password goes into this one call.
    fn join(&self, ssid: &str, secret: Option<ultar_bus::messages::auth::Secret>, remember: bool) {
        let (client, tx) = (self.client.clone(), self.net_tx.clone());
        let ssid = ssid.to_owned();
        std::thread::spawn(move || {
            let join = net::Join {
                ssid: ssid.clone(),
                secret,
                remember,
            };
            let outcome = client.call(&join, JOIN).ok().map(|r| r.outcome);
            let _ = tx.send(NetAnswer::Joined(ssid, outcome));
        });
    }

    /// Carries out one effect (best effort).
    pub fn run(&self, effect: &Effect) {
        let c = &self.client;
        let _ = match effect {
            Effect::Launch(id) => self.start(id, None),
            Effect::Settings(page) => {
                let uri = page.map(|p| format!("settings://{p}"));
                self.start("org.ultar.settings", uri)
            }
            Effect::Close(id) => self.close(id),
            Effect::Camera => self.start("org.ultar.camera", None),
            Effect::MeshCancel(offer) => c
                .call(&mesh::OfferCancel { offer: *offer }, MESH_CALL)
                .map(|_| ()),
            Effect::Open(uri) => self.start("org.ultar.files", Some(uri.clone())),
            Effect::Store(app, remove) => {
                self.start("org.ultar.store", Some(store_uri(app, *remove)))
            }
            Effect::Emergency => self.start("org.ultar.phone", Some("tel:".into())),
            Effect::Voice => self.start(crate::model::apps::ASSISTANT, None),
            Effect::ModelInstall(id) => super::bus_topics::install_model(c, id),
            Effect::AskHelper(text) => self.ask(text),
            e @ (Effect::StopHelper | Effect::AnswerProposal(..)) => {
                super::bus_helper::run(c, e);
                Ok(())
            }
            Effect::Set(t, on) => self.switch(*t, *on),
            Effect::Brightness(v) => match &self.brightness {
                Some(key) => self.set(key, settings::SettingValue::Integer(i64::from(*v))),
                None => Ok(()),
            },
            Effect::Volume(v) => c.call(&audio::SetVolume { percent: *v }, CALL).map(|_| ()),
            Effect::Dismiss(id) => c.call(&notify::Dismiss { id: *id }, CALL).map(|_| ()),
            Effect::Invoke(id, action) => {
                let invoke = notify::Invoke {
                    id: *id,
                    action: action.clone(),
                };
                c.call(&invoke, CALL).map(|_| ())
            }
            Effect::ClearNotes(ids) => {
                for id in ids {
                    let _ = c.call(&notify::Dismiss { id: *id }, CALL);
                }
                Ok(())
            }
            e @ (Effect::WifiScan
            | Effect::WifiJoin { .. }
            | Effect::WifiDisconnect
            | Effect::Theme(_)) => self.run_quick(e),
            Effect::ViewStop => c.call(&ViewStop {}, MESH_CALL).map(|_| ()),
            e @ (Effect::Restart | Effect::PowerOff | Effect::LockNow | Effect::SignOut) => {
                self.leave(e)
            }
            // Sent by the shell itself (`send`): its answer changes the model.
            Effect::Unlock | Effect::MeshSend { .. } | Effect::Window(..) => Ok(()),
        };
    }

    /// The person closed an app in the overview.
    fn close(&self, id: &str) -> Result<(), ultar_bus::BusError> {
        let stop = launcher::Stop {
            app: launcher_id(id).into(),
            role: launcher::Role::Ui,
        };
        self.client.call(&stop, CALL).map(|_| ())
    }

    /// The effects of the power menu.
    fn leave(&self, effect: &Effect) -> Result<(), ultar_bus::BusError> {
        let c = &self.client;
        match effect {
            Effect::Restart => c.call(&power::Restart {}, CALL).map(|_| ()),
            Effect::PowerOff => c.call(&power::PowerOff {}, CALL).map(|_| ()),
            Effect::SignOut => {
                super::bus_topics::sign_out(c.clone());
                Ok(())
            }
            _ => c.call(&lock::Lock {}, CALL).map(|_| ()),
        }
    }

    /// The effects of the Wi-Fi list and the theme tile.
    fn run_quick(&self, effect: &Effect) -> Result<(), ultar_bus::BusError> {
        match effect {
            Effect::WifiScan => self.scan(),
            Effect::WifiJoin {
                ssid,
                secret,
                remember,
            } => self.join(ssid, secret.clone(), *remember),
            Effect::WifiDisconnect => {
                return self.client.call(&net::Disconnect {}, CALL).map(|_| ())
            }
            Effect::Theme(theme) => {
                let word = settings::SettingValue::Text(theme.word().into());
                return self.set(ultar_look::keys::THEME, word);
            }
            _ => {}
        }
        Ok(())
    }

    /// Continue `app` (`title`: its name as shown) on `device`, or wherever it can go: the
    /// mesh is told what is in front, then asked to send it.
    pub fn send(
        &self,
        app: &str,
        title: &str,
        device: Option<String>,
    ) -> Option<mesh::SendOutcome> {
        let activity = mesh::Activity {
            app: app.to_owned(),
            title: title.to_owned(),
            uri: None,
            file: None,
        };
        let set = mesh::SetActivity {
            activity: Some(activity),
            window: None,
        };
        self.client.call(&set, MESH_CALL).ok()?;
        // the person asked to hand over: the launcher lets an offered file go, once
        let _ = self.client.call(&launcher::FileOfferArm, MESH_CALL);
        self.client
            .call(&mesh::HandoffSend { target: device }, MESH_CALL)
            .ok()
    }

    fn start(&self, app: &str, uri: Option<String>) -> Result<(), ultar_bus::BusError> {
        let start = launcher::Start {
            app: launcher_id(app).to_owned(),
            role: launcher::Role::Ui,
            activation_token: None,
            uri,
            new_window: false,
        };
        self.client.call(&start, CALL).map(|_| ())
    }

    fn set(&self, key: &str, value: settings::SettingValue) -> Result<(), ultar_bus::BusError> {
        let set = settings::Set {
            key: key.into(),
            value,
        };
        self.client.call(&set, CALL).map(|_| ())
    }

    /// A request to the helper, off the loop; the answer comes as a [`NetAnswer`].
    fn ask(&self, text: &str) -> Result<(), ultar_bus::BusError> {
        let (tx, asked) = (self.net_tx.clone(), text.to_owned());
        let done = move |answer| {
            let _ = tx.send(NetAnswer::Helper(asked, answer));
        };
        super::bus_topics::ask(self.client.clone(), text.to_owned(), done);
        Ok(())
    }

    fn switch(&self, t: Toggle, on: bool) -> Result<(), ultar_bus::BusError> {
        use settings::SettingValue::{Flag, Text};
        let c = &self.client;
        match t {
            Toggle::Wifi => c.call(&net::SetWifi { on }, CALL).map(|_| ()),
            Toggle::Airplane => c.call(&net::SetAirplane { on }, CALL).map(|_| ()),
            Toggle::Bluetooth => c.call(&bluetooth::Set { on }, CALL).map(|_| ()),
            Toggle::Dnd => self.set(DND, Flag(on)),
            Toggle::NightLight => self.set(NIGHT, Flag(on)),
            Toggle::Location => self.set(LOCATION, Flag(on)),
            Toggle::Saver => {
                let mode = if on { "saver" } else { "balanced" };
                self.set(POWER_MODE, Text(mode.into()))
            }
            Toggle::Vpn => c
                .call(&ultar_bus::messages::vpn::SetVpn { on, name: None }, CALL)
                .map(|_| ()),
            Toggle::MobileData => c
                .call(&modem::ModemSetData { on: Some(on) }, CALL)
                .map(|_| ()),
            Toggle::Torch => c.call(&power::Torch { on: Some(on) }, CALL).map(|_| ()),
            Toggle::Mesh => c.call(&mesh::SetEnabled { enabled: on }, CALL).map(|_| ()),
            // the theme goes through `Effect::Theme` (ultar-look), never as a switch
            Toggle::Dark => Ok(()),
        }
    }
}

/// Notifications kept.
pub const MAX_NOTES: usize = 50;

fn next<T: ultar_bus::Topic>(sub: &Option<TypedSubscription<T>>) -> Option<T> {
    sub.as_ref().and_then(|s| s.try_recv().ok().flatten())
}
