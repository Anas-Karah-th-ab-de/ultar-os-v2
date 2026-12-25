//! The output of calls and of single apps over the real bus (OFFEN-PLAN 8.2c T2): the real
//! `ultar-audiod` with two sound nodes (files), Settings as the caller, a call and a music
//! player on their sockets. The call is heard in the headset's node, the music in the default
//! one; the choice survives a restart; only the policy's callers may change it.

use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_audio_stream::{Class, Direction, Hello, Stream};
use ultar_bus::messages::audio::{
    AudioOutcome, Outputs, Routes, RoutesReply, SetAppOutput, SetCallDevice, SetVolume,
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
call = ["audio.outputs", "audio.routes", "audio.set_call_device", "audio.set_app_output", "audio.set_volume"]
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
        bench.run();
        bench
    }

    /// Starts the daemon (again).
    fn run(&mut self) {
        self.daemon = None;
        // a file as a node is written from its beginning again
        for name in ["pcm", "pcm-usb0"] {
            std::fs::write(self.node.with_file_name(name), b"").unwrap();
        }
        let _ = std::fs::remove_dir_all(&self.sockets);
        std::fs::create_dir_all(&self.sockets).unwrap();
        let args = [
            ("--state", self.world.subdir("state")),
            ("--root", self.world.subdir("root")),
            ("--device", self.node.clone()),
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
        // (its sockets may be there before it has registered at the bus)
        let settings = self.world.client("app.settings");
        let both = || {
            let outputs = settings.call(&Outputs {}, Duration::from_secs(5));
            outputs.is_ok_and(|o| o.outputs.len() == 2)
        };
        assert!(wait_until(WAIT, both), "both cards");
    }

    fn sock(&self, who: &str) -> PathBuf {
        self.sockets.join(format!("{who}.sock"))
    }

    fn ask<C: Call>(&self, message: &C) -> C::Reply {
        let settings = self.world.client("app.settings");
        settings.call(message, Duration::from_secs(5)).unwrap()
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

fn samples(path: &Path) -> Vec<i16> {
    let bytes = std::fs::read(path).unwrap();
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

    b.run();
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
