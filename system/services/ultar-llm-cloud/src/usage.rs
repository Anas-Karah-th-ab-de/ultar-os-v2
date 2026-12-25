//! What the cloud model used, and how much it may use (OFFEN-PLAN 5.8).
//!
//! The provider bills the person for every request, so each one is counted **before** it leaves
//! the device: a crash or a pulled plug in the middle cannot make a request uncounted. The tokens
//! follow with the answer, as the provider states them. A request that never reached the
//! provider is taken back. Days and months are UTC.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ultar_bus::messages::llm_cloud::{Limits, Usage};

/// Tokens of one answer, as the provider states them (0: it stated none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tokens {
    /// Read by the model.
    pub input: u64,
    /// Written by the model.
    pub output: u64,
}

/// Before this moment (01.01.2026) the clock is not set yet: no new day begins.
const CLOCK_SET: u64 = 1_767_225_600;

/// The counters in the file.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Counted {
    /// Days since 1970 of `day_requests`.
    day: u64,
    /// Months since year 0 of the monthly numbers.
    month: u64,
    day_requests: u32,
    month_requests: u32,
    month_input: u64,
    month_output: u64,
    month_helper: u32,
}

/// Which day and which month a moment (Unix seconds) belongs to.
fn day_and_month(now: u64) -> (u64, u64) {
    let day = now / 86_400;
    // civil date from days (proleptic Gregorian calendar, years beginning in March)
    let z = day + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let from_march = (5 * doy + 2) / 153;
    // March = 2, …, January = 12, February = 13 of the year before
    (day, (era * 400 + yoe) * 12 + from_march + 2)
}

/// Whether a request belongs to the person's own key or to the account's bought helper key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Payer {
    /// The person's key: each request costs; the limits hold here.
    OwnKey,
    /// The bought helper key: paid already, counted only.
    Helper,
}

/// The counter with its file.
#[derive(Debug, Clone)]
pub struct Counter {
    path: PathBuf,
    counted: Counted,
}

impl Counter {
    /// The counter kept in `dir`; a missing or unreadable file starts at zero.
    pub fn new(dir: &Path) -> Self {
        let path = dir.join("usage.json");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let counted = serde_json::from_str(&text).unwrap_or_default();
        Self { path, counted }
    }

    fn turn(&mut self, now: u64) {
        if now < CLOCK_SET {
            return;
        }
        let (day, month) = day_and_month(now);
        if self.counted.month != month {
            self.counted = Counted {
                month,
                ..Counted::default()
            };
        }
        if self.counted.day != day {
            self.counted.day = day;
            self.counted.day_requests = 0;
        }
    }

    /// Written to the disk before anything is sent; a full disk does not stop the counting.
    fn store(&self) {
        use std::io::Write;
        let part = self.path.with_extension("part");
        let text = serde_json::to_string(&self.counted).unwrap_or_default();
        let written = std::fs::File::create(&part).and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        });
        if written.is_ok() {
            let _ = std::fs::rename(&part, &self.path);
        }
    }

    /// Counts one request about to be sent. `false`: a limit is reached, nothing may be sent.
    pub fn begin(&mut self, payer: Payer, limits: &Limits, now: u64) -> bool {
        self.turn(now);
        let c = &mut self.counted;
        match payer {
            Payer::Helper => c.month_helper = c.month_helper.saturating_add(1),
            Payer::OwnKey => {
                let day = limits.day_requests != 0 && c.day_requests >= limits.day_requests;
                let used = c.month_input.saturating_add(c.month_output);
                let month = limits.month_tokens != 0 && used >= limits.month_tokens;
                if day || month {
                    return false;
                }
                c.day_requests = c.day_requests.saturating_add(1);
                c.month_requests = c.month_requests.saturating_add(1);
            }
        }
        self.store();
        true
    }

    /// The tokens of an answer with the person's key.
    pub fn answered(&mut self, tokens: Tokens, now: u64) {
        self.turn(now);
        let c = &mut self.counted;
        c.month_input = c.month_input.saturating_add(tokens.input);
        c.month_output = c.month_output.saturating_add(tokens.output);
        self.store();
    }

    /// A counted request never reached the provider: it does not count.
    pub fn not_sent(&mut self, payer: Payer) {
        let c = &mut self.counted;
        match payer {
            Payer::Helper => c.month_helper = c.month_helper.saturating_sub(1),
            Payer::OwnKey => {
                c.day_requests = c.day_requests.saturating_sub(1);
                c.month_requests = c.month_requests.saturating_sub(1);
            }
        }
        self.store();
    }

    /// The numbers for `llmcloud.state`.
    pub fn usage(&mut self, now: u64) -> Usage {
        self.turn(now);
        let c = &self.counted;
        Usage {
            day_requests: c.day_requests,
            month_requests: c.month_requests,
            month_input_tokens: c.month_input,
            month_output_tokens: c.month_output,
            month_helper_requests: c.month_helper,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 31.12.2026 23:59:59 UTC.
    const EVE: u64 = 1_798_761_599;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ultar-usage-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn limits(day_requests: u32, month_tokens: u64) -> Limits {
        Limits {
            day_requests,
            month_tokens,
        }
    }

    #[test]
    fn days_and_months_follow_the_calendar() {
        let month = |now| day_and_month(now).1;
        assert_eq!(day_and_month(0), (0, 1970 * 12));
        assert_eq!(month(EVE), 2026 * 12 + 11);
        assert_eq!(month(EVE + 1), 2027 * 12);
        // 29.02.2028 and 01.03.2028
        assert_eq!(month(1_835_395_200), 2028 * 12 + 1);
        assert_eq!(month(1_835_395_200 + 86_400), 2028 * 12 + 2);
    }

    #[test]
    fn the_day_limit_stops_sending_until_the_next_day_also_after_a_restart() {
        let dir = dir("day");
        let mut c = Counter::new(&dir);
        let two = limits(2, 0);
        let noon = EVE - 86_400 * 10;
        assert!(c.begin(Payer::OwnKey, &two, noon));
        assert!(c.begin(Payer::OwnKey, &two, noon));
        assert!(!c.begin(Payer::OwnKey, &two, noon));
        // counted before it was sent: a new process knows it, an unset clock changes nothing
        let mut c = Counter::new(&dir);
        assert!(!c.begin(Payer::OwnKey, &two, noon));
        assert!(!c.begin(Payer::OwnKey, &two, 1000));
        // the bought helper key is paid already: counted, never stopped
        assert!(c.begin(Payer::Helper, &two, noon));
        assert!(c.begin(Payer::OwnKey, &two, noon + 86_400));
        let u = c.usage(noon + 86_400);
        assert_eq!((u.day_requests, u.month_requests), (1, 3));
        assert_eq!(u.month_helper_requests, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_month_limit_counts_tokens_and_a_request_never_sent_is_taken_back() {
        let dir = dir("month");
        let mut c = Counter::new(&dir);
        let l = limits(0, 100);
        assert!(c.begin(Payer::OwnKey, &l, EVE));
        c.answered(
            Tokens {
                input: 90,
                output: 10,
            },
            EVE,
        );
        assert!(!c.begin(Payer::OwnKey, &l, EVE));
        assert!(c.begin(Payer::OwnKey, &l, EVE + 1), "a new month");
        c.not_sent(Payer::OwnKey);
        assert_eq!(c.usage(EVE + 1), Usage::default());
        // a damaged file starts at zero instead of stopping the service
        std::fs::write(dir.join("usage.json"), "{").unwrap();
        assert_eq!(Counter::new(&dir).usage(EVE), Usage::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
