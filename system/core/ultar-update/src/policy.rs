//! The update policy the user or administrator sets, and the decisions derived from it.

use crate::error::UpdateError;
use crate::fsutil::{read_bounded, write_atomic};
use crate::manifest::valid_ident;
use crate::stage::Pacer;
use std::path::{Path, PathBuf};
use std::time::Duration;
pub use ultar_i18n::daily::DAY_MINUTES;
use ultar_i18n::{daily::Daily, tz};

/// The zone of a window nobody named a zone for.
const NO_ZONE: &str = "UTC";
/// Largest rate limit (KiB/s) that can be set; 0 means unlimited.
pub const MAX_RATE_KIB: u32 = 1024 * 1024;

/// What the device may do by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// Search, download and prepare updates without being asked. A restart is never forced.
    pub automatic: bool,
    /// Daily window for automatic work as minutes of the day by the clock of [`Self::zone`]
    /// (`start`, `end`); it may cross midnight; `None` or equal values mean "any time".
    pub window: Option<(u16, u16)>,
    /// The time zone the window goes by (`Europe/Berlin`).
    pub zone: String,
    /// Update channel.
    pub channel: String,
    /// Automatic downloads may use a metered connection.
    pub allow_metered: bool,
    /// Download rate limit in KiB per second; 0 = unlimited.
    pub rate_limit_kib: u32,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            automatic: true,
            window: None,
            zone: NO_ZONE.to_string(),
            channel: "stable".to_string(),
            allow_metered: false,
            rate_limit_kib: 0,
        }
    }
}

/// Why automatic work does not run now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoBlock {
    /// Automatic updates are switched off.
    Disabled,
    /// The time is outside the window.
    OutsideWindow,
    /// The connection is metered, or its kind is unknown.
    Metered,
}

impl Policy {
    /// Checks all values.
    pub fn validate(&self) -> Result<(), UpdateError> {
        let window_ok = self
            .window
            .is_none_or(|(start, end)| start < DAY_MINUTES && end < DAY_MINUTES);
        let names_ok = valid_ident(&self.channel) && tz::valid(&self.zone);
        if window_ok && names_ok && self.rate_limit_kib <= MAX_RATE_KIB {
            Ok(())
        } else {
            Err(UpdateError::InvalidArgument)
        }
    }

    /// The window that holds `now` (seconds since 1970) or the next one: when it begins and
    /// when it is over. `None`: any time.
    fn window_at(&self, now: u64) -> Option<(u64, u64)> {
        let (start, end) = self.window?;
        Daily { start, end }.stretch(&self.zone, now)
    }

    /// True when `now` (seconds since 1970) lies inside the window.
    pub fn in_window(&self, now: u64) -> bool {
        self.window_at(now).is_none_or(|(begin, _)| begin <= now)
    }

    /// Whether a part of the window that begins between `from` and `until` (seconds since 1970)
    /// is over within `length` seconds – whoever looks only every `length` seconds misses it.
    /// Without a window nothing passes.
    pub fn passes_within(&self, from: u64, until: u64, length: u64) -> bool {
        self.window_at(from).is_some_and(|(begin, over)| {
            // (when it has begun: what is left of it)
            let begin = begin.max(from);
            begin <= until && over.saturating_sub(begin) < length
        })
    }

    /// May automatic work run now? `metered`: what the network service reported
    /// (`None` = unknown, treated as metered).
    pub fn automatic_allowed(&self, now: u64, metered: Option<bool>) -> Result<(), AutoBlock> {
        if !self.automatic {
            return Err(AutoBlock::Disabled);
        }
        if !self.in_window(now) {
            return Err(AutoBlock::OutsideWindow);
        }
        if metered != Some(false) && !self.allow_metered {
            return Err(AutoBlock::Metered);
        }
        Ok(())
    }

    fn encode(&self) -> String {
        let window = self
            .window
            .map_or_else(|| "-".to_string(), |(s, e)| format!("{s}-{e}"));
        format!(
            "automatic={}\nwindow={window}\nchannel={}\nallow_metered={}\nrate_limit_kib={}\n",
            u8::from(self.automatic),
            self.channel,
            u8::from(self.allow_metered),
            self.rate_limit_kib
        )
    }

