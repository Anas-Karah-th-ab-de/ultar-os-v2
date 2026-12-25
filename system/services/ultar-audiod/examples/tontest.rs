//! The audio service on a real machine, asked as the shell asks it: lists the outputs, uses each
//! one in turn and sets volume and mute on it, reading `audio.state` back after every change.
//! Last line: `TON: ALLES OK` or `TON: FEHLER <what>`.
//! `tontest [SOCKET]` (default: the shell's bus socket; run as root on a developer machine).

use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::audio::{
    AudioOutcome, AudioState, Outputs, SetMute, SetOutput, SetVolume,
};
use ultar_bus::{Client, ClientOptions, TypedSubscription};
use ultar_i18n::{Lang, Translator};

const WAIT: Duration = Duration::from_secs(5);

thread_local! {
    /// The newest state seen (a change that changes nothing publishes none).
    static LAST: std::cell::RefCell<Option<AudioState>> = const { std::cell::RefCell::new(None) };
}

/// The state after a change: the newest one that arrives within a moment, else the one before.
fn state(sub: &TypedSubscription<AudioState>) -> Option<AudioState> {
    let first = LAST.with(|l| l.borrow().is_none());
    let mut wait = if first {
        WAIT
    } else {
        Duration::from_millis(1500)
    };
    while let Ok(s) = sub.recv_timeout(wait) {
        LAST.with(|l| *l.borrow_mut() = Some(s));
        wait = Duration::from_millis(400);
    }
    LAST.with(|l| l.borrow().clone())
}

fn levels(bus: &Client, sub: &TypedSubscription<AudioState>, id: &str) -> Result<(), String> {
    for percent in [30u8, 80] {
        let r = bus
            .call(&SetVolume { percent }, WAIT)
            .map_err(|e| format!("set_volume: {e:?}"))?;
        let s = state(sub).ok_or("no state after set_volume")?;
        println!(
            "  set_volume {percent}: {:?} -> {} %",
            r.outcome, s.volume_percent
        );
        if r.outcome != AudioOutcome::Done || s.volume_percent != percent {
            return Err(format!("volume {percent} on {id}"));
        }
    }
    for on in [true, false] {
        let r = bus
            .call(&SetMute { on }, WAIT)
            .map_err(|e| format!("set_mute: {e:?}"))?;
        let s = state(sub).ok_or("no state after set_mute")?;
        println!("  set_mute {on}: {:?} -> muted={}", r.outcome, s.muted);
        if r.outcome != AudioOutcome::Done || s.muted != on {
            return Err(format!("mute {on} on {id}"));
        }
    }
    Ok(())
}

fn one_output(bus: &Client, sub: &TypedSubscription<AudioState>, id: &str) -> Result<(), String> {
    let r = bus
        .call(&SetOutput { id: id.to_owned() }, WAIT)
        .map_err(|e| format!("set_output {id}: {e:?}"))?;
    let s = state(sub).ok_or(format!("no state after set_output {id}"))?;
    println!("  set_output {id}: {:?} -> {s:?}", r.outcome);
    if r.outcome != AudioOutcome::Done || s.output_id.as_deref() != Some(id) {
        return Err(format!("output {id} not in use"));
    }
    levels(bus, sub, id)
}

fn run(socket: &str) -> Result<usize, String> {
    let bus = Client::connect(Path::new(socket), ClientOptions::named("tontest"))
        .map_err(|e| format!("bus: {e:?}"))?;
    let sub = bus
        .subscribe::<AudioState>()
        .map_err(|e| format!("subscribe: {e:?}"))?;
    let first = state(&sub).ok_or("no audio.state")?;
    println!("state: {first:?}");
    if !first.present {
        return Err("no sound device".into());
    }
    let outputs = bus
        .call(&Outputs {}, WAIT)
        .map_err(|e| format!("outputs: {e:?}"))?
        .outputs;
    let english = Translator::new(Lang::En);
    for o in &outputs {
        let name = o.name.text(&english);
        println!("output {} \"{name}\" active={}", o.id, o.active);
    }
    for o in &outputs {
        one_output(&bus, &sub, &o.id)?;
    }
    if let Some(id) = first.output_id {
        let _ = bus.call(&SetOutput { id }, WAIT);
        let _ = bus.call(
            &SetVolume {
                percent: first.volume_percent,
            },
            WAIT,
        );
    }
    Ok(outputs.len())
}

fn main() {
    let socket = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/run/ultar/bus/desktop.sock".into());
    match run(&socket) {
        Ok(n) => println!("TON: ALLES OK ({n} outputs)"),
        Err(e) => {
            println!("TON: FEHLER {e}");
            std::process::exit(1);
        }
    }
}
