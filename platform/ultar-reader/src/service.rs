//! The service around the reader: the settings and Super+Alt+S switch it, one thread holds the
//! connection to the compositor, the mouth speaks. Switched off it waits for its key and
//! otherwise does nothing.

use crate::keys::{command, MODIFIERS};
use crate::mouth::Mouth;
use crate::reader::{Out, Reader};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::messages::reader::{ReaderState, RATE, SERVICE, SETTING};
use ultar_bus::messages::settings::{Accessibility, Changed, Get, SetAccessibility, SettingValue};
use ultar_bus::{Client as BusClient, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_i18n::Lang;
use ultar_service::log::{Level, Record};
use ultar_surface::client::Client;
use ultar_surface::proto::{Event, Request, TreeAssembly, TreeEvent, TreeRequest, WholeTree};
use ultar_svckit::{Bus, Poster, Service};

/// The setting of the system's language.
const LANG_KEY: &str = "region.language";
/// How often a missing compositor or settings service is asked again.
const AGAIN: Duration = Duration::from_secs(2);
/// How often the settings service is asked while it does not answer.
const TRIES: usize = 30;
/// The speeds of `accessibility.reader_rate` and the step of its keys.
const RATES: (i64, i64, i64) = (50, 300, 10);

/// What the compositor said, for the reader.
enum Heard {
    Tree(Box<WholeTree>),
    Nothing,
    Key(crate::keys::Command),
    /// The connection is gone: whatever was read is over.
    Gone,
}

/// What the thread at the compositor is told; writing a byte to its pipe wakes it.
struct Hand {
    tx: Sender<TreeRequest>,
    wake: UnixStream,
}

impl Hand {
    fn send(&mut self, request: TreeRequest) {
        if self.tx.send(request).is_ok() {
            let _ = self.wake.write(&[1]);
        }
    }
}

/// The screen reader as a service.
pub struct ReaderService {
    compositor: PathBuf,
    mouth: Mouth,
    has_voice: Box<dyn Fn() -> bool + Send>,
    reader: Reader,
    on: bool,
    rate: i64,
    /// The settings that changed since the start: a later answer about them is older.
    changed: HashSet<String>,
    hand: Option<Hand>,
    /// "Screen reader on" is being said: the first window waits for its end.
    greeting: bool,
}

impl ReaderService {
    /// A reader at the compositor's socket `compositor` that speaks through `mouth`;
    /// `has_voice` says whether there is a speech output now.
    pub fn new(
        compositor: PathBuf,
        mouth: Mouth,
        has_voice: Box<dyn Fn() -> bool + Send>,
    ) -> ReaderService {
        ReaderService {
            compositor,
            mouth,
            has_voice,
            reader: Reader::new(Lang::from_env()),
            on: false,
            rate: 100,
            changed: HashSet::new(),
            hand: None,
            greeting: false,
        }
    }

    fn watch(&mut self) {
        let on = self.on;
        if let Some(hand) = &mut self.hand {
            hand.send(TreeRequest::Watch {
                on,
                keys: MODIFIERS,
            });
        }
    }

    fn tune(&self) {
        let rate = u16::try_from(self.rate).unwrap_or(100);
        self.mouth.set(self.reader.words().lang(), rate);
    }

    /// Switches the reading; said in both directions, so that the key can be trusted.
    fn turn(&mut self, on: bool, bus: &Bus<'_, Self>) {
        if self.on == on {
            return;
        }
        self.on = on;
        self.reader.forget();
        let key = if on { "reader.on" } else { "reader.off" };
        self.mouth.say(&self.reader.words().text(key), true);
        self.greeting = on;
        self.watch();
        self.tell(bus);
        bus.log(Record::new(Level::Info, "reader.switched").flag("on", on));
    }

    fn tell(&self, bus: &Bus<'_, Self>) {
        bus.retain(&ReaderState {
            on: self.on,
            voice: (self.has_voice)(),
        });
    }

    fn setting(&mut self, key: &str, value: &SettingValue, bus: &Bus<'_, Self>) {
        match (key, value) {
            (SETTING, SettingValue::Flag(on)) => self.turn(*on, bus),
            (RATE, SettingValue::Integer(rate)) => {
                self.rate = (*rate).clamp(RATES.0, RATES.1);
                self.tune();
            }
            (LANG_KEY, SettingValue::Text(tag)) => {
                if let Some(lang) = Lang::parse(tag) {
                    self.reader.set_lang(lang.or_fallback());
                    self.tune();
                }
            }
            _ => {}
        }
    }

    /// Reads the settings once, beside the loop: the settings service may be starting. A change
    /// that comes meanwhile is newer than this answer.
    fn learn(bus: &Bus<'_, Self>) {
        bus.later(|client: &BusClient| {
            let wait = Duration::from_secs(2);
            let mut access = client.call(&Accessibility {}, wait);
            for _ in 0..TRIES {
                if access.is_ok() {
                    break;
                }
                std::thread::sleep(AGAIN);
                access = client.call(&Accessibility {}, wait);
            }
            let get = Get {
                key: LANG_KEY.to_owned(),
            };
            let lang = client.call(&get, wait).ok().and_then(|r| r.value);
            Box::new(move |s: &mut ReaderService, bus: &Bus<'_, ReaderService>| {
                if let Some(lang) = lang {
                    s.setting(LANG_KEY, &lang, bus);
                }
                for (key, value) in access.iter().flat_map(|a| &a.values) {
                    if !s.changed.contains(key) {
                        s.setting(key, value, bus);
                    }
                }
            })
        });
    }

    /// Stores a setting of its own; the change comes back as `settings.changed`.
    fn store(key: &str, value: SettingValue, bus: &Bus<'_, Self>) {
        let set = SetAccessibility {
            key: key.to_owned(),
            value,
        };
        bus.later(move |client: &BusClient| {
            let kept = client.call(&set, Duration::from_secs(5)).is_ok();
            Box::new(move |_: &mut ReaderService, bus: &Bus<'_, ReaderService>| {
                if !kept {
                    bus.log(Record::new(Level::Warn, "reader.not_stored"));
                }
            })
        });
    }

    fn heard(&mut self, heard: Heard, bus: &Bus<'_, Self>) {
        let all = match heard {
            Heard::Tree(tree) if self.on => self.reader.tree(*tree),
            Heard::Key(c) if self.on || c == crate::keys::Command::Switch => self.reader.key(c),
            Heard::Nothing => {
                self.reader.nothing();
                Vec::new()
            }
            Heard::Gone => {
                self.reader.forget();
                Vec::new()
            }
            _ => Vec::new(),
        };
        for out in all {
            self.perform(out, bus);
        }
    }

    fn perform(&mut self, out: Out, bus: &Bus<'_, Self>) {
        match out {
            Out::Say { line, stop } => {
                let greeted = std::mem::take(&mut self.greeting);
                self.mouth.say(&line, stop && !greeted);
            }
            Out::Spell(letters) => self.mouth.spell(letters),
            Out::Hush => self.mouth.hush(),
            Out::Act { tree, node, act } => {
                let (node, part) = node;
                let request = TreeRequest::Act {
                    tree,
                    node,
                    part,
                    act,
                };
                if let Some(hand) = &mut self.hand {
                    hand.send(request);
                }
            }
            Out::Switch => {
                let on = !self.on;
                self.turn(on, bus);
                Self::store(SETTING, SettingValue::Flag(on), bus);
            }
            Out::Rate(faster) => {
                let step = if faster { RATES.2 } else { -RATES.2 };
                self.rate = (self.rate + step).clamp(RATES.0, RATES.1);
                self.tune();
                let percent = self.rate.to_string();
                let words = self.reader.words();
                let line = words.with("reader.rate", "percent", &percent);
                self.mouth.say(&line, true);
                Self::store(RATE, SettingValue::Integer(self.rate), bus);
            }
        }
    }
}

