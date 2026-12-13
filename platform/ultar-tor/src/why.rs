//! Why Tor does not get through: Arti's own words about its links on standard error.
//!
//! On the Beelink Arti stood at "Stuck at 8%: Our internet connection seems filtered" for hours,
//! while the same program on Ubuntu in the same network bootstrapped (device reports HW-7/HW-8 T1).
//! The bootstrap state does not say what failed with each relay (no TCP connection, TLS, the link
//! handshake, the clock); Arti says that only through `tracing`. This small subscriber passes those
//! events to standard error (the app's log), at most [`MAX_LINES`] of them, so the next device run
//! names the cause. Arti scrubs addresses from its messages by default (`safelog`).

use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

/// Most lines one process writes (a stuck bootstrap retries for ever).
const MAX_LINES: u32 = 200;
/// With `ULTAR_TOR_WHY=trace` (a diagnosis run): every step of the link parts and up to
/// [`MAX_LINES_TRACE`] lines – where a link to a relay stands when it runs out of time.
const MAX_LINES_TRACE: u32 = 5000;

fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ULTAR_TOR_WHY").is_ok_and(|v| v == "trace"))
}

fn max_lines() -> u32 {
    if trace() {
        MAX_LINES_TRACE
    } else {
        MAX_LINES
    }
}

/// Install once per process; an app that set its own subscriber keeps it.
pub fn install() {
    let _ = tracing::subscriber::set_global_default(Why::default());
}

#[derive(Default)]
struct Why {
    lines: AtomicU32,
    next_span: AtomicU64,
}

/// Whether an event of Arti is worth a line: warnings and above from every part, and the details
/// of the parts that make links to relays and pick them.
fn wanted(m: &Metadata<'_>) -> bool {
    let t = m.target();
    if !(t.starts_with("tor_") || t.starts_with("arti")) {
        return false;
    }
    let links = [
        "tor_chanmgr",
        "tor_guardmgr",
        "tor_circmgr",
        "tor_proto::channel",
        "tor_rtcompat",
        "tor_dirmgr::bootstrap",
    ];
    let detail = if trace() { Level::TRACE } else { Level::DEBUG };
    *m.level() <= Level::WARN || *m.level() <= detail && links.iter().any(|l| t.starts_with(l))
}

/// Messages that only announce an attempt or say the same as the line before.
const NOISE: [&str; 3] = [
    "Attempting to open",
    "Connecting to",
    "While waiting on tunnel",
];

/// The text without network addresses: every word that looks like an IPv4 or IPv6 address (with
/// or without port) becomes `[addr]` – which relays the device tries says which guard it uses.
fn scrub(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let dots = word.matches('.').count();
        let colons = word.matches(':').count();
        let addr_like = word
            .chars()
            .all(|c| c.is_ascii_hexdigit() || ".:[]".contains(c))
            && word.chars().any(|c| c.is_ascii_digit())
            && (dots == 3 || colons >= 2);
        out.push_str(if addr_like { "[addr]" } else { word.as_str() });
        word.clear();
    };
    for c in text.chars() {
        if c.is_ascii_hexdigit() || ".:[]".contains(c) {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

struct Text(String);

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.0, " {value:?}");
        } else {
            let _ = write!(self.0, " {}={value:?}", field.name());
        }
    }
}

impl Subscriber for Why {
    fn enabled(&self, m: &Metadata<'_>) -> bool {
        !m.is_span() && wanted(m) && self.lines.load(Ordering::Relaxed) < max_lines()
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(self.next_span.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, e: &Event<'_>) {
        let m = e.metadata();
        let mut text = Text(String::new());
        e.record(&mut text);
        // each attempt says that it starts: only what came of it is worth a line
        if !trace() && NOISE.iter().any(|n| text.0.contains(n))
            || self.lines.fetch_add(1, Ordering::Relaxed) >= max_lines()
        {
            return;
        }
        let _ = writeln!(
            std::io::stderr(),
            "ultar-tor: why {} {}:{}",
            m.level(),
            m.target(),
            scrub(&text.0)
        );
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_scrubbed() {
        assert_eq!(scrub("to 80.67.172.162:9001 failed"), "to [addr] failed");
        assert_eq!(scrub("to [2a05:541:112:31::1]:9001 x"), "to [addr] x");
        assert_eq!(
            scrub("Connection timed out (os error 110)"),
            "Connection timed out (os error 110)"
        );
        assert_eq!(scrub("attempt=1 at 12:30"), "attempt=1 at 12:30");
    }

    #[test]
    fn only_arti_and_link_details() {
        let why = Why::default();
        let d = tracing::Dispatch::new(why);
        tracing::dispatcher::with_default(&d, || {
            assert!(tracing::enabled!(target: "tor_chanmgr::mgr", Level::DEBUG));
            assert!(tracing::enabled!(target: "tor_dirmgr", Level::WARN));
            assert!(!tracing::enabled!(target: "tor_dirmgr", Level::DEBUG));
            assert!(!tracing::enabled!(target: "hyper", Level::WARN));
            assert!(!tracing::enabled!(target: "tor_chanmgr", Level::TRACE));
        });
    }
}
