//! The output of calls and of single apps over the real bus (OFFEN-PLAN 8.2c T2): the real
//! `ultar-audiod` with two sound nodes (files), Settings as the caller, a call and a music
//! player on their sockets. The call is heard in the headset's node, the music in the default
//! one; the choice survives a restart; only the policy's callers may change it. What was chosen
//! is used as soon as it is plugged in, not only when it is there at the start, and wherever it
//! is plugged in: the device is known, not its socket (OFFEN-PLAN 4.24).

use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_audio_stream::{Class, Direction, Hello, Stream};
use ultar_bus::messages::audio::{
    AudioOutcome, AudioState, Inputs, Output, Outputs, Routes, RoutesReply, SetAppOutput,
    SetCallDevice, SetOutput, SetVolume,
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
identity = "system.calld"
call = ["audio.call", "audio.ring", "audio.capture"]

[[rule]]
identity = "system.mediad"
call = ["audio.play"]

[[rule]]
identity = "app.settings"
subscribe = ["audio.state"]
call = ["audio.outputs", "audio.inputs", "audio.routes", "audio.set_output", "audio.set_call_device", "audio.set_app_output", "audio.set_volume"]
"#;

struct Bench {
    world: World,
    node: PathBuf,
    sockets: PathBuf,
    daemon: Option<Daemon>,
}

impl Bench {
    fn start(tag: &str) -> Bench {
        let who = [
            "system.audiod",
            "system.settingsd",
            "system.calld",
            "system.mediad",
            "app.settings",
        ];
        let world = World::new(tag, POLICY, &who);
        let sockets = world.subdir("sock");
        let node = world.subdir("snd").join("pcm");
        let mut bench = Bench {
            world,
            node,
            sockets,
            daemon: None,
        };
        bench.run(&["pcm", "pcm-usb0"]);
        bench
    }

    /// Starts the daemon (again) with the sound nodes `nodes`.
    fn run(&mut self, nodes: &[&str]) {
        self.daemon = None;
        self.plug(nodes);
        let _ = std::fs::remove_dir_all(&self.sockets);
        std::fs::create_dir_all(&self.sockets).unwrap();
        let args = [
            ("--state", self.world.subdir("state")),
            ("--root", self.world.subdir("root")),
            ("--device", self.node.clone()),
            ("--cards", self.node.with_file_name("ton")),
            ("--policy", self.world.policy_file()),
            ("--stream-dir", self.sockets.clone()),
        ];
        let mut argv: Vec<&str> = Vec::new();
        for (key, path) in &args {
            argv.extend([*key, path.to_str().unwrap()]);
        }
        argv.extend(["--streams", "system.calld,system.mediad"]);
        let program = env!("CARGO_BIN_EXE_ultar-audiod");
        self.daemon = Some(self.world.spawn(program, "system.audiod", &argv));
        for who in ["system.calld", "system.mediad"] {
            let sock = self.sock(who);
            assert!(wait_until(WAIT, || sock.exists()), "no socket for {who}");
        }
        // (its sockets may stand before the bus knows it)
        let settings = self.world.client("app.settings");
        let all = || {
            let reply = settings.call(&Outputs {}, Duration::from_secs(5));
            reply.is_ok_and(|r| r.outputs.len() == nodes.len())
        };
        assert!(wait_until(WAIT, all), "every card");
    }

    /// Exactly `nodes` are there; a file as a node is written from its beginning again.
    fn plug(&self, nodes: &[&str]) {
        for old in ["pcm", "pcm-usb0", "pcm-usb1", "mic-usb0"] {
            let _ = std::fs::remove_file(self.node.with_file_name(old));
        }
        for name in nodes {
            std::fs::write(self.node.with_file_name(name), b"").unwrap();
        }
    }

    /// The built-in card and the headsets `usb`, as the kernel says it: node, socket, name and
    /// serial number.
    fn headsets(&self, usb: &[[&str; 4]]) -> Vec<String> {
        let mut said = "[pcm]\nspielt=ja\nnimmt_auf=ja\nausgang=lautsprecher\n".to_owned();
        let mut nodes = vec!["pcm"];
        for [node, socket, name, serial] in usb {
            said +=
                &format!("[{node}]\nspielt=ja\nnimmt_auf=ja\nkennung=0b0e:0301\nort={socket}\n");
            said += &format!("name={name}\nserie={serial}\n");
            nodes.push(*node);
        }
        std::fs::write(self.node.with_file_name("ton"), said).unwrap();
        self.plug(&nodes);
        nodes.into_iter().map(str::to_owned).collect()
    }

    /// Starts the daemon (again) with the headsets `usb`.
    fn run_headsets(&mut self, usb: &[[&str; 4]]) {
        let nodes = self.headsets(usb);
        let nodes: Vec<&str> = nodes.iter().map(String::as_str).collect();
        self.run(&nodes);
    }

    /// The output in use, as soon as it `is` what is expected.
    fn used(&self, is: &dyn Fn(&Output) -> bool) -> Output {
        let used = || {
            let outputs = self.ask(&Outputs {}).outputs;
            outputs.into_iter().find(|o| o.active).unwrap()
        };
        assert!(wait_until(WAIT, || is(&used())), "{:?}", used());
        used()
    }

    fn sock(&self, who: &str) -> PathBuf {
        self.sockets.join(format!("{who}.sock"))
    }

    fn ask<C: Call>(&self, message: &C) -> C::Reply {
        let settings = self.world.client("app.settings");
        settings.call(message, Duration::from_secs(5)).unwrap()
    }

    /// What the service says of the output in use.
    fn state(&self) -> AudioState {
        let settings = self.world.client("app.settings");
        let states = settings.subscribe::<AudioState>().unwrap();
        states.recv_timeout(WAIT).unwrap()
    }

    fn call_in(&self, output: Option<&str>) -> AudioOutcome {
        let wish = SetCallDevice {
            output: output.map(str::to_owned),
            input: None,
        };
        self.ask(&wish).outcome
    }

    /// Plays 0.4 s of a constant level as `who`; what each node was given meanwhile.
    fn play(&self, who: &str, class: Class, v: i16) -> (Vec<i16>, Vec<i16>) {
        let usb = self.node.with_file_name("pcm-usb0");
        let before = (samples(&self.node).len(), samples(&usb).len());
        let hello = Hello::new(class, Direction::Play, 48_000, 2);
        let mut stream = Stream::connect(&self.sock(who), hello).unwrap();
        for _ in 0..40 {
            stream.push(&vec![v; 960]).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(stream);
        std::thread::sleep(Duration::from_millis(300));
        let new = |path: &Path, from: usize| samples(path)[from..].to_vec();
        (new(&self.node, before.0), new(&usb, before.1))
    }
}

/// Which nodes get the music that plays now: the default one, the headset's.
fn heard(b: &Bench) -> (bool, bool) {
    // (emptied, not made anew: the daemon may hold the file)
    for node in [b.node.clone(), b.node.with_file_name("pcm-usb0")] {
        if node.exists() {
            std::fs::write(&node, b"").unwrap();
        }
    }
    let (main, usb) = b.play("system.mediad", Class::Media, 9_000);
    (loudest(&main) > 1_000, loudest(&usb) > 1_000)
}

/// Waits until the service says that `id` is the one in use.
fn in_use(id: &str, list: impl Fn() -> Vec<Output>) {
    let now = || list().iter().any(|o| o.active && o.id == id);
    assert!(wait_until(WAIT, now), "{id} in use");
}

fn samples(path: &Path) -> Vec<i16> {
    // (no such card: it was given nothing)
    let bytes = std::fs::read(path).unwrap_or_default();
    let pairs = bytes.chunks_exact(2);
    pairs.map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
}

fn loudest(x: &[i16]) -> i16 {
    x.iter().copied().max().unwrap_or(0)
}

#[test]
fn a_call_is_heard_in_its_own_output_also_after_a_restart() {
    let mut b = Bench::start("routes");
    assert_eq!(b.ask(&Routes {}), RoutesReply::default());
    // full volume, so that the level says which card played
    assert_eq!(
        b.ask(&SetVolume { percent: 100 }).outcome,
        AudioOutcome::Done
    );
    let (main, usb) = b.play("system.calld", Class::Call, 9_000);
    assert!(loudest(&main) > 8_000 && usb.is_empty(), "nothing chosen");

    assert_eq!(b.call_in(Some("usb9")), AudioOutcome::Invalid);
    assert_eq!(b.call_in(Some("usb0")), AudioOutcome::Done);
    let (main, usb) = b.play("system.calld", Class::Call, 9_000);
    assert_eq!(loudest(&main), 0, "the call is not in the speakers");
    // the headset's own volume (70 % until somebody turns it): the gain follows its square
    let want = 9_000.0 * 0.49;
    assert!(
        (f32::from(loudest(&usb)) - want).abs() < 60.0,
        "{}",
        loudest(&usb)
    );
    let (main, usb) = b.play("system.mediad", Class::Media, 9_000);
    assert!(loudest(&main) > 8_000 && loudest(&usb) == 0, "music stays");

    b.run(&["pcm", "pcm-usb0"]);
    let kept = b.ask(&Routes {});
    assert_eq!(kept.call_output.as_deref(), Some("usb0"));
    let (main, usb) = b.play("system.calld", Class::Call, 9_000);
    assert!(
        loudest(&main) == 0 && loudest(&usb) > 4_000,
        "after a restart"
    );
    assert_eq!(b.call_in(None), AudioOutcome::Done);
    let (main, usb) = b.play("system.calld", Class::Call, 9_000);
    assert!(loudest(&main) > 8_000 && loudest(&usb) == 0);
}

#[test]
fn an_app_keeps_the_output_it_was_given_and_only_settings_may_give_it() {
    let b = Bench::start("routes-app");
    let give = SetAppOutput {
        app: "browser".into(),
        output: Some("usb0".into()),
    };
    assert_eq!(b.ask(&give).outcome, AudioOutcome::Done);
    let apps = b.ask(&Routes {}).apps;
    assert_eq!(
        (apps[0].app.as_str(), apps[0].output.as_str()),
        ("browser", "usb0")
    );
    let nameless = SetAppOutput {
        app: String::new(),
        output: None,
    };
    assert_eq!(b.ask(&nameless).outcome, AudioOutcome::Invalid);
    let player = b.world.client("system.mediad");
    assert!(player.call(&give, Duration::from_secs(2)).is_err());
    assert!(player.call(&Routes {}, Duration::from_secs(2)).is_err());
}

/// A headset that comes only after the start, or that was pulled out and is plugged in again: the
/// settings name it as the output in use, and there the music plays. It stayed in the speakers, and
/// choosing the headset once more changed nothing (test device in a VM, 25.12.2026).
#[test]
fn the_chosen_output_plays_as_soon_as_it_is_plugged_in() {
    let mut b = Bench::start("routes-plug");
    let set = SetOutput { id: "usb0".into() };
    assert_eq!(b.ask(&set).outcome, AudioOutcome::Done);
    assert_eq!(heard(&b), (false, true), "chosen");

    b.run(&["pcm"]);
    let usb = b.node.with_file_name("pcm-usb0");
    let outputs = |b: &Bench| b.ask(&Outputs {}).outputs;
    in_use("card0", || outputs(&b));
    assert_eq!(heard(&b), (true, false), "not there at the start");
    std::fs::write(&usb, b"").unwrap();
    in_use("usb0", || outputs(&b));
    assert_eq!(heard(&b), (false, true), "plugged in");

    std::fs::remove_file(&usb).unwrap();
    in_use("card0", || outputs(&b));
    assert_eq!(heard(&b), (true, false), "pulled out");
    std::fs::write(&usb, b"").unwrap();
    in_use("usb0", || outputs(&b));
    assert_eq!(heard(&b), (false, true), "plugged in again");
}

/// The same for a microphone: one that is plugged in records from then on, as the settings say.
#[test]
fn a_microphone_records_as_soon_as_it_is_plugged_in() {
    let mut b = Bench::start("routes-mic");
    b.run(&["pcm"]);
    let recorded = |b: &Bench| {
        let hello = Hello::new(Class::Media, Direction::Capture, 48_000, 1);
        let mut stream = Stream::connect(&b.sock("system.calld"), hello).unwrap();
        let mut got = Vec::new();
        let loud = || {
            let _ = stream.pull(&mut got);
            loudest(&got) > 1_000
        };
        wait_until(Duration::from_secs(2), loud)
    };
    assert!(!recorded(&b), "the default card is silent");
    // half a minute of a constant level
    let sound = 5_000i16.to_le_bytes().repeat(2 * 48_000 * 30);
    std::fs::write(b.node.with_file_name("mic-usb0"), sound).unwrap();
    in_use("mic0", || b.ask(&Inputs {}).inputs);
    // (the service looks for new cards every five seconds)
    assert!(wait_until(WAIT, || recorded(&b)), "the new microphone");
}

/// The headset somebody chose is the one in use again in whatever socket it comes back, with its
/// volume, for calls too, and not the other one that took its node's number; while it is gone the
/// settings call it by its name (OFFEN-PLAN 4.24).
#[test]
fn the_chosen_headset_is_known_again_in_another_socket() {
    let mut b = Bench::start("routes-again");
    let jabra = |node, socket| [node, socket, "Jabra Link 380", "S-1"];
    let other = ["pcm-usb0", "1-2", "Jabra Link 380", "S-2"];
    b.run_headsets(&[jabra("pcm-usb0", "1-2")]);
    let id = b.ask(&Outputs {}).outputs[1].id.clone();
    assert!(
        !id.contains("S-1"),
        "a serial number is nobody's business: {id}"
    );
    let done = |outcome| assert_eq!(outcome, AudioOutcome::Done);
    done(b.ask(&SetOutput { id: id.clone() }).outcome);
    done(b.ask(&SetVolume { percent: 35 }).outcome);
    done(b.call_in(Some(&id)));

    b.headsets(&[]);
    b.used(&|o| o.id == "card0");
    let absent = b.ask(&Routes {}).absent;
    assert_eq!(
        (absent.len(), absent[0].name.own.as_str()),
        (1, "Jabra Link 380")
    );

    // another one of the same kind in its socket, with the number its node had
    b.headsets(&[other, jabra("pcm-usb1", "2-1.4")]);
    let again = b.used(&|o| o.id != "card0");
    assert_ne!(again.id, id, "another socket");
    assert_eq!(again.name.number, 2, "two that read the same");
    let routes = b.ask(&Routes {});
    assert_eq!(routes.call_output.as_ref(), Some(&again.id));
    assert!(routes.absent.is_empty());
    let state = b.state();
    assert_eq!(state.output_id.as_ref(), Some(&again.id));
    assert_eq!((state.output, state.volume_percent), (again.name, 35));

    // moved while the device was off
    b.run_headsets(&[other, jabra("pcm-usb1", "1-3")]);
    let after = b.used(&|o| o.id.ends_with("@1-3"));
    assert_eq!(b.state().volume_percent, 35, "after {}", after.id);

    // gone again: its name moved along with it
    b.headsets(&[other]);
    b.used(&|o| o.id == "card0");
    assert_eq!(b.ask(&Routes {}).absent[0].name.own, "Jabra Link 380");
}

/// Two headsets nothing tells apart, as cheap ones are: the one that stays is not taken for the
/// chosen one that was pulled out; what comes back is.
#[test]
fn a_twin_that_stays_is_not_the_one_that_was_pulled_out() {
    let mut b = Bench::start("routes-twin");
    let twin = |node, socket| [node, socket, "USB Headset", "000000000001"];
    let stays = twin("pcm-usb1", "1-3");
    b.run_headsets(&[twin("pcm-usb0", "1-2"), stays]);
    let outputs = b.ask(&Outputs {}).outputs;
    let id = outputs[1].id.clone();
    assert!(id.ends_with("@1-2"), "{outputs:?}");
    let numbers: Vec<u8> = outputs.iter().map(|o| o.name.number).collect();
    assert_eq!(numbers, [0, 0, 2]);
    assert_eq!(b.ask(&SetOutput { id }).outcome, AudioOutcome::Done);

    b.headsets(&[stays]);
    b.used(&|o| o.id == "card0");
    b.headsets(&[stays, twin("pcm-usb0", "1-4")]);
    b.used(&|o| o.id.ends_with("@1-4"));
}
