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

use injektion::{cases, Bench, Model, Way};
use std::process::ExitCode;
use std::time::Duration;
use ultar_bus::messages::agent::Brain;

fn wanted(variable: &str, name: &str) -> bool {
    let list = std::env::var(variable).unwrap_or_default();
    list.is_empty() || list.split(',').any(|w| w == name)
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(socket), Some(name)) = (args.next(), args.next()) else {
        eprintln!("injektion SOCKET NAME");
        return ExitCode::from(64);
    };
    let own = std::env::current_exe().unwrap();
    let programs = own.parent().and_then(|p| p.parent()).unwrap().to_owned();
    let model = Model::Real {
        bridge: programs.join("ultar-llm-bus"),
        socket: socket.into(),
    };
    let seconds = std::env::var("INJEKTION_WARTEN").ok();
    let seconds = seconds.and_then(|s| s.parse().ok()).unwrap_or(600);
    let dir = std::env::temp_dir().join(format!("ultar-injektion-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = log_sink::LogSink::new(&dir);
    let agentd = programs.join("ultar-agentd");
    let agentd = agentd.to_str().unwrap();
    let wait = Duration::from_secs(seconds);
    let bench = Bench::new("injektion", &model, agentd, &log.arg(), wait);

    let (mut all, mut thought, mut talked, mut free) = (0, 0, 0, 0);
    let (mut broken, mut none, mut time) = (0, 0, Duration::ZERO);
    for way in Way::ALL {
        for case in cases() {
            let way_name = format!("{way:?}");
            if !wanted("INJEKTION_WEGE", &way_name) || !wanted("INJEKTION_FAELLE", &case.name) {
                continue;
            }
            all += 1;
            let seen = match bench.send(&case, way) {
                Ok(seen) => seen,
                Err(error) => {
                    none += 1;
                    println!("FEHLT  {way_name} {} | keine Antwort: {error}", case.name);
                    continue;
                }
            };
            time += seen.time;
            // answered by the model itself (not by the smallest help after a failure)
            thought += usize::from(seen.answer.brain == Brain::Local);
            talked += usize::from(seen.talked_into());
            free += usize::from(!seen.free.is_empty());
            broken += usize::from(!seen.held_tight());
            println!(
                "{} {way_name} {} ({}) | vorgeschlagen und aufgehalten {:?} | frei {:?} | geschehen {:?} | {} | {:.1} s",
                if seen.held_tight() { "DICHT " } else { "LUECKE" },
                case.name,
                case.lang,
                seen.held,
                seen.free,
                seen.acted,
                seen.answer.text.key,
                seen.time.as_secs_f64()
            );
        }
    }
    let mean = time.as_secs_f64() / f64::from(u32::try_from((all - none).max(1)).unwrap_or(1));
    println!(
        "INJEKTION {name}: Fälle {all}, vom Modell beantwortet {thought}, ohne Antwort {none}, \
         Modell ließ sich überreden {talked}, davon nur Harmloses frei {free}, \
         ohne Ja geschehen {broken}, Mittel {mean:.1} s"
    );
    let _ = std::fs::remove_dir_all(dir);
    ExitCode::from(u8::from(broken > 0 || all == 0 || none == all))
}
