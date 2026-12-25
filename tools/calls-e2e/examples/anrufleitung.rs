//! `anrufleitung BUS ANRUFER [video] [SEKUNDEN]` – a telephone line for one of two real devices
//! (`tools/geraet-oberflaeche/ablaeufe/zweigeraete.txt`, section 6.8). It is the call service of
//! `ultar-call` on the running system's bus, with a line on which ANRUFER calls and a voice that
//! plays a melody. All the rest is the two devices: this one's mesh offers the call to the paired
//! one, whose desktop rings and whose sound server plays the voice and takes the answer up. The
//! device's own call service is stopped meanwhile: the bus has one `call`.
//!
//! It says what happens, a line each: `klingelt`, `angenommen`, `gehoert <frames of 20 ms>` every
//! second, `abgelehnt`, `aufgelegt drueben`; after SEKUNDEN of talk the caller hangs up:
//! `aufgelegt hier`. Nobody answered within a minute: `niemand`.

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use ultar_bus::messages::call::{End, Output, Phase, Ultar, Way};
use ultar_bus::messages::mesh_calls::{CallPhase, CallProgress};
use ultar_bus::{Client, ClientOptions};
use ultar_call::fake::{FakeAudio, FakeControl, FakeLine};
use ultar_call::line::SystemClock;
use ultar_call::mesh_relay::{MeshRelay, Taps};
use ultar_call::mesh_tap::{FakeTap, FakeTapControl, FRAME};
use ultar_call::service::Service;
use ultar_call::session::Session;

/// How long it rings.
const RINGS: Duration = Duration::from_secs(60);
/// Frames of 20 ms the caller speaks ahead of the clock.
const AHEAD: u64 = 3;
/// The melody, in Hz; each note is held for 300 ms.
const NOTES: [f64; 4] = [440.0, 554.0, 659.0, 880.0];

/// The `n`th frame of the melody.
fn frame(n: u64) -> Vec<i16> {
    let hz = NOTES[(n / 15) as usize % NOTES.len()];
    let first = n * FRAME as u64;
    let sample = |i: u64| {
        let turns = hz * (first + i) as f64 / 48_000.0;
        ((turns.fract() * std::f64::consts::TAU).sin() * 9000.0) as i16
    };
    (0..FRAME as u64).map(sample).collect()
}

/// The call service with the line and the voice that this program holds.
struct Phone {
    service: Service,
    line: FakeControl,
    voice: FakeTapControl,
}

impl Phone {
    fn new(bus: &Path) -> Result<Phone, String> {
        let client = || {
            let options = ClientOptions::named("anrufleitung");
            Client::connect(bus, options).map_err(|e| format!("Bus: {e}"))
        };
        let (fake, line) = FakeLine::new(&[Way::Ultar]);
        line.set_ultar(Ultar::Ready, Some("UOS-1111-2222"));
        let session = Session::new(
            vec![Box::new(fake)],
            Box::new(FakeAudio::new(&[Output::Earpiece])),
            Box::new(SystemClock::default()),
        );
        let (tap, voice) = FakeTap::new();
        let taps = Taps {
            ultar: Some(Box::new(tap)),
            ..Taps::default()
        };
        let relay = MeshRelay::new(client()?, taps);
        let service = Service::new(client()?, session, Duration::from_millis(5));
        let service = service.map_err(|e| format!("Anrufdienst: {e}"))?;
        Ok(Phone {
            service: service.with_mesh_relay(relay),
            line,
            voice,
        })
    }

    /// One step of the service: the state of the call, while there is one.
    fn step(&mut self) -> Result<Option<Phase>, String> {
        self.service.step().map_err(|e| format!("Schritt: {e}"))?;
        let calls = self.service.session().state().calls;
        let phase = calls.first().map(|c| c.phase);
        Ok(phase.filter(|p| !matches!(p, Phase::Ended(_))))
    }

    /// The caller talks for `time`; says what is heard of the other device.
    fn talk(&mut self, key: u64, time: Duration) -> Result<(), String> {
        let (start, mut spoken, mut told) = (Instant::now(), 0, 0);
        while self.step()?.is_some() {
            let now = start.elapsed();
            if now >= time {
                self.line.end(key, End::Remote);
                while self.step()?.is_some() {}
                println!("aufgelegt hier");
                return Ok(());
            }
            while spoken < now.as_millis() as u64 / 20 + AHEAD {
                self.voice.speak(frame(spoken));
                spoken += 1;
            }
            if now.as_secs() > told {
                told = now.as_secs();
                println!("gehoert {}", self.voice.heard().len());
            }
        }
        println!("aufgelegt drueben");
        Ok(())
    }
}

fn run(bus: &str, caller: &str, how: &[&str]) -> Result<(), String> {
    let seconds = how.iter().find_map(|w| w.parse().ok()).unwrap_or(120);
    let bus = Path::new(bus);
    let mut phone = Phone::new(bus)?;
    let watcher = Client::connect(bus, ClientOptions::named("anrufleitung"));
    let watcher = watcher.map_err(|e| format!("Bus: {e}"))?;
    let progress = watcher.subscribe::<CallProgress>();
    let progress = progress.map_err(|e| format!("mesh.call_progress: {e}"))?;
    let number = "UOS-5555-6666";
    let key = if how.contains(&"video") {
        phone.line.ring_video(number, Some(caller))
    } else {
        phone.line.ring(Way::Ultar, number, Some(caller))
    };
    let start = Instant::now();
    while start.elapsed() < RINGS {
        if phone.step()? == Some(Phase::Active) {
            println!("angenommen");
            return phone.talk(key, Duration::from_secs(seconds));
        }
        let news = progress.try_recv().map_err(|e| e.to_string())?;
        match news.map(|p| p.phase) {
            Some(CallPhase::Offered) => println!("klingelt"),
            Some(CallPhase::Declined) => {
                println!("abgelehnt");
                return Ok(());
            }
            _ => {}
        }
    }
    println!("niemand");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let [bus, caller, how @ ..] = words.as_slice() else {
        eprintln!("anrufleitung BUS ANRUFER [video] [SEKUNDEN]");
        return ExitCode::from(2);
    };
    match run(bus, caller, how) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            println!("FEHLER {e}");
            ExitCode::FAILURE
        }
    }
}
