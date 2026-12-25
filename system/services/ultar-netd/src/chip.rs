//! A clock chip that keeps the local time (`datetime.hardware_clock` = `local`): another system
//! on the device wants it so. The kernel takes what the chip says for UTC at every start, so the
//! clock of a device east of Greenwich runs ahead by its zone. This service puts it right once
//! per start, as soon as the settings have said both the zone and what the chip keeps – unless
//! the network has said the time already ([`crate::time`]). The chip itself is never written.
//!
//! How far the clock was put back stands in the run directory, which is empty after a start: a
//! restart of the service does not do it twice, and choosing UTC again takes it back.

use crate::time;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_bus::messages::settings::SettingValue;
use ultar_i18n::tz;

/// Setting: what the clock chip keeps (`utc`, `local`).
pub const KEY: &str = "datetime.hardware_clock";
/// Setting: the device's time zone.
pub const ZONE: &str = "datetime.timezone.name";
/// The file in the run directory.
const FILE: &str = "clock-chip";
/// Its text once the network has said the time: nothing is put right any more.
const NETWORK: &str = "network";

/// What the settings said about the chip, and where it is kept what was done.
#[derive(Debug, Default)]
pub struct Chip {
    file: Option<PathBuf>,
    local: Option<bool>,
    zone: Option<String>,
    /// The file says that the network has said the time.
    noted: bool,
}

/// How many seconds a clock run by a chip in the local time of `zone` is ahead when it says
/// `now`.
fn ahead(zone: &str, now: i64) -> i64 {
    let near = i64::from(tz::offset(zone, now));
    i64::from(tz::offset(zone, now - near))
}

impl Chip {
    /// Keeps what was done below `run`; without it the clock is left alone.
    pub fn new(run: Option<&Path>) -> Chip {
        Chip {
            file: run.map(|dir| dir.join(FILE)),
            ..Chip::default()
        }
    }

    /// Takes one of the two settings.
    pub fn on_setting(&mut self, key: &str, value: &SettingValue) {
        match (key, value) {
            (KEY, SettingValue::Text(word)) => self.local = Some(word == "local"),
            (ZONE, SettingValue::Text(zone)) if tz::valid(zone) => self.zone = Some(zone.clone()),
            _ => {}
        }
    }

    /// Whether the settings service has said both.
    pub fn known(&self) -> bool {
        self.local.is_some() && self.zone.is_some()
    }

    /// Notes once that the network has said the time: from then on nothing is put right, also
    /// not after a restart of the service.
    pub fn note(&mut self) {
        if self.noted || !time::said() {
            return;
        }
        self.noted = true;
        if let Some(file) = &self.file {
            let _ = std::fs::write(file, NETWORK);
        }
    }

    /// Puts the clock right when that is due; the seconds it was put back.
    pub fn follow(&mut self) -> Option<i64> {
        self.note();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        let now = i64::try_from(now).ok()?;
        time::before_the_network(|| self.settle(now, &time::set))
    }

    /// The same for a clock that says `now` and is set by `set`.
    fn settle(&self, now: i64, set: &dyn Fn(u64) -> Option<()>) -> Option<i64> {
        let (file, local) = (self.file.as_ref()?, self.local?);
        let zone = self.zone.as_deref()?;
        let done = std::fs::read_to_string(file).unwrap_or_default();
        if done.trim() == NETWORK {
            return None;
        }
        let done: i64 = done.trim().parse().unwrap_or(0);
        let want = if local { ahead(zone, now + done) } else { 0 };
        let back = want - done;
        // noted first: a clock put back without a note would be put back again after a restart
        if back == 0 || std::fs::write(file, want.to_string()).is_err() {
            return None;
        }
        if u64::try_from(now - back).ok().and_then(set).is_none() {
            let _ = std::fs::write(file, done.to_string());
            return None;
        }
        Some(back)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// 25 November 2026, 19:56 UTC.
    const UTC: i64 = 1_795_636_560;

    fn text(t: &str) -> SettingValue {
        SettingValue::Text(t.into())
    }

    fn chip(tag: &str) -> (Chip, PathBuf) {
        let dir = std::env::temp_dir().join(format!("netd-chip-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (Chip::new(Some(&dir)), dir)
    }

    #[test]
    fn a_chip_in_local_time_is_put_right_once_and_taken_back() {
        let (mut c, dir) = chip("once");
        // the chip says 22:56 in Damascus; the kernel took it for UTC
        let clock = Cell::new(UTC + 3 * 3600);
        let set = |to: u64| {
            clock.set(i64::try_from(to).unwrap());
            Some(())
        };
        assert_eq!(
            c.settle(clock.get(), &set),
            None,
            "the settings have not spoken"
        );
        c.on_setting(ZONE, &text("Asia/Damascus"));
        c.on_setting(ZONE, &text("../etc/passwd"));
        c.on_setting(KEY, &text("local"));
        assert!(c.known());
        assert_eq!(c.settle(clock.get(), &set), Some(3 * 3600));
        assert_eq!(clock.get(), UTC);
        assert_eq!(c.settle(clock.get(), &set), None, "once");
        // a restart of the service knows what was done
        let mut again = Chip::new(Some(&dir));
        again.on_setting(ZONE, &text("Asia/Damascus"));
        again.on_setting(KEY, &text("local"));
        assert_eq!(again.settle(clock.get(), &set), None);
        // another zone moves it, UTC takes everything back
        again.on_setting(ZONE, &text("Europe/Berlin"));
        assert_eq!(
            again.settle(clock.get(), &set),
            Some(-2 * 3600),
            "one hour in winter"
        );
        again.on_setting(KEY, &text("utc"));
        assert_eq!(again.settle(clock.get(), &set), Some(-3600));
        assert_eq!(clock.get(), UTC + 3 * 3600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_clock_stays_when_the_network_spoke_or_nothing_can_be_kept() {
        let (mut c, dir) = chip("network");
        c.on_setting(ZONE, &text("Asia/Damascus"));
        c.on_setting(KEY, &text("local"));
        std::fs::write(dir.join(FILE), NETWORK).unwrap();
        let never = |_: u64| -> Option<()> { panic!("the clock is set") };
        assert_eq!(c.settle(UTC, &never), None);
        // it may not be set: nothing is noted, so a later try still does it
        std::fs::remove_file(dir.join(FILE)).unwrap();
        assert_eq!(c.settle(UTC, &|_| None), None);
        assert_eq!(c.settle(UTC, &|_| Some(())), Some(3 * 3600));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(c.settle(UTC, &never), None, "no run directory");
        c.file = None;
        assert_eq!(c.settle(UTC, &never), None);
    }
}