impl Service for ReaderService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![Changed::TOPIC]
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        self.tell(bus);
        let (tx, rx) = channel();
        let Ok((wake, woken)) = UnixStream::pair() else {
            return;
        };
        let (path, poster) = (self.compositor.clone(), bus.poster());
        let thread = std::thread::Builder::new().name("reader-compositor".into());
        let started = thread.spawn(move || {
            let _ = woken.set_nonblocking(true);
            Line {
                path,
                rx,
                woken,
                poster,
                on: None,
            }
            .run();
        });
        if started.is_ok() {
            self.hand = Some(Hand { tx, wake });
        } else {
            bus.log(Record::new(Level::Error, "reader.no_thread"));
        }
        Self::learn(bus);
    }

    fn request(&mut self, request: IncomingRequest, _bus: &Bus<'_, Self>) {
        let _ = request.fail(ErrorCode::UnknownMethod);
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if let Ok(c) = event.decode::<Changed>() {
            if c.key == SETTING || c.key == RATE {
                self.changed.insert(c.key.clone());
            }
            self.setting(&c.key, &c.value, bus);
        }
    }
}

/// The connection to the compositor, on a thread of its own.
struct Line {
    path: PathBuf,
    rx: Receiver<TreeRequest>,
    woken: UnixStream,
    poster: Poster<ReaderService>,
    /// The last [`TreeRequest::Watch`]: a new connection begins with it.
    on: Option<TreeRequest>,
}

