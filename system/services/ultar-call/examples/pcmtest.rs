//! Test of the sound card's running streams on the Ultar kernel (`/dev/ultar/pcm`, right `sound`):
//! plays 2 s of a 440 Hz tone through the output ring at the pace of the card and records at the
//! same time. Before that the two directions by themselves: a descriptor that only plays runs no
//! microphone. Verdict line: `PCM: ALLES OK` (output taken at the card's pace, input delivered, and
//! the node says where the sound is: `PCM_POSITION`).
//! `pcmtest [NODE] [--output-only] [--mono]` (`--output-only`: a machine whose card records
//! nothing; `--sekunden=N`: plays that long instead of 2 s; `--neustart`: the card stands still and is started again
//! meanwhile, it plays fewer frames, but its places never go back; `--mono`: switches `/dev/ultar/pcm-mono` on, plays the tone on the left channel only
//! – the card must play it on both – and switches it off again; `--weg`: before the tone the letters of
//! `/dev/ultar/pcm-weg`, the switch between the speakers and the socket, right ones and wrong ones).
//! `pcmtest NODE --nur-aufnehmen`: records alone and says how loud it was. Verdict line: `MIKROFON: ALLES OK`,
//! or `MIKROFON: STUMM` (frames came, all of them zero; a microphone that works hears its own noise).

use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};
use ultar_hal_linux::sound::node::{self, Position};

/// Most the node may hold: 200 ms a writer may be ahead, 50 ms of silence in front of the first
/// sound, 48 ms of packets on their way to a USB card, and what this program lags (frames).
const HOLDS_MOST: u64 = 9600 + 2400 + 2304 + 960;

/// What a node without a microphone (a display) answers to someone who wants to record.
const ENODEV: i32 = 19;

/// What the node said about its places while the tone played.
#[derive(Default)]
struct Places {
    first: Option<(Instant, Position)>,
    last: Option<(Instant, Position)>,
    asked: u32,
    silent: u32,
    /// Longest queue in front of the speaker, and the least and most of `played - recorded`.
    longest: u64,
    apart: Option<(i64, i64)>,
    wrong: Option<String>,
}

impl Places {
    /// One look; `(sent, got)`: frames this program wrote and read so far.
    fn look(&mut self, f: &std::fs::File, sent: u64, got: u64) {
        let Ok(p) = node::position(f) else {
            self.silent += 1;
            return;
        };
        let now = Instant::now();
        self.asked += 1;
        self.longest = self.longest.max(p.written.saturating_sub(p.played));
        if let Some((_, before)) = self.last {
            if p.written < before.written || p.played < before.played || p.read < before.read {
                self.wrong = Some(format!("the places went back: {before:?} -> {p:?}"));
            }
        }
        if p.written < sent || p.read < got || p.recorded < p.read {
            self.wrong = Some(format!("{p:?} with {sent} written and {got} read"));
        }
        if self
            .first
            .is_some_and(|(at, _)| at.elapsed() > Duration::from_millis(500))
        {
            let apart = p.played as i64 - p.recorded as i64;
            let (lo, hi) = self.apart.unwrap_or((apart, apart));
            self.apart = Some((lo.min(apart), hi.max(apart)));
        }
        self.first.get_or_insert((now, p));
        self.last = Some((now, p));
    }

    /// Says what was seen; `false`: the places are not those of a running card.
    fn verdict(&self, output_only: bool, restarted: bool) -> bool {
        let (Some((t0, a)), Some((t1, b))) = (self.first, self.last) else {
            println!("PCM: FEHLER the node never said where it is");
            return false;
        };
        let rate = (b.played - a.played) as f64 / (t1 - t0).as_secs_f64().max(0.001);
        let (lo, hi) = self.apart.unwrap_or_default();
        println!(
            "PCM: places: played {rate:.0} frames/s, queue at most {} ms, played - recorded {lo}..{hi}, {} looks, {} unanswered",
            self.longest / 48,
            self.asked,
            self.silent
        );
        if let Some(w) = &self.wrong {
            println!("PCM: FEHLER {w}");
        }
        // (a card that records nothing leaves the difference to the output alone)
        let together = output_only || hi - lo <= 1_440;
        let least = if restarted { 25_000.0 } else { 40_000.0 };
        self.wrong.is_none()
            && (least..56_000.0).contains(&rate)
            && (240..=HOLDS_MOST).contains(&self.longest)
            && together
            && self.silent * 4 <= self.asked
    }
}

