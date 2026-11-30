//! Hardware check of the framebuffer mode switch (Ultar kernel, `FBIOPUT_VSCREENINFO`):
//!
//! ```text
//! fbmode [/dev/fbN]                      list the modes and the running one
//! fbmode [/dev/fbN] <w>x<h>[@<mHz>] …    switch to each mode in turn (2 s each), then back
//! ```
//!
//! Prints one line per step and `FBMODE: OK` or `FBMODE: FEHLER (<step>)` at the end.

use std::path::PathBuf;
use std::time::Duration;
use ultar_hal::{Display, DisplayId, DisplayMode, Size};
use ultar_hal_gfx::fbdev::FbDev;

const ID: DisplayId = DisplayId(0);

fn parse(word: &str) -> Option<DisplayMode> {
    let (size, rate) = word.split_once('@').unwrap_or((word, "0"));
    let (w, h) = size.split_once('x')?;
    Some(DisplayMode {
        size: Size::new(w.parse().ok()?, h.parse().ok()?),
        refresh_millihertz: rate.parse().ok()?,
    })
}

fn show(m: DisplayMode) -> String {
    format!(
        "{}x{}@{}",
        m.size.width, m.size.height, m.refresh_millihertz
    )
}

/// The kernel's register line of the active pipes (Ultar kernel, Intel display), if any.
fn pipes() -> Option<String> {
    let t = std::fs::read_to_string("/proc/ultar/anzeige").ok()?;
    t.lines()
        .find_map(|l| l.strip_prefix("intel-display-pipes="))
        .map(str::to_owned)
}

/// The frame counter of the first pipe in a register line.
fn frames(line: &str) -> Option<u64> {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix("frm="))?
        .parse()
        .ok()
}

/// Prints the pipe registers and the frames counted over one second (the real refresh rate).
fn measure() {
    let a = pipes();
    std::thread::sleep(Duration::from_secs(1));
    let b = pipes();
    if let (Some(a), Some(b)) = (a, b) {
        let n = frames(&b).zip(frames(&a)).map(|(b, a)| b.wrapping_sub(a));
        println!("  pipes: {b}");
        println!("  frames in 1 s: {n:?}");
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let path = if args.first().is_some_and(|a| a.starts_with('/')) {
        Some(PathBuf::from(args.remove(0)))
    } else {
        None
    };
    let fb = match FbDev::open(path.as_deref()) {
        Ok(f) => f,
        Err(e) => return println!("FBMODE: FEHLER (open: {e:?})"),
    };
    let modes = fb.modes(ID).unwrap_or_default();
    let list: Vec<String> = modes.iter().map(|m| show(*m)).collect();
    println!("modes: {}", list.join(" "));
    let Ok(start) = fb.current_mode(ID) else {
        return println!("FBMODE: FEHLER (current mode)");
    };
    println!("running: {}", show(start));
    measure();
    let mut failed = Vec::new();
    for want in args.iter().filter_map(|a| parse(a)) {
        let r = fb.set_mode(ID, want);
        let now = fb.current_mode(ID).map(show).unwrap_or_default();
        println!("set {} -> {r:?}, running {now}", show(want));
        measure();
        let ok = r.is_ok() && (want.refresh_millihertz == 0 || now == show(want));
        if !ok {
            failed.push(show(want));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    if !args.is_empty() {
        let r = fb.set_mode(ID, start);
        println!("back {} -> {r:?}", show(start));
        if r.is_err() {
            failed.push(String::from("back"));
        }
    }
    if failed.is_empty() {
        println!("FBMODE: OK");
    } else {
        println!("FBMODE: FEHLER ({})", failed.join(", "));
    }
}