impl Line {
    fn run(mut self) {
        loop {
            if let Ok(client) = Client::connect(&self.path, "ultar-reader") {
                self.read(client);
                if !self.post(Heard::Gone) {
                    return;
                }
            }
            // the compositor is starting (again)
            std::thread::sleep(AGAIN);
        }
    }

    fn post(&self, heard: Heard) -> bool {
        self.poster
            .post(Box::new(move |s: &mut ReaderService, bus| {
                s.heard(heard, bus)
            }))
    }

    /// Hands events over until the connection ends.
    fn read(&mut self, mut client: Client) {
        let mut trees = TreeAssembly::default();
        if let Some(watch) = self.on.clone() {
            if client.send(&Request::Tree(watch)).is_err() {
                return;
            }
        }
        loop {
            while let Ok(request) = self.rx.try_recv() {
                if matches!(request, TreeRequest::Watch { .. }) {
                    self.on = Some(request.clone());
                }
                if client.send(&Request::Tree(request)).is_err() {
                    return;
                }
            }
            loop {
                match client.next_event(Some(Duration::ZERO)) {
                    Ok(Some(event)) => {
                        let heard = hear(event, &mut trees);
                        if heard.is_some_and(|h| !self.post(h)) {
                            return;
                        }
                    }
                    Ok(None) => break,
                    Err(_) => return,
                }
            }
            let fds = [client.fd(), self.woken.as_fd()];
            ultar_hal_linux::kernel::wait_readable(&fds, -1);
            let mut bytes = [0u8; 64];
            while matches!(self.woken.read(&mut bytes), Ok(n) if n > 0) {}
        }
    }
}

/// What an event of the compositor means for the reader (`None`: nothing).
fn hear(event: Event, trees: &mut TreeAssembly) -> Option<Heard> {
    let Event::Tree(event) = event else {
        return None;
    };
    match event {
        TreeEvent::Chunk(chunk) => trees.take(*chunk).map(|t| Heard::Tree(Box::new(t))),
        TreeEvent::Done { ask: 0, .. } => Some(Heard::Nothing),
        TreeEvent::Key {
            code, modifiers, ..
        } => command(code, modifiers).map(Heard::Key),
        _ => None,
    }
}
