//! The sound of web pages on the TV box, end to end without WebKit: the GStreamer sink that
//! WebKit's page processes load (`system/hal/ultar-hal-wpe/gst/ultaraudiosink.c`) is built
//! with the GStreamer of this machine and played into by its `gst-launch-1.0`; the other end
//! is a stand-in for the sound server that speaks the real protocol (`ultar-audio-stream`).
//!
//! Needs the development files and tools of GStreamer (`pkg-config gstreamer-base-1.0`,
//! `gst-launch-1.0`, the elements of gst-plugins-base). Where they are missing every test
//! says so and proves nothing.

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ultar_audio_stream::{Class, Direction, Hello, Status, HELLO_LEN};

/// A folder of this test run.
fn folder() -> &'static Path {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let folder = std::env::temp_dir().join(format!("ultar-sound-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    })
}

fn words(program: &str, args: &[&str]) -> Option<Vec<String>> {
    let out = Command::new(program).args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    out.status
        .success()
        .then(|| text.split_whitespace().map(String::from).collect())
}

/// The folder with the built plug-in; `None` where GStreamer cannot be built against or run.
fn plugin() -> Option<&'static Path> {
    static BUILT: OnceLock<Option<PathBuf>> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            let flags = words("pkg-config", &["--cflags", "--libs", "gstreamer-base-1.0"])?;
            words("gst-launch-1.0", &["--version"])?;
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../system/hal/ultar-hal-wpe/gst/ultaraudiosink.c");
            let into = folder().join("plugin");
            std::fs::create_dir_all(&into).ok()?;
            let built = Command::new("cc")
                .args([
                    "-Wall", "-Wextra", "-Werror", "-O2", "-shared", "-fPIC", "-o",
                ])
                .arg(into.join("libgstultaraudio.so"))
                .arg(source)
                .args(flags)
                .status()
                .ok()?;
            assert!(built.success(), "the sink does not build");
            Some(into)
        })
        .as_deref()
        .or_else(|| {
            eprintln!("sound: no GStreamer to build against and run here – nothing is tested");
            None
        })
}

/// What the stand-in for the sound server does with a stream.
#[derive(Clone, Copy, PartialEq)]
enum Manner {
    /// Says yes and reads everything.
    Plays,
    /// Says yes and never reads.
    Busy,
    /// Says no.
    Denies,
}

/// What it heard until the streams ended.
#[derive(Default)]
struct Heard {
    hellos: Vec<Option<Hello>>,
    sound: Vec<u8>,
}

struct Server {
    socket: PathBuf,
    heard: JoinHandle<Heard>,
}