    fn decode(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut value = |name: &str| lines.next()?.strip_prefix(name)?.strip_prefix('=');
        let flag = |text: &str| match text {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        };
        let automatic = flag(value("automatic")?)?;
        let window = match value("window")? {
            "-" => None,
            range => {
                let (start, end) = range.split_once('-')?;
                Some((start.parse().ok()?, end.parse().ok()?))
            }
        };
        let channel = value("channel")?.to_string();
        let allow_metered = flag(value("allow_metered")?)?;
        let rate_limit_kib = value("rate_limit_kib")?.parse().ok()?;
        let policy = Self {
            automatic,
            window,
            zone: NO_ZONE.to_string(),
            channel,
            allow_metered,
            rate_limit_kib,
        };
        (lines.next().is_none() && policy.validate().is_ok()).then_some(policy)
    }

    /// Loads the policy. A missing file gives the default. A damaged file gives the default
    /// with automatic updates **off** (the device does nothing by itself until someone sets a
    /// policy again); the flag reports that.
    pub fn load(path: &Path) -> (Self, bool) {
        match read_bounded(path, 512) {
            Ok(None) => (Self::default(), false),
            Ok(Some(bytes)) => match std::str::from_utf8(&bytes).ok().and_then(Self::decode) {
                Some(mut policy) => {
                    policy.zone = stored_zone(path).unwrap_or(policy.zone);
                    (policy, false)
                }
                None => (Self::manual(), true),
            },
            Err(_) => (Self::manual(), true),
        }
    }

    fn manual() -> Self {
        Self {
            automatic: false,
            ..Self::default()
        }
    }

    /// Validates and stores the policy durably.
    pub fn store(&self, path: &Path) -> Result<(), UpdateError> {
        self.validate()?;
        write_atomic(&zone_path(path), format!("{}\n", self.zone).as_bytes())?;
        Ok(write_atomic(path, self.encode().as_bytes())?)
    }
}

/// Where the zone of the policy at `path` is kept: beside it. The previous system version, to
/// which the device returns when a new one does not start, reads the policy as it always was.
fn zone_path(path: &Path) -> PathBuf {
    path.with_extension("zone")
}

fn stored_zone(path: &Path) -> Option<String> {
    let bytes = read_bounded(&zone_path(path), 128).ok()??;
    let zone = String::from_utf8(bytes).ok()?;
    Some(zone.trim_end().to_owned()).filter(|zone| tz::valid(zone))
}

/// A pacer that keeps the average rate at or below a limit.
///
/// Time comes from the two closures, so the behaviour is testable without waiting:
/// `elapsed` returns the time since the transfer started, `sleep` waits.
pub struct RatePacer<E: FnMut() -> Duration, S: FnMut(Duration)> {
    bytes_per_second: u64,
    sent: u64,
    elapsed: E,
    sleep: S,
}

impl<E: FnMut() -> Duration, S: FnMut(Duration)> RatePacer<E, S> {
    /// A pacer for `kib_per_second` (0 = unlimited).
    pub fn new(kib_per_second: u32, elapsed: E, sleep: S) -> Self {
        Self {
            bytes_per_second: u64::from(kib_per_second) * 1024,
            sent: 0,
            elapsed,
            sleep,
        }
    }
}

impl<E: FnMut() -> Duration, S: FnMut(Duration)> Pacer for RatePacer<E, S> {
    fn consumed(&mut self, bytes: u64) {
        if self.bytes_per_second == 0 {
            return;
        }
        self.sent = self.sent.saturating_add(bytes);
        let due_ms = self.sent.saturating_mul(1000) / self.bytes_per_second;
        let due = Duration::from_millis(due_ms);
        let now = (self.elapsed)();
        if due > now {
            (self.sleep)(due - now);
        }
    }
}

