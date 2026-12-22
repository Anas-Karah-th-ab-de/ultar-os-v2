//! The phone shell on the bus: what the system services report goes into the [`Mobile`]
//! model, what the shell asks ([`Effect`]) goes out as one call each. Every call is best
//! effort: a missing service changes nothing and never stops the shell.
//!
//! The pure parts (apps from the launcher's list, a notification, a network state) are
//! functions of their own, tested without a bus.

pub use super::bus_map::{
    apply_modem, apply_net, apply_vpn, apps_from, bars, launcher_id, next_of, note_from, shell_id,
    text_of,
};
use crate::app::Effect;
use crate::model::quick::Toggle;
use crate::model::Mobile;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::mesh_view::ViewState;
use ultar_bus::messages::net::{JoinOutcome, NetworkInfo, WifiLink};
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::sensor::CameraUse;
use ultar_bus::messages::shell::ShellWindows;
use ultar_bus::messages::vpn::VpnState;
use ultar_bus::messages::{
    audio, bluetooth, calendar, launcher, lock, mesh, modem, net, notify, power, settings,
};
use ultar_bus::{Client, ClientOptions, Kept, TypedSubscription};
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
    /// The helper's answer to the handbook's question (`None`: it could not be asked).
    Helper(Option<ultar_bus::Text>),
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
    /// The person's look (`ultar-look`: theme in effect, accent, text size, theme pack).
    look: super::look::Follow,
    /// Answers of the network service that took their time.
    net_tx: Sender<NetAnswer>,
    net_rx: Receiver<NetAnswer>,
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
            look: super::look::Follow::default(),
            net_tx,
            net_rx,
        })
    }

    /// The compositor's window list changed: tells the launcher which apps show a window
    /// (`shell.windows`), only when that set changed.
    pub fn show(&mut self, windows: &[ShellWindow]) {
        self.shown
            .set(&self.client, super::bus_map::shown_apps(windows));
    }

    /// What is there at the start: apps, notifications, settings, today's next appointment.
    pub fn load(&mut self, m: &mut Mobile, tr: &Translator) {
        if let Ok(r) = self.client.call(&launcher::List {}, CALL) {
            let listed: Vec<String> = r.apps.into_iter().map(|a| a.app).collect();
            if !listed.is_empty() {
                m.launcher.apps = apps_from(&listed);
            }
        }
        if let Ok(r) = self.client.call(&notify::List {}, CALL) {
            let off = super::zone_offset(&self.zone);
            m.notes = r
                .notes
                .iter()
                .rev()
                .map(|p| note_from(p, tr, off))
                .collect();
        }
        for (key, t) in [
            (DND, Toggle::Dnd),
            (NIGHT, Toggle::NightLight),
            (LOCATION, Toggle::Location),
        ] {
            if let Some(settings::SettingValue::Flag(on)) = self.get(key) {
                m.quick.set(t, on);
            }
        }
        if let Some(settings::SettingValue::Text(zone)) = self.get(ZONE) {
            self.zone = zone;
        }
        self.look.read(&self.client);
        if let Ok(d) = self.client.call(&modem::ModemSetData { on: None }, CALL) {
            m.quick.set(Toggle::MobileData, d.on);
        }
        if let Ok(t) = self.client.call(&power::Torch { on: None }, CALL) {
            m.hardware.torch = t.present;
            m.quick.set(Toggle::Torch, t.on);
        }
        if let Some(settings::SettingValue::Text(mode)) = self.get(POWER_MODE) {
            m.quick.set(Toggle::Saver, mode == "saver");
        }
        self.load_next(m);
    }

    /// Tells the settings service the phone's panel and reads its brightness.
    pub fn report_display(&mut self, m: &mut Mobile, outputs: &[ultar_surface::proto::OutputInfo]) {
        let displays: Vec<settings::DisplayDescriptor> = outputs
            .iter()
            .map(|o| settings::DisplayDescriptor {
                connector: o.name.to_ascii_lowercase(),
                internal: true,
                width_px: o.width,
                height_px: o.height,
                refresh_mhz: o.refresh_millihertz,
                ..settings::DisplayDescriptor::default()
            })
            .collect();
        let Ok(r) = self.client.call(&settings::SetDisplays { displays }, CALL) else {
            return;
        };
        self.brightness = r.ids.first().map(|id| format!("display.{id}.brightness"));
        m.hardware.brightness = self.brightness.is_some();
        if let Some(key) = self.brightness.clone() {
            if let Some(settings::SettingValue::Integer(v)) = self.get(&key) {
                m.quick.brightness = v.clamp(0, 100) as u8;
            }
        }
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

    fn load_next(&self, m: &mut Mobile) {
        let Some(now) = m.now else { return };
        let date = calendar::Date {
            year: u16::try_from(now.date.year()).unwrap_or(0),
            month: now.date.month(),
            day: now.date.day(),
        };
        if let Ok(r) = self.client.call(&calendar::Day { date }, CALL) {
            m.status.next = next_of(&r.events, u16::from(now.hour) * 60 + u16::from(now.minute));
        }
    }

    /// Takes what the services reported since the last call; `true` when the model changed.
    pub fn poll(&mut self, m: &mut Mobile, tr: &Translator) -> bool {
        // told again where a restarted broker does not have it (one comparison otherwise)
        self.shown.flush(&self.client);
        let t = &self.topics;
        let mut changed = false;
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
            self.load_next(m);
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
                NetAnswer::Helper(text) => {
                    let words = text.and_then(|t| super::bus_map::text_of(&t, tr));
                    m.status.assistant.question.answer = Some(words);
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
                // theme, accent, text size, pack: everything is drawn again
                (k, v) if ultar_look::keys::is_followed(k) => changed = self.follow_look(k, v),
                (k, settings::SettingValue::Integer(v))
                    if Some(k) == self.brightness.as_deref() =>
                {
                    m.quick.brightness = (*v).clamp(0, 100) as u8;
                }
                _ => changed = false,
            }
        }
        changed
    }

    /// The theme of the start flag, until the settings service says which is in effect.
    pub fn start_theme(&mut self, theme: ultar_ui::tokens::ThemeKind) {
        self.look = super::look::Follow::starting(theme);
    }

    /// The person's look as last told.
    pub fn look(&self) -> &super::look::Follow {
        &self.look
    }

    /// Takes one setting of the look (`ultar-look`); a new theme pack holds for this program
    /// from the next frame on. `true` when the look changed.
    fn follow_look(&mut self, key: &str, value: &settings::SettingValue) -> bool {
        self.look.apply(key, value)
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
            Effect::Close(id) => c
                .call(
                    &launcher::Stop {
                        app: launcher_id(id).into(),
                        role: launcher::Role::Ui,
                    },
                    CALL,
                )
                .map(|_| ()),
            Effect::Camera => self.start("org.ultar.camera", None),
            Effect::MeshCancel(offer) => c
                .call(&mesh::OfferCancel { offer: *offer }, MESH_CALL)
                .map(|_| ()),
            Effect::Open(uri) => self.start("org.ultar.files", Some(uri.clone())),
            Effect::Store(app, remove) => {
                let action = if *remove { "?action=remove" } else { "" };
                self.start(
                    "org.ultar.store",
                    Some(format!("store://app/{app}{action}")),
                )
            }
            Effect::Emergency => self.start("org.ultar.phone", Some("tel:".into())),
            Effect::Voice => self.start(crate::model::apps::ASSISTANT, None),
            // the model-pack service asks the administrator in the system dialog itself
            Effect::ModelInstall(id) => c
                .call(
                    &ultar_bus::messages::model::Install { id: id.clone() },
                    CALL,
                )
                .map(|_| ()),
            Effect::AskHelper(text) => self.ask(text),
            Effect::Set(t, on) => self.switch(*t, *on),
            Effect::Brightness(v) => match &self.brightness {
                Some(key) => self.set(key, settings::SettingValue::Integer(i64::from(*v))),
                None => Ok(()),
            },
            Effect::Volume(v) => c.call(&audio::SetVolume { percent: *v }, CALL).map(|_| ()),
            Effect::Dismiss(id) => c.call(&notify::Dismiss { id: *id }, CALL).map(|_| ()),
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
            Effect::Restart => c.call(&power::Restart {}, CALL).map(|_| ()),
            Effect::PowerOff => c.call(&power::PowerOff {}, CALL).map(|_| ()),
            Effect::LockNow => c.call(&lock::Lock {}, CALL).map(|_| ()),
            // Sent by the shell itself (`send`): its answer changes the model.
            Effect::Unlock | Effect::MeshSend { .. } | Effect::Window(..) => Ok(()),
        };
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

    /// The handbook's question to the helper, off the loop; the answer comes as a [`NetAnswer`].
    fn ask(&self, text: &str) -> Result<(), ultar_bus::BusError> {
        let tx = self.net_tx.clone();
        let done = move |a| {
            let _ = tx.send(NetAnswer::Helper(a));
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
