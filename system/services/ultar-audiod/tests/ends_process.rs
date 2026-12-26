//! A socket beside the speakers over the real bus (OFFEN-PLAN 4.25): the real `ultar-audiod` with
//! the built-in card as files – its node, its switch, the kernel's report –, a stand-in for the
//! card's driver, Settings as the caller and a music player. Headphones take the sound over while
//! it plays, with a volume of their own; what somebody chose holds until something is plugged in
//! or pulled out, and across a restart. And a computer without speakers (OFFEN-PLAN 4.12): its
//! monitor plays while nothing is plugged in, and comes and goes with its picture.

use std::fs::OpenOptions;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use ultar_audio_stream::{Class, Direction, Hello, Stream};
use ultar_bus::messages::audio::{
    AudioOutcome, AudioState, DeviceKind, Inputs, InputsReply, Output, Outputs, Routes,
    SetCallDevice, SetInput, SetOutput, SetVolume,
};
use ultar_bus::Call;
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.audiod"
register = ["audio"]
publish = ["audio.state", "audio.mic", "audio.mic_state", "audio.streams"]
subscribe = ["settings.changed", "session.state", "account.removed"]
call = ["settings.get", "launcher.list"]

[[rule]]
identity = "system.settingsd"
register = ["settings"]
publish = ["settings.changed"]

[[rule]]
identity = "system.mediad"
call = ["audio.play"]

[[rule]]
identity = "app.settings"
subscribe = ["audio.state"]
call = ["audio.outputs", "audio.inputs", "audio.routes", "audio.set_output", "audio.set_input", "audio.set_call_device", "audio.set_volume"]
"#;

/// What the driver knows of the card's two sides, playing and hearing.
#[derive(Clone, Copy, Default, PartialEq)]
struct Card {
    plugged: [bool; 2],
    /// `1`: what is built in, `2`: the socket, else what is plugged in decides.
    wish: [u8; 2],
    /// It has sockets only, one for each side.
    bare: bool,
    /// A monitor beside it plays.
    monitor: bool,
}

/// A computer without speakers.
const BARE: Card = Card {
    plugged: [false; 2],
    wish: [0; 2],
    bare: true,
    monitor: false,
};

fn word(yes: bool) -> &'static str {
    if yes {
        "ja"
    } else {
        "nein"
    }
}

impl Card {
    fn report(self) -> String {
        let own = "[pcm]\nspielt=ja\nnimmt_auf=ja\n";
        let sides = if self.bare {
            let empty = word(!self.plugged[0]);
            format!("ausgang=kopfhoerer\neingang=mikrofon-buchse\nausgang-leer={empty}\n")
        } else {
            self.sides()
        };
        let monitor = if self.monitor {
            "[pcm-bild]\nspielt=ja\nnimmt_auf=nein\nausgang=displayport\nname=VX3218\n"
        } else {
            ""
        };
        [own, &sides, monitor].concat()
    }

    fn sides(self) -> String {
        let mut said = String::new();
        let sides = [
            ("ausgang", "lautsprecher", "kopfhoerer"),
            ("eingang", "mikrofon", "mikrofon-buchse"),
        ];
        for (i, (side, fixed, socket)) in sides.into_iter().enumerate() {
            let used = match self.wish[i] {
                b'1' => false,
                b'2' => true,
                _ => self.plugged[i],
            };
            let (now, name) = if used {
                (socket, "buchse")
            } else {
                (fixed, "fest")
            };
            said += &format!("{side}={now}\n{side}-fest={fixed}\n{side}-buchse={socket}\n");
            said += &format!(
                "{side}-steckt={}\n{side}-nutzt={name}\n",
                word(self.plugged[i])
            );
        }
        said
    }
}

