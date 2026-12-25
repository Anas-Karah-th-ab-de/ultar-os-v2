//! The brightness of the monitor behind a frame buffer (Ultar kernel, DDC/CI; OFFEN-PLAN 4.15):
//!
//! ```text
//! helligkeit [/dev/fbN]            says it in permille
//! helligkeit [/dev/fbN] pruefen    changes it, asks the monitor what it made of it, puts it back
//! ```
//!
//! Last line: `HELLIGKEIT: ALLES OK`, `HELLIGKEIT: KEINE` (this monitor has no such control: exit 2)
//! or `HELLIGKEIT: FEHLER (<step>)`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use ultar_hal::{Display, DisplayId, HalError, Level};
use ultar_hal_gfx::fbdev::FbDev;

const ID: DisplayId = DisplayId(0);
/// A monitor answers within about a tenth of a second; some need a few tries.
const PATIENCE: Duration = Duration::from_secs(4);

/// Asks until `wanted` says yes to the answer; the last answer.
fn ask(fb: &FbDev, wanted: impl Fn(u16) -> bool) -> Result<u16, HalError> {
    let start = Instant::now();
    loop {
        let now = fb.brightness(ID).map(Level::permille);
        if now.as_ref().is_ok_and(|v| wanted(*v)) || start.elapsed() > PATIENCE {
            return now;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Sets it and gives the monitor time to say what it made of it.
fn set(fb: &FbDev, permille: u16) -> Result<u16, HalError> {
    let level = Level::from_permille(permille).unwrap_or(Level::MAX);
    fb.set_brightness(ID, level)?;
    // the answer that comes at once is the wish itself; the monitor's own follows
    std::thread::sleep(Duration::from_millis(500));
    ask(fb, |v| v.abs_diff(permille) <= 20)
}

fn check(fb: &FbDev) -> Result<(), String> {
    let step = |what: &str| {
        let what = what.to_owned();
        move |e: HalError| format!("{what}: {e:?}")
    };
    let before = ask(fb, |_| true).map_err(step("ask"))?;
    println!("vorher {before}");
    for permille in [if before > 500 { 250 } else { 750 }, before] {
        let is = set(fb, permille).map_err(step("set"))?;
        println!("gesetzt {permille}, der Bildschirm sagt {is}");
        if is.abs_diff(permille) > 20 {
            return Err(format!("{permille} set, {is} there"));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let path = match args.first().filter(|a| a.starts_with('/')) {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from("/dev/fb0"),
    };
    args.retain(|a| !a.starts_with('/'));
    let fb = match FbDev::open(Some(&path)) {
        Ok(fb) => fb,
        Err(e) => {
            println!("HELLIGKEIT: FEHLER ({}: {e:?})", path.display());
            return ExitCode::FAILURE;
        }
    };
    match ask(&fb, |_| true) {
        Ok(v) => println!("helligkeit {v}"),
        Err(HalError::NotSupported) => {
            println!("HELLIGKEIT: KEINE");
            return ExitCode::from(2);
        }
        Err(e) => {
            println!("HELLIGKEIT: FEHLER ({e:?})");
            return ExitCode::FAILURE;
        }
    }
    if args.first().is_none_or(|a| a != "pruefen") {
        return ExitCode::SUCCESS;
    }
    match check(&fb) {
        Ok(()) => {
            println!("HELLIGKEIT: ALLES OK");
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("HELLIGKEIT: FEHLER ({e})");
            ExitCode::FAILURE
        }
    }
}