/// The node of the built-in card.
fn first_node() -> String {
    let node = ultar_hal_system::seat_nodes::pcm_node(std::path::Path::new("/"));
    node.to_string_lossy().into_owned()
}

fn stop(what: &str) -> ! {
    println!("PCM: FEHLER {what}");
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |word: &str| args.iter().any(|a| a == word);
    let (output_only, mono) = (has("--output-only"), has("--mono"));
    let seconds = args
        .iter()
        .find_map(|a| a.strip_prefix("--sekunden="))
        .and_then(|n| n.parse().ok())
        .unwrap_or(2);
    let node = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_else(first_node);
    if has("--nur-aufnehmen") {
        std::process::exit(i32::from(!record_only(&node, seconds)));
    }
    directions(&node, output_only).unwrap_or_else(|what| stop(&what));
    let mut f = open_streams(&node);
    ends_switch(has("--weg")).unwrap_or_else(|what| stop(&what));
    if mono {
        mono_switch(b"1");
    }
    let tone = tone(mono);
    let (mut written, mut recorded) = (0usize, 0usize);
    let start = Instant::now();
    let mut places = Places::default();
    let mut buf = vec![0u8; 16384];
    while start.elapsed() < Duration::from_secs(seconds) {
        let at = written % tone.len();
        let end = (at + 7680).min(tone.len());
        if let Ok(n) = f.write(&tone[at..end]) {
            written += n;
        }
        if let Ok(n) = f.read(&mut buf) {
            recorded += n;
        }
        places.look(&f, written as u64 / 4, recorded as u64 / 4);
        std::thread::sleep(Duration::from_millis(10));
    }
    if mono {
        mono_switch(b"0");
    }
    let secs = start.elapsed().as_secs_f64();
    let rate = written as f64 / secs / 4.0;
    println!(
        "PCM: written {written} bytes ({rate:.0} frames/s), recorded {recorded} bytes in {secs:.2} s"
    );
    // the card takes 48000 frames/s; the ring lets a writer run 200 ms ahead
    let paced = (40_000.0..56_000.0).contains(&rate);
    let heard = output_only || recorded >= 48_000 * 4;
    let placed = places.verdict(output_only, has("--neustart"));
    if paced && heard && placed {
        println!("PCM: ALLES OK");
    } else {
        println!("PCM: FEHLER paced={paced} recorded={heard} places={placed}");
        std::process::exit(1);
    }
}

/// Records `seconds` from `node`, opened for reading alone; whether a microphone was heard.
fn record_only(node: &str, seconds: u64) -> bool {
    let mut how = std::fs::OpenOptions::new();
    let mut f = match how.read(true).custom_flags(0o4000).open(node) {
        Ok(f) => f,
        Err(e) => {
            println!("MIKROFON: FEHLER open {node}: {e}");
            return false;
        }
    };
    let (start, mut buf) = (Instant::now(), vec![0u8; 16384]);
    let (mut samples, mut peak, mut power) = (0u64, 0i32, 0f64);
    while start.elapsed() < Duration::from_secs(seconds) {
        let Ok(n) = f.read(&mut buf) else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        for s in buf[..n].chunks_exact(2) {
            let v = i32::from(i16::from_le_bytes([s[0], s[1]]));
            peak = peak.max(v.abs());
            power += f64::from(v * v);
        }
        samples += n as u64 / 2;
    }
    let mean = (power / samples.max(1) as f64).sqrt();
    let frames = samples / 2;
    println!("MIKROFON: {frames} frames in {seconds} s, peak {peak}, mean {mean:.1}");
    // (the first of them come once the card runs)
    let enough = frames >= seconds * 38_400;
    let word = match (enough, peak > 0) {
        (true, true) => "ALLES OK",
        (true, false) => "STUMM",
        (false, _) => "FEHLER too few frames",
    };
    println!("MIKROFON: {word}");
    enough && peak > 0
}