/// The driver of the built-in card, as far as its ends go.
struct Driver {
    dir: PathBuf,
    card: Arc<Mutex<Card>>,
    /// Every choice it was told.
    told: Arc<Mutex<Vec<String>>>,
    /// It follows them.
    follows: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn write_report(dir: &std::path::Path, card: Card) {
    let next = dir.join("ton.neu");
    std::fs::write(&next, card.report()).unwrap();
    std::fs::rename(next, dir.join("ton")).unwrap();
}

impl Driver {
    fn start(dir: PathBuf, card: Card) -> Driver {
        write_report(&dir, card);
        std::fs::write(dir.join("pcm-weg"), b"").unwrap();
        let mut driver = Driver {
            dir: dir.clone(),
            card: Arc::new(Mutex::new(card)),
            told: Arc::default(),
            follows: Arc::new(AtomicBool::new(true)),
            stop: Arc::default(),
            thread: None,
        };
        let (card, told) = (driver.card.clone(), driver.told.clone());
        let (follows, stop) = (driver.follows.clone(), driver.stop.clone());
        driver.thread = Some(std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
                let mut open = OpenOptions::new();
                let mut switch = open
                    .read(true)
                    .write(true)
                    .open(dir.join("pcm-weg"))
                    .unwrap();
                let mut said = [0; 2];
                if switch.read_exact(&mut said).is_err() {
                    continue;
                }
                switch.set_len(0).unwrap();
                let mut card = card.lock().unwrap();
                told.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&said).into());
                if follows.load(Ordering::SeqCst) {
                    for (wish, letter) in card.wish.iter_mut().zip(said) {
                        *wish = if letter == b'-' { *wish } else { letter };
                    }
                    write_report(&dir, *card);
                }
            }
        }));
        driver
    }

    /// Headphones and a microphone are in their sockets or not; a choice is over where that changes.
    fn plug(&self, plugged: [bool; 2]) {
        let mut card = self.card.lock().unwrap();
        for (side, now) in plugged.into_iter().enumerate() {
            if card.plugged[side] != now {
                (card.plugged[side], card.wish[side]) = (now, b'0');
            }
        }
        write_report(&self.dir, *card);
    }

    /// The monitor has a picture and plays, or its cable is pulled.
    fn monitor(&self, there: bool) {
        let node = self.dir.join("pcm-bild");
        if there {
            std::fs::write(node, b"").unwrap();
        } else {
            std::fs::remove_file(node).unwrap();
        }
        let mut card = self.card.lock().unwrap();
        card.monitor = there;
        write_report(&self.dir, *card);
    }

    /// The machine was started anew: it knows of no choice.
    fn anew(&self) {
        let mut card = self.card.lock().unwrap();
        card.wish = [b'0'; 2];
        write_report(&self.dir, *card);
        self.told.lock().unwrap().clear();
    }

    fn told(&self) -> Vec<String> {
        std::mem::take(&mut *self.told.lock().unwrap())
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Bench {
    world: World,
    driver: Driver,
    daemon: Option<Daemon>,
}

impl Bench {
    fn start(tag: &str) -> Bench {
        Bench::with(tag, Card::default())
    }

    fn with(tag: &str, card: Card) -> Bench {
        let who = [
            "system.audiod",
            "system.settingsd",
            "system.mediad",
            "app.settings",
        ];
        let world = World::new(tag, POLICY, &who);
        let dir = world.subdir("snd");
        std::fs::write(dir.join("pcm"), b"").unwrap();
        let mut bench = Bench {
            driver: Driver::start(dir, card),
            world,
            daemon: None,
        };
        bench.run();
        bench
    }

    /// Starts the daemon (again).
    fn run(&mut self) {
        self.daemon = None;
        let (world, sockets) = (&self.world, self.world.subdir("sock"));
        let _ = std::fs::remove_file(sockets.join("system.mediad.sock"));
        let args = [
            ("--state", world.subdir("state")),
            ("--root", world.subdir("root")),
            ("--device", self.driver.dir.join("pcm")),
            ("--cards", self.driver.dir.join("ton")),
            ("--policy", world.policy_file()),
            ("--stream-dir", sockets.clone()),
        ];
        let mut argv: Vec<&str> = Vec::new();
        for (key, path) in &args {
            argv.extend([*key, path.to_str().unwrap()]);
        }
        argv.extend(["--streams", "system.mediad"]);
        let program = env!("CARGO_BIN_EXE_ultar-audiod");
        self.daemon = Some(world.spawn(program, "system.audiod", &argv));
        let there = || sockets.join("system.mediad.sock").exists() && !self.outputs().is_empty();
        assert!(wait_until(WAIT, there), "the sound server");
    }

    fn try_ask<C: Call>(&self, message: &C) -> Option<C::Reply> {
        let settings = self.world.client("app.settings");
        settings.call(message, Duration::from_secs(5)).ok()
    }

    fn ask<C: Call>(&self, message: &C) -> C::Reply {
        self.try_ask(message).unwrap()
    }

    fn outputs(&self) -> Vec<Output> {
        self.try_ask(&Outputs {})
            .map(|r| r.outputs)
            .unwrap_or_default()
    }

    fn choose(&self, id: &str) -> AudioOutcome {
        self.ask(&SetOutput { id: id.into() }).outcome
    }

    fn hear(&self, id: &str) -> AudioOutcome {
        self.ask(&SetInput { id: id.into() }).outcome
    }

    /// Waits until these are the outputs, the one in use first in `ids`.
    fn plays(&self, ids: &[&str]) {
        let now = || ordered(self.outputs()) == ids;
        assert!(wait_until(WAIT, now), "{:?}, not {ids:?}", self.outputs());
    }

    fn hears(&self, ids: &[&str], automatic: bool) {
        let now = || self.ask(&Inputs {});
        let is = |r: InputsReply| r.automatic == automatic && ordered(r.inputs) == ids;
        assert!(wait_until(WAIT, || is(now())), "{:?}, not {ids:?}", now());
    }

    /// What the service says of the output in use.
    fn state(&self) -> AudioState {
        let settings = self.world.client("app.settings");
        let states = settings.subscribe::<AudioState>().unwrap();
        states.recv_timeout(WAIT).unwrap()
    }
}

/// The ids, the one in use first.
fn ordered(mut all: Vec<Output>) -> Vec<String> {
    all.sort_by_key(|o| !o.active);
    all.into_iter().map(|o| o.id).collect()
}

/// Music of a constant level until it is dropped.
struct Music(Arc<AtomicBool>, Option<JoinHandle<()>>);

impl Music {
    fn start(b: &Bench) -> Music {
        let stop = Arc::new(AtomicBool::new(false));
        let (socket, until) = (
            b.world.subdir("sock").join("system.mediad.sock"),
            stop.clone(),
        );
        let hello = Hello::new(Class::Media, Direction::Play, 48_000, 2);
        let play = move || {
            let mut stream = Stream::connect(&socket, hello).unwrap();
            while !until.load(Ordering::SeqCst) {
                stream.push(&[9_000; 960]).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        Music(stop, Some(std::thread::spawn(play)))
    }
}

impl Drop for Music {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
        let played = self.1.take().map(JoinHandle::join);
        assert!(
            played.is_none_or(|p| p.is_ok()),
            "the music went on all the time"
        );
    }
}

/// Waits until the level `v` is played to `node`: soon, not only when the service looks the next
/// time.
fn soon(node: &std::path::Path, v: i16, what: &str) {
    let start = std::time::Instant::now();
    assert!(wait_until(WAIT, || level(node, v)), "{what}: {v}");
    assert!(start.elapsed() < Duration::from_secs(2), "{what}: late");
}

/// Whether the last sound in the file `node` has the level `v`.
fn level(node: &std::path::Path, v: i16) -> bool {
    let bytes = std::fs::read(node).unwrap();
    let last = bytes
        .rchunks_exact(2)
        .next()
        .map(|b| i16::from_le_bytes([b[0], b[1]]));
    last.is_some_and(|l| l.abs_diff(v) < 60)
}

#[test]
fn headphones_take_the_sound_over_with_their_own_volume() {
    let b = Bench::start("ends");
    b.plays(&["card0"]);
    assert_eq!(
        b.ask(&SetVolume { percent: 100 }).outcome,
        AudioOutcome::Done
    );
    let node = b.driver.dir.join("pcm");
    let music = Music::start(&b);
    assert!(
        wait_until(WAIT, || level(&node, 9_000)),
        "the speakers' volume"
    );
    // the sound server goes on with the card it has: a new file in its place stays empty
    let same = b.driver.dir.join("held");
    std::fs::rename(&node, &same).unwrap();
    std::fs::write(&node, b"").unwrap();

    b.driver.plug([true, false]);
    // (70 percent, felt evenly: 0.49)
    soon(&same, 4_410, "the headphones' volume");
    b.plays(&["card0-buchse", "card0"]);
    let state = b.state();
    let said = (state.output.kind, state.volume_percent);
    assert_eq!(said, (DeviceKind::Headphones, 70));
    assert_eq!(
        b.ask(&SetVolume { percent: 50 }).outcome,
        AudioOutcome::Done
    );
    assert!(wait_until(WAIT, || level(&same, 2_250)));

    b.driver.plug([false, false]);
    assert!(wait_until(WAIT, || level(&same, 9_000)), "as before");
    b.plays(&["card0"]);
    b.driver.plug([true, false]);
    assert!(wait_until(WAIT, || level(&same, 2_250)), "it is remembered");
    drop(music);
    assert_eq!(std::fs::read(&node).unwrap(), b"", "without a pause");
    assert_eq!(b.driver.told(), [""; 0], "nobody chose anything");
}

#[test]
fn a_choice_holds_until_something_is_plugged_in_or_pulled_out() {
    let mut b = Bench::start("ends-choice");
    b.driver.plug([true, true]);
    b.plays(&["card0-buchse", "card0"]);
    b.hears(&["card0-buchse", "card0"], true);
    assert_eq!(
        (b.choose("card0"), b.hear("card0")),
        (AudioOutcome::Done, AudioOutcome::Done)
    );
    assert_eq!(b.driver.told(), ["1-", "-1"]);
    b.plays(&["card0", "card0-buchse"]);
    b.hears(&["card0", "card0-buchse"], false);

    // the machine is started anew: the card learns it again
    b.driver.anew();
    b.run();
    b.plays(&["card0", "card0-buchse"]);
    b.hears(&["card0", "card0-buchse"], false);
    assert_eq!(b.driver.told(), ["11"]);

    // pulled out and plugged in again: what is plugged in decides, on that side
    let music = Music::start(&b);
    b.driver.plug([false, true]);
    b.plays(&["card0"]);
    b.driver.plug([true, true]);
    b.plays(&["card0-buchse", "card0"]);
    b.hears(&["card0", "card0-buchse"], false);
    drop(music);
    assert_eq!(b.driver.told(), ["0-"], "the kernel forgets it as well");
    assert_eq!(b.hear(""), AudioOutcome::Done);
    b.hears(&["card0-buchse", "card0"], true);
    assert_eq!(b.driver.told(), ["-0"]);
}

#[test]
fn a_card_that_does_not_switch_says_so_and_nothing_is_kept() {
    let b = Bench::start("ends-stuck");
    b.driver.plug([true, true]);
    b.plays(&["card0-buchse", "card0"]);
    b.driver.follows.store(false, Ordering::SeqCst);
    assert_eq!(
        (b.choose("card0"), b.hear("card0")),
        (AudioOutcome::Failed, AudioOutcome::Failed)
    );
    assert_eq!(b.choose("card9"), AudioOutcome::Invalid);
    b.plays(&["card0-buchse", "card0"]);
    b.hears(&["card0-buchse", "card0"], true);
}

/// Calls are given the card; which end of it they are heard in is said, not chosen.
#[test]
fn calls_are_given_the_card_whichever_end_is_in_use() {
    let b = Bench::start("ends-calls");
    std::fs::write(b.driver.dir.join("pcm-usb0"), b"").unwrap();
    b.plays(&["card0", "usb0"]);
    assert_eq!(b.choose("usb0"), AudioOutcome::Done);
    b.driver.plug([true, false]);
    let calls = |id: &str| SetCallDevice {
        output: Some(id.into()),
        input: None,
    };
    b.plays(&["usb0", "card0-buchse", "card0"]);
    assert_eq!(b.ask(&calls("card0-buchse")).outcome, AudioOutcome::Done);
    let given = || b.ask(&Routes {}).call_output;
    assert_eq!(given().as_deref(), Some("card0-buchse"));
    b.driver.plug([false, false]);
    b.plays(&["usb0", "card0"]);
    let routes = b.ask(&Routes {});
    assert_eq!(routes.call_output.as_deref(), Some("card0"));
    assert!(routes.absent.is_empty(), "the card is there");
    // another card is chosen while headphones are in the socket: the built-in one has no part in it
    b.driver.plug([true, false]);
    b.plays(&["usb0", "card0-buchse", "card0"]);
    assert_eq!(b.choose("card0-buchse"), AudioOutcome::Done);
    assert_eq!(b.choose("usb0"), AudioOutcome::Done);
    b.plays(&["usb0", "card0-buchse", "card0"]);
    assert_eq!(b.driver.told(), [""; 0]);
}

/// Which card plays without a choice, while music plays: the monitor until headphones are plugged in.
#[test]
fn a_monitor_plays_while_nobody_hears_the_computer() {
    let b = Bench::with("ends-monitor", BARE);
    b.plays(&["card0"]);
    let (own, monitor) = (b.driver.dir.join("pcm"), b.driver.dir.join("pcm-bild"));
    let music = Music::start(&b);
    soon(&own, 4_410, "there is nothing else");
    b.driver.monitor(true);
    soon(&monitor, 4_410, "it came");
    b.plays(&["bild", "card0"]);
    let state = b.state();
    let called = (state.output.kind, state.output.own.as_str());
    assert_eq!(called, (DeviceKind::DisplayPort, "VX3218"));
    b.hears(&["card0"], true);
    assert_eq!(
        b.ask(&SetVolume { percent: 100 }).outcome,
        AudioOutcome::Done
    );
    soon(&monitor, 9_000, "its volume");

    // (a card nobody plays to is emptied: what is in it then is new)
    std::fs::write(&own, b"").unwrap();
    b.driver.plug([true, false]);
    soon(&own, 4_410, "headphones, with their volume");
    b.plays(&["card0", "bild"]);
    std::fs::write(&monitor, b"").unwrap();
    b.driver.plug([false, false]);
    soon(&monitor, 9_000, "they were pulled out");
    // its cable is pulled, and plugged in again
    std::fs::write(&own, b"").unwrap();
    b.driver.monitor(false);
    soon(&own, 4_410, "the picture went");
    b.plays(&["card0"]);
    b.driver.monitor(true);
    soon(&monitor, 9_000, "it is back");
    drop(music);
}

#[test]
fn what_somebody_chose_goes_before_the_monitor() {
    let mut b = Bench::with("ends-monitor-choice", BARE);
    b.driver.monitor(true);
    b.plays(&["bild", "card0"]);
    assert_eq!(b.choose("card0"), AudioOutcome::Done);
    b.plays(&["card0", "bild"]);
    let music = Music::start(&b);
    b.driver.monitor(false);
    b.plays(&["card0"]);
    b.driver.monitor(true);
    b.plays(&["card0", "bild"]);
    drop(music);
    b.run();
    b.plays(&["card0", "bild"]);
    // the monitor itself: also with headphones in the socket, and again when it comes back
    assert_eq!(b.choose("bild"), AudioOutcome::Done);
    let music = Music::start(&b);
    b.driver.plug([true, false]);
    b.driver.monitor(false);
    b.plays(&["card0"]);
    b.driver.monitor(true);
    b.plays(&["bild", "card0"]);
    drop(music);
    assert!(!b.ask(&Outputs {}).automatic);
    // handed back: headphones are in the socket, then nothing is
    assert_eq!(b.choose(""), AudioOutcome::Done);
    b.plays(&["card0", "bild"]);
    assert!(b.ask(&Outputs {}).automatic);
    b.driver.plug([false, false]);
    b.plays(&["bild", "card0"]);
    assert_eq!(b.driver.told(), [""; 0], "there is one way only");
}

#[test]
fn speakers_of_its_own_play_beside_a_monitor() {
    let b = Bench::start("ends-monitor-speakers");
    b.driver.monitor(true);
    b.plays(&["card0", "bild"]);
    b.driver.plug([true, false]);
    b.plays(&["card0-buchse", "card0", "bild"]);
    // the speakers although headphones are plugged in, and back to what is plugged in
    assert_eq!(b.choose("card0"), AudioOutcome::Done);
    b.plays(&["card0", "card0-buchse", "bild"]);
    assert_eq!(b.choose(""), AudioOutcome::Done);
    b.plays(&["card0-buchse", "card0", "bild"]);
    assert_eq!(b.driver.told(), ["1-", "0-"]);
}