/// One stream after the other, until `streams` have ended or nobody has come for ten seconds.
fn serve(name: &str, manner: Manner, streams: usize) -> Server {
    let socket = folder().join(name);
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let heard = std::thread::spawn(move || {
        let mut heard = Heard::default();
        let patience = Instant::now() + Duration::from_secs(10);
        while heard.hellos.len() < streams && Instant::now() < patience {
            let Ok((mut stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };
            stream.set_nonblocking(false).unwrap();
            let mut hello = [0u8; HELLO_LEN];
            stream.read_exact(&mut hello).unwrap();
            heard.hellos.push(Hello::decode(&hello));
            let status = match manner {
                Manner::Denies => Status::Denied,
                _ => Status::Ok,
            };
            stream.write_all(&status.encode()).unwrap();
            if manner == Manner::Busy {
                // holds the stream open without reading until the player has gone
                std::thread::sleep(Duration::from_secs(4));
            }
            stream.read_to_end(&mut heard.sound).unwrap();
        }
        heard
    });
    Server { socket, heard }
}

/// The environment of GStreamer's tools with the plug-in.
fn with_plugin(program: &str, plugin: &Path) -> Command {
    let mut tool = Command::new(program);
    tool.env("GST_PLUGIN_PATH", plugin)
        .env("GST_REGISTRY", folder().join("registry.bin"))
        .env_remove("ULTAR_AUDIO_SOCKET")
        .stdin(Stdio::null());
    tool
}

/// Plays `pipeline` with the plug-in; how long it took. The environment names the socket only
/// when `socket` is given. A player that does not end within half a minute is ended.
fn play(plugin: &Path, pipeline: &str, socket: Option<&Path>) -> Duration {
    let mut player = with_plugin("gst-launch-1.0", plugin);
    player.arg("-q").args(pipeline.split_whitespace());
    player.stdout(Stdio::null());
    if let Some(socket) = socket {
        player.env("ULTAR_AUDIO_SOCKET", socket);
    }
    let begun = Instant::now();
    let mut player = player.spawn().unwrap();
    let status = loop {
        if let Some(status) = player.try_wait().unwrap() {
            break status;
        }
        if begun.elapsed() > Duration::from_secs(30) {
            player.kill().unwrap();
            panic!("{pipeline}: does not end");
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(status.success(), "{pipeline}: {status}");
    begun.elapsed()
}

/// The rank of an element as the registry has it; `None` when there is no such element.
fn rank(plugin: &Path, element: &str) -> Option<u32> {
    let out = with_plugin("gst-inspect-1.0", plugin)
        .arg(element)
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let line = text.lines().find(|l| l.trim_start().starts_with("Rank"))?;
    line.rsplit_once('(')?.1.trim_end_matches(')').parse().ok()
}

/// A tone of `tenths` tenths of a second, as a page would hand it over: 44.1 kHz, one channel.
fn tone(tenths: u32) -> String {
    format!(
        "audiotestsrc num-buffers={} samplesperbuffer=441 ! audio/x-raw,rate=44100,channels=1 \
         ! audioconvert ! audioresample",
        tenths * 10
    )
}

#[test]
fn a_second_of_sound_arrives_as_a_stream_of_the_sound_server() {
    let Some(plugin) = plugin() else { return };
    let server = serve("plays.sock", Manner::Plays, 1);
    let pipeline = format!(
        "{} ! ultaraudiosink socket={}",
        tone(10),
        server.socket.display()
    );
    let took = play(plugin, &pipeline, None);
    let heard = server.heard.join().unwrap();
    // the hello the sound server expects of a page: media, playing, 48 kHz, stereo
    let wanted = Hello::new(Class::Media, Direction::Play, 48_000, 2);
    assert_eq!(heard.hellos, [Some(wanted)]);
    // a second of it, in whole frames, at the pace of the clock
    assert_eq!(heard.sound.len() % 4, 0);
    assert!(
        (186_000..=193_000).contains(&heard.sound.len()),
        "{} bytes",
        heard.sound.len()
    );
    assert!(took >= Duration::from_millis(900), "{took:?}");
    // the one channel of the tone on both sides, and it is a tone
    let frames = heard.sound.chunks_exact(4);
    assert!(frames.clone().all(|f| f[..2] == f[2..]));
    let loud = frames.filter(|f| i16::from_le_bytes([f[0], f[1]]).abs() > 1000);
    assert!(loud.count() > 20_000);
}

#[test]
fn a_page_that_asks_for_any_sink_gets_this_one() {
    let Some(plugin) = plugin() else { return };
    // the element that picks a sink is in gst-plugins-good
    if words("gst-inspect-1.0", &["--exists", "autoaudiosink"]).is_none() {
        eprintln!("sound: no autoaudiosink here – the choice of the sink is not tested");
        return;
    }
    // the choice goes by rank: above the sinks of ALSA (256) and of the sound servers (up to
    // 266 for PulseAudio, 300 for PipeWire), whichever of them a runtime carries
    let own = rank(plugin, "ultaraudiosink").unwrap();
    assert!(own > 300, "rank {own}");
    for other in ["alsasink", "pulsesink", "pipewiresink", "osssink"] {
        if let Some(theirs) = rank(plugin, other) {
            assert!(own > theirs, "{other} has rank {theirs}");
        }
    }
    let server = serve("auto.sock", Manner::Plays, 1);
    let pipeline = format!("{} ! autoaudiosink", tone(3));
    play(plugin, &pipeline, Some(&server.socket));
    let heard = server.heard.join().unwrap();
    assert_eq!(heard.hellos.len(), 1);
    assert!(heard.sound.len() > 40_000, "{} bytes", heard.sound.len());
}

#[test]
fn without_a_sound_server_the_page_plays_on_in_silence() {
    let Some(plugin) = plugin() else { return };
    let nowhere = folder().join("nobody.sock");
    let pipeline = format!("{} ! ultaraudiosink socket={}", tone(10), nowhere.display());
    let took = play(plugin, &pipeline, None);
    assert!(
        took >= Duration::from_millis(900) && took < Duration::from_secs(3),
        "{took:?}"
    );
    // and without a socket named at all
    let took = play(plugin, &format!("{} ! ultaraudiosink", tone(3)), None);
    assert!(took < Duration::from_secs(2), "{took:?}");
}

#[test]
fn a_busy_sound_server_never_holds_the_page_up() {
    let Some(plugin) = plugin() else { return };
    let server = serve("busy.sock", Manner::Busy, 1);
    // three seconds of sound are more than the socket holds: the rest is dropped, not waited for
    let pipeline = format!(
        "{} ! ultaraudiosink socket={}",
        tone(30),
        server.socket.display()
    );
    let took = play(plugin, &pipeline, None);
    assert!(took < Duration::from_millis(3900), "{took:?}");
    let heard = server.heard.join().unwrap();
    assert!(
        heard.sound.len() < 3 * 192_000,
        "{} bytes",
        heard.sound.len()
    );
    // what did get through is the beginning of the tone, frame by frame: left is right
    let frames = heard.sound.chunks_exact(4);
    assert!(frames.clone().all(|f| f[..2] == f[2..]));
}

#[test]
fn a_refused_stream_is_silence_and_is_asked_for_again_a_second_later() {
    let Some(plugin) = plugin() else { return };
    let server = serve("denies.sock", Manner::Denies, 2);
    let pipeline = format!(
        "{} ! ultaraudiosink socket={}",
        tone(15),
        server.socket.display()
    );
    let took = play(plugin, &pipeline, None);
    assert!(took < Duration::from_secs(3), "{took:?}");
    let heard = server.heard.join().unwrap();
    // asked at the start and once more after a second, not for every buffer
    assert_eq!(heard.hellos.len(), 2);
    assert!(heard.sound.is_empty());
}