/// The directions are apart: a descriptor that only plays runs no microphone, one that only records
/// may be there beside it, and the microphone is off again when that one is closed.
fn directions(node: &str, output_only: bool) -> Result<(), String> {
    let open = |read: bool, write: bool| {
        let mut how = std::fs::OpenOptions::new();
        how.read(read).write(write).custom_flags(0o4000).open(node)
    };
    let bad = |r: std::io::Result<usize>| r.err().and_then(|e| e.raw_os_error()) == Some(9);
    let mut play = open(false, true).map_err(|e| format!("open {node} to play: {e}"))?;
    if open(false, true).is_ok() {
        return Err("two descriptors play".into());
    }
    if !bad(play.read(&mut [0; 64])) {
        return Err("a descriptor that only plays can be read".into());
    }
    if records(&play) {
        return Err("the microphone runs although nobody records".into());
    }
    let mut mic = match open(true, false) {
        Err(e) if output_only && e.raw_os_error() == Some(ENODEV) => {
            println!("PCM: a display, it plays only");
            return Ok(());
        }
        opened => opened.map_err(|e| format!("open {node} to record beside it: {e}"))?,
    };
    if !bad(mic.write(&[0; 64])) {
        return Err("a descriptor that only records can be written".into());
    }
    if !output_only && !records(&mic) {
        return Err("the microphone does not record".into());
    }
    drop(mic);
    if records(&play) {
        return Err("the microphone runs on after it was closed".into());
    }
    println!("PCM: directions apart, the microphone runs only while it is open");
    Ok(())
}

/// Whether the microphone of the card moves within a quarter of a second.
fn records(f: &std::fs::File) -> bool {
    let recorded = || {
        // (a driver process says where its card is after its next turn)
        (0..50).find_map(|_| {
            let place = node::position(f).ok();
            if place.is_none() {
                std::thread::sleep(Duration::from_millis(20));
            }
            place.map(|p| p.recorded)
        })
    };
    let before = recorded();
    std::thread::sleep(Duration::from_millis(250));
    recorded()
        .zip(before)
        .is_some_and(|(now, before)| now > before + 4_800)
}

/// Opens the streams without blocking; a second open must be refused (one opener). A display has only the one to play.
fn open_streams(node: &str) -> std::fs::File {
    let open = |read: bool| {
        let mut how = std::fs::OpenOptions::new();
        how.read(read).write(true).custom_flags(0o4000).open(node)
    };
    let (records, f) = match open(true) {
        Err(e) if e.raw_os_error() == Some(ENODEV) => (false, open(false)),
        f => (true, f),
    };
    let f = f.unwrap_or_else(|e| stop(&format!("open {node}: {e}")));
    let mut again = std::fs::OpenOptions::new();
    if again.read(records).write(!records).open(node).is_ok() {
        stop("a second open was allowed");
    }
    f
}

/// Writes `byte` to the kernel's mono switch (a second descriptor beside the open streams).
fn mono_switch(byte: &[u8]) {
    let node = ultar_hal_system::seat_nodes::pcm_mono_node(std::path::Path::new("/"));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .open(&node)
        .and_then(|mut f| f.write_all(byte));
    if let Err(e) = written {
        println!("PCM: FEHLER mono switch {}: {e}", node.display());
        std::process::exit(1);
    }
}

/// The switch between the ends of the card: letters that mean nothing are refused (`EINVAL`), the
/// others are taken, also by a card that has no socket to go to.
fn ends_switch(asked: bool) -> Result<(), String> {
    let switch = ultar_hal_system::seat_nodes::pcm_ends_node(std::path::Path::new("/"));
    let say = |letters: &[u8]| {
        let mut node = std::fs::OpenOptions::new();
        let node = node.write(true).open(&switch);
        let took = node.and_then(|mut f| f.write(letters));
        took.map_err(|e| e.raw_os_error().unwrap_or(0))
    };
    let wrong = [&b"2"[..], b"3-", b"-x"].map(|l| (l, Err(22)));
    let right = [&b"2-"[..], b"-2", b"11", b"00"].map(|l| (l, Ok(2)));
    for (letters, expected) in wrong.into_iter().chain(right).filter(|_| asked) {
        let took = say(letters);
        if took != expected {
            let letters = String::from_utf8_lossy(letters);
            return Err(format!("pcm-weg {letters}: {took:?}, not {expected:?}"));
        }
    }
    Ok(())
}

/// 1 s of 440 Hz, 48 kHz 16 bit stereo (`left_only`: the right channel silent; louder, as
/// the card halves it when it sums both).
fn tone(left_only: bool) -> Vec<u8> {
    let volume = if left_only { 16000.0 } else { 8000.0 };
    (0..48_000usize)
        .flat_map(|i| {
            let s = (volume * (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin()) as i16;
            let b = s.to_le_bytes();
            let r = if left_only { [0, 0] } else { b };
            [b[0], b[1], r[0], r[1]]
        })
        .collect()
}