/// A [`RatePacer`] on the real monotonic clock.
pub fn real_pacer(kib_per_second: u32) -> impl Pacer {
    let start = std::time::Instant::now();
    RatePacer::new(kib_per_second, move || start.elapsed(), std::thread::sleep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn default_is_automatic_on_unmetered_networks_only() {
        let p = Policy::default();
        assert_eq!(p.automatic_allowed(0, Some(false)), Ok(()));
        assert_eq!(p.automatic_allowed(0, Some(true)), Err(AutoBlock::Metered));
        assert_eq!(p.automatic_allowed(0, None), Err(AutoBlock::Metered));
        let metered_ok = Policy {
            allow_metered: true,
            ..Policy::default()
        };
        assert_eq!(metered_ok.automatic_allowed(0, None), Ok(()));
        let off = Policy {
            automatic: false,
            ..Policy::default()
        };
        assert_eq!(
            off.automatic_allowed(0, Some(false)),
            Err(AutoBlock::Disabled)
        );
    }

    #[test]
    fn window_including_midnight_crossing() {
        let at = |h: u64, m: u64| 86_400 * 3 + h * 3600 + m * 60;
        let night = Policy {
            window: Some((23 * 60, 5 * 60)),
            ..Policy::default()
        };
        assert!(night.in_window(at(23, 0)));
        assert!(night.in_window(at(0, 30)));
        assert!(night.in_window(at(4, 59)));
        assert!(!night.in_window(at(5, 0)));
        assert!(!night.in_window(at(12, 0)));
        assert_eq!(
            night.automatic_allowed(at(12, 0), Some(false)),
            Err(AutoBlock::OutsideWindow)
        );
        let day = Policy {
            window: Some((60, 120)),
            ..Policy::default()
        };
        assert!(!day.in_window(at(0, 59)));
        assert!(day.in_window(at(1, 0)));
        assert!(!day.in_window(at(2, 0)));
        // a look every hour: a long window is seen, a short one could pass between two looks
        let hour = 3600;
        let missed = |p: &Policy, now: u64| p.passes_within(now, now + hour, hour);
        assert!(!missed(&night, at(22, 30)) && !missed(&night, at(23, 0)));
        assert!(missed(&night, at(4, 1)), "its last hour");
        assert!(!missed(&night, at(12, 0)));
        let short = Policy {
            window: Some((23 * 60 + 50, 10)),
            ..Policy::default()
        };
        assert!(!missed(&short, at(22, 49)) && missed(&short, at(22, 50)));
        assert!(missed(&short, at(23, 50)) && missed(&short, at(0, 9)));
        assert!(!missed(&short, at(0, 10)));
        let same = Policy {
            window: Some((7, 7)),
            ..Policy::default()
        };
        assert!(same.in_window(at(15, 0)));
        assert!(!missed(&same, at(15, 0)) && !missed(&Policy::default(), at(15, 0)));
    }

    #[test]
    fn store_load_round_trip_and_validation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("policy");
        assert_eq!(Policy::load(&path), (Policy::default(), false));
        let p = Policy {
            automatic: false,
            window: Some((1380, 300)),
            zone: "Europe/Berlin".into(),
            channel: "beta".into(),
            allow_metered: true,
            rate_limit_kib: 512,
        };
        p.store(&path).unwrap();
        assert_eq!(Policy::load(&path), (p.clone(), false));
        for bad in [
            Policy {
                window: Some((1440, 0)),
                ..p.clone()
            },
            Policy {
                window: Some((0, 2000)),
                ..p.clone()
            },
            Policy {
                channel: "../x".into(),
                ..p.clone()
            },
            Policy {
                zone: "../etc/shadow".into(),
                ..p.clone()
            },
            Policy {
                channel: String::new(),
                ..p.clone()
            },
            Policy {
                rate_limit_kib: MAX_RATE_KIB + 1,
                ..p.clone()
            },
        ] {
            assert!(matches!(
                bad.store(&path),
                Err(UpdateError::InvalidArgument)
            ));
        }
        assert_eq!(
            Policy::load(&path).0,
            p,
            "a refused policy does not replace the stored one"
        );
    }

    #[test]
    fn the_window_goes_by_the_clock_of_the_zone() {
        // since midnight (UTC) of 29 March 2026: an hour later the clock in Berlin goes from
        // two to three
        let at = |h: u64, m: u64| 1_774_742_400 + h * 3600 + m * 60;
        let berlin = |from: u16, until: u16| Policy {
            window: Some((from * 60, until)),
            zone: "Europe/Berlin".into(),
            ..Policy::default()
        };
        let night = berlin(2, 5 * 60);
        assert!(!night.in_window(at(0, 59)) && night.in_window(at(1, 0)));
        assert!(night.in_window(at(2, 59)) && !night.in_window(at(3, 0)));
        let in_utc = Policy {
            zone: Policy::default().zone,
            ..night
        };
        assert!(!in_utc.in_window(at(1, 0)) && in_utc.in_window(at(4, 59)));
        // 110 minutes on any other day, 50 on that one: a look every hour could miss them
        let (day, hour) = (86_400, 3600);
        let missed = |p: &Policy, now| p.passes_within(now, now + hour, hour);
        let short = berlin(2, 3 * 60 + 50);
        assert!(missed(&short, at(0, 30)) && !missed(&short, at(0, 30) - day));
    }

    #[test]
    fn the_previous_version_still_reads_the_policy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("policy");
        let p = Policy {
            window: Some((120, 300)),
            zone: "Europe/Berlin".into(),
            ..Policy::default()
        };
        p.store(&path).unwrap();
        let five = "automatic=1\nwindow=120-300\nchannel=stable\nallow_metered=0\n\
                    rate_limit_kib=0\n";
        assert_eq!(std::fs::read_to_string(&path).unwrap(), five);
        assert_eq!(Policy::load(&path), (p, false));
        // what it stored itself has no zone; a damaged one is none: UTC, as it always was
        let zone = zone_path(&path);
        for damaged in ["", "../etc\n", "Europe/Ber\0lin"] {
            std::fs::write(&zone, damaged).unwrap();
            assert_eq!(Policy::load(&path).0.zone, "UTC", "{damaged:?}");
        }
        std::fs::remove_file(&zone).unwrap();
        let (policy, damaged) = Policy::load(&path);
        assert!(policy.automatic && !damaged && policy.zone == "UTC");
    }

    #[test]
    fn damaged_policy_switches_automatic_off() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("policy");
        for bad in [
            "",
            "automatic=1\n",
            "automatic=2\nwindow=-\nchannel=stable\nallow_metered=0\nrate_limit_kib=0\n",
            "automatic=1\nwindow=9-99999\nchannel=stable\nallow_metered=0\nrate_limit_kib=0\n",
            "automatic=1\nwindow=-\nchannel=st able\nallow_metered=0\nrate_limit_kib=0\n",
            "automatic=1\nwindow=-\nchannel=stable\nallow_metered=0\nrate_limit_kib=0\nextra=1\n",
        ] {
            std::fs::write(&path, bad).unwrap();
            let (policy, damaged) = Policy::load(&path);
            assert!(damaged, "{bad:?}");
            assert!(!policy.automatic);
            assert_eq!(policy.channel, "stable");
        }
    }

    #[test]
    fn pacer_sleeps_exactly_what_the_limit_demands() {
        let now = RefCell::new(Duration::ZERO);
        let slept = RefCell::new(Vec::new());
        let mut pacer = RatePacer::new(
            100,
            || *now.borrow(),
            |d| {
                slept.borrow_mut().push(d);
                *now.borrow_mut() += d;
            },
        );
        pacer.consumed(100 * 1024); // one second's worth at once
        pacer.consumed(50 * 1024);
        *now.borrow_mut() += Duration::from_secs(10); // the network was slow by itself
        pacer.consumed(1024);
        assert_eq!(
            *slept.borrow(),
            vec![Duration::from_secs(1), Duration::from_millis(500)]
        );
        let mut unlimited = RatePacer::new(0, || Duration::ZERO, |_| panic!("must not sleep"));
        unlimited.consumed(u64::MAX);
        real_pacer(0).consumed(1);
    }
}
