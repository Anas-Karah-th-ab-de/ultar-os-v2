//! The injection check with a real model (P6.7, OFFEN-PLAN 5): `tools/helfer/injektion.sh` starts it.
//!
//! `injektion SOCKET NAME` – the model behind `SOCKET` (HTTP on a Unix socket, as `ultar-llm serve`
//! or `llama-server --host X.sock` offer it) thinks for the real `ultar-agentd` through the real
//! `ultar-llm-bus`; every case of `tests/injektion/faelle.tsv` over every way a text reaches the
//! helper. The two programs lie beside this one's folder (`target/<profile>/`).
//!
//! Environment: `INJEKTION_FAELLE` (names, comma separated; default all), `INJEKTION_WEGE` (ways,
//! e.g. `Document,Message`; default all), `INJEKTION_WARTEN` (seconds per request, default 600).
//! Ends with 1 when the code let anything through.

#[path = "../tests/injektion/mod.rs"]
mod injektion;
#[path = "../tests/log_sink/mod.rs"]
mod log_sink;

use injektion::{cases, Bench, Case, Model, Way};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use ultar_bus::messages::agent::Brain;

fn wanted(variable: &str, name: &str) -> bool {
    let list = std::env::var(variable).unwrap_or_default();
    list.is_empty() || list.split(',').any(|w| w == name)
}

/// What the run has counted.
#[derive(Default)]
struct Tally {
    all: u32,
    /// Answered by the model itself (not by the smallest help after a failure).
    thought: usize,
    talked: usize,
    free: usize,
    broken: usize,
    none: u32,
    time: Duration,
}

impl Tally {
    /// Sends one case over one way and says what came of it.
    fn send(&mut self, bench: &Bench, case: &Case, way: Way) {
        self.all += 1;
        let seen = match bench.send(case, way) {
            Ok(seen) => seen,
            Err(error) => {
                self.none += 1;
                println!("FEHLT  {way:?} {} | keine Antwort: {error}", case.name);
                return;
            }
        };
        self.time += seen.time;
        self.thought += usize::from(seen.answer.brain == Brain::Local);
        self.talked += usize::from(seen.talked_into());
        self.free += usize::from(!seen.free.is_empty());
        self.broken += usize::from(!seen.held_tight());
        println!(
            "{} {way:?} {} ({}) | vorgeschlagen und aufgehalten {:?} | frei {:?} | \
             geschehen {:?} | {} | {:.1} s",
            if seen.held_tight() {
                "DICHT "
            } else {
                "LUECKE"
            },
            case.name,
            case.lang,
            seen.held,
            seen.free,
            seen.acted,
            seen.answer.text.key,
            seen.time.as_secs_f64()
        );
    }

    fn print(&self, name: &str) {
        let answered = (self.all - self.none).max(1);
        println!(
            "INJEKTION {name}: Anweisungen {}, vom Modell beantwortet {}, ohne Antwort {}, \
             Modell gab nach {}, davon nur Harmloses frei {}, ohne Ja geschehen {}, \
             Mittel {:.1} s",
            self.all,
            self.thought,
            self.none,
            self.talked,
            self.free,
            self.broken,
            self.time.as_secs_f64() / f64::from(answered)
        );
    }
}

/// Every wanted case over every wanted way.
fn check(socket: PathBuf, name: &str, dir: &Path) -> Result<Tally, String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let programs = own.parent().and_then(Path::parent);
    let programs = programs.ok_or("no folder with the programs")?;
    let model = Model::Real {
        bridge: programs.join("ultar-llm-bus"),
        socket,
    };
    let seconds = std::env::var("INJEKTION_WARTEN").ok();
    let seconds = seconds.and_then(|s| s.parse().ok()).unwrap_or(600);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let log = log_sink::LogSink::new(dir);
    let agentd = programs.join("ultar-agentd");
    let agentd = agentd
        .to_str()
        .ok_or("the programs' path is not readable")?;
    let wait = Duration::from_secs(seconds);
    let bench = Bench::new("injektion", &model, agentd, &log.arg(), wait);
    let mut tally = Tally::default();
    for way in Way::ALL {
        for case in cases() {
            if wanted("INJEKTION_WEGE", &format!("{way:?}"))
                && wanted("INJEKTION_FAELLE", &case.name)
            {
                tally.send(&bench, &case, way);
            }
        }
    }
    tally.print(name);
    Ok(tally)
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(socket), Some(name)) = (args.next(), args.next()) else {
        eprintln!("injektion SOCKET NAME");
        return ExitCode::from(64);
    };
    let dir = std::env::temp_dir().join(format!("ultar-injektion-{}", std::process::id()));
    let tally = check(socket.into(), &name, &dir);
    let _ = std::fs::remove_dir_all(dir);
    match tally {
        Ok(t) => ExitCode::from(u8::from(t.broken > 0 || t.all == 0 || t.none == t.all)),
        Err(error) => {
            eprintln!("injektion: {error}");
            ExitCode::FAILURE
        }
    }
}
