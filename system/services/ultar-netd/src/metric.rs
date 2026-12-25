//! Which interface carries the internet: the automatic metric (the table of Windows 10+
//! "Automatic Metric" by link speed), the measured internet rate where it is lower than the
//! link, surcharges from settings and state (metered, energy saving, no internet behind the
//! router), and a calm switch: a better interface takes over only when it is clearly better
//! for a while, a lost one is left at once.

/// One interface as the choice sees it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Candidate {
    /// Interface name.
    pub name: String,
    /// Wi-Fi or mobile (their table column) instead of cable.
    pub wireless: bool,
    /// Link speed in Mbit/s, if known.
    pub speed_mbit: Option<u32>,
    /// Measured internet rate in Mbit/s, if known (counts when lower than the link).
    pub measured_mbit: Option<u32>,
    /// Link up, address held, router known.
    pub usable: bool,
    /// The internet check through this interface failed (local network only).
    pub no_internet: bool,
    /// The connection is metered.
    pub metered: bool,
    /// A metric the user fixed (the automatic one is off for this interface).
    pub fixed: Option<u32>,
    /// The person wants the internet over it whenever it has it.
    pub preferred: bool,
    /// Only while no other carries it.
    pub backup: bool,
    /// Never: only its own devices are reached (then it is not `usable` either).
    pub local_only: bool,
}

/// State of the device that moves the choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Mode {
    /// Energy saving is on (or the battery is low).
    pub energy_saving: bool,
}

impl Mode {
    /// The mode the power service reports (`power.state`): energy saving while its profile is
    /// "saver" – set by the person or by the automatic saver at low battery
    /// (`docs/OFFEN-PLAN.md` 8.2a).
    pub fn of_power(power: &ultar_bus::messages::power::PowerState) -> Self {
        Self {
            energy_saving: power.profile == ultar_bus::messages::power::PowerProfile::Saver,
        }
    }
}

/// The power service's state, when `event` is one (`power.state`).
pub fn power_of(event: &ultar_bus::RawEvent) -> Option<ultar_bus::messages::power::PowerState> {
    use ultar_bus::Topic;
    let topic = ultar_bus::messages::power::PowerState::TOPIC;
    (event.topic == topic)
        .then(|| event.decode().ok())
        .flatten()
}

/// Surcharge: no internet behind the router.
pub const NO_INTERNET: u32 = 1000;
/// Surcharge: metered connection.
pub const METERED: u32 = 100;
/// Surcharge: only a way out while there is no other.
pub const BACKUP: u32 = 500;
/// The metric of a network the person wants the internet over.
pub const PREFERRED: u32 = 1;
/// The kernel spreads new connections over ways less than this apart (`route.rs`).
pub const SPREAD: u32 = 100;
/// Surcharge for Wi-Fi while saving energy.
pub const SAVING_WIFI: u32 = 10;
/// A better interface must be this much better …
pub const BETTER_BY: u32 = 10;
/// … for this long (milliseconds) before it takes over.
pub const BETTER_FOR_MS: u64 = 10_000;

/// The base value for a link of `mbit` Mbit/s (`None`: unknown, taken as a common link).
pub fn base(mbit: Option<u32>, wireless: bool) -> u32 {
    // (from Mbit/s, cable, wireless); below 1 Mbit/s the last row
    const TABLE: [(u32, u32, u32); 13] = [
        (100_000, 5, 5),
        (40_000, 10, 10),
        (10_000, 15, 15),
        (2_000, 20, 25),
        (500, 25, 30),
        (200, 25, 35),
        (150, 35, 40),
        (80, 35, 45),
        (50, 45, 50),
        (20, 45, 55),
        (10, 55, 60),
        (4, 55, 65),
        (2, 65, 70),
    ];
    let Some(m) = mbit else {
        return if wireless { 50 } else { 25 };
    };
    let (cable, air) = TABLE
        .iter()
        .find(|r| m >= r.0)
        .map_or((75, 85), |r| (r.1, r.2));
    if wireless {
        air
    } else {
        cable
    }
}

/// The whole metric of `c`.
pub fn metric(c: &Candidate, mode: Mode) -> u32 {
    if let Some(m) = c.fixed {
        return m;
    }
    let rate = match (c.speed_mbit, c.measured_mbit) {
        (Some(link), Some(seen)) => Some(link.min(seen)),
        (link, seen) => link.or(seen),
    };
    let mut m = if c.preferred {
        PREFERRED
    } else {
        let saving = mode.energy_saving && c.wireless;
        let extra = [
            (c.metered, METERED),
            (saving, SAVING_WIFI),
            (c.backup, BACKUP),
        ];
        let extra: u32 = extra.iter().filter(|e| e.0).map(|e| e.1).sum();
        base(rate, c.wireless) + extra
    };
    if c.no_internet {
        m += NO_INTERNET;
    }
    m
}

/// Keeps the choice calm.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chooser {
    current: Option<String>,
    rival: Option<(String, u64)>,
    /// The device's state that moves the choice (energy saving).
    pub mode: Mode,
}

impl Chooser {
    /// The interface that carries the internet now.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Looks at the candidates at `now_ms` and names the interface to use (`None`: none usable).
    pub fn choose(&mut self, list: &[Candidate], mode: Mode, now_ms: u64) -> Option<&str> {
        let best = list
            .iter()
            .filter(|c| c.usable)
            .min_by_key(|c| (metric(c, mode), c.name.clone()));
        let Some(best) = best else {
            self.current = None;
            self.rival = None;
            return None;
        };
        let held = self
            .current
            .as_ref()
            .and_then(|n| list.iter().find(|c| &c.name == n && c.usable));
        match held {
            // nothing in use, or it is gone: the best one at once
            None => self.take(&best.name),
            Some(h) if h.name == best.name => self.rival = None,
            // no internet behind the one in use while another has it: at once
            Some(h) if h.no_internet && !best.no_internet => self.take(&best.name),
            Some(h) if metric(best, mode) + BETTER_BY <= metric(h, mode) => match &self.rival {
                Some((n, since)) if n == &best.name => {
                    if now_ms.saturating_sub(*since) >= BETTER_FOR_MS {
                        self.take(&best.name);
                    }
                }
                _ => self.rival = Some((best.name.clone(), now_ms)),
            },
            Some(_) => self.rival = None,
        }
        self.current.as_deref()
    }

    fn take(&mut self, name: &str) {
        self.current = Some(name.to_owned());
        self.rival = None;
    }
}

/// The metrics to give the kernel so that `chosen` carries the default route: its own value,
/// and no other interface below it (one that is better but has not yet waited long enough
/// stays one step behind). Beside one the person wants the internet over no other takes a share.
pub fn kernel_metrics(list: &[Candidate], mode: Mode, chosen: Option<&str>) -> Vec<(String, u32)> {
    let chosen_one = chosen.and_then(|n| list.iter().find(|c| c.name == n));
    let apart = if chosen_one.is_some_and(|c| c.preferred) {
        SPREAD
    } else {
        0
    };
    let floor = chosen_one.map(|c| metric(c, mode) + apart);
    list.iter()
        .map(|c| {
            let m = metric(c, mode);
            let m = match floor {
                Some(f) if Some(c.name.as_str()) != chosen && m <= f => f + 1,
                _ => m,
            };
            (c.name.clone(), m)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_power_saver_makes_wifi_dearer_and_cable_wins() {
        use ultar_bus::messages::power::{PowerProfile, PowerSource, PowerState, ThermalLevel};
        let mut power = PowerState {
            source: PowerSource::Battery,
            battery_percent: Some(15),
            charging: false,
            profile: PowerProfile::Balanced,
            thermal: ThermalLevel::default(),
        };
        assert!(!Mode::of_power(&power).energy_saving);
        power.profile = PowerProfile::Saver;
        let saving = Mode::of_power(&power);
        assert!(saving.energy_saving);
        // a Wi-Fi link a little faster than the cable: chosen normally, not while saving
        let wifi = c("wlan0", true, 2_000);
        let cable = c("eth0", false, 1_000);
        let normal = Mode::default();
        assert!(metric(&wifi, normal) <= metric(&cable, normal));
        assert!(metric(&wifi, saving) > metric(&cable, saving));
        power.profile = PowerProfile::Performance;
        assert!(!Mode::of_power(&power).energy_saving);
    }

    fn c(name: &str, wireless: bool, mbit: u32) -> Candidate {
        Candidate {
            name: name.into(),
            wireless,
            speed_mbit: Some(mbit),
            usable: true,
            ..Candidate::default()
        }
    }

    #[test]
    fn the_table_of_windows_and_the_surcharges() {
        assert_eq!((base(Some(1000), false), base(Some(1000), true)), (25, 30));
        assert_eq!(
            (base(Some(2500), false), base(Some(10_000), false)),
            (20, 15)
        );
        assert_eq!((base(Some(144), true), base(Some(54), true)), (45, 50));
        assert_eq!((base(Some(100), false), base(Some(1), true)), (35, 85));
        assert_eq!((base(None, false), base(None, true)), (25, 50));
        let mode = Mode::default();
        let mut w = c("wlan0", true, 866);
        assert_eq!(metric(&w, mode), 30);
        // a fast link at a slow line counts as the line
        w.measured_mbit = Some(16);
        assert_eq!(metric(&w, mode), 60);
        w.metered = true;
        assert_eq!(metric(&w, mode), 160);
        assert_eq!(
            metric(
                &w,
                Mode {
                    energy_saving: true
                }
            ),
            170
        );
        w.no_internet = true;
        assert_eq!(metric(&w, mode), 1160);
        w.fixed = Some(7);
        assert_eq!(metric(&w, mode), 7);
    }

    #[test]
    fn what_a_network_is_for_goes_before_its_speed() {
        let mode = Mode::default();
        let mut slow = c("wlan0", true, 54);
        let mut fast = c("eth0", false, 10_000);
        slow.preferred = true;
        let both = [slow.clone(), fast.clone()];
        let mut ch = Chooser::default();
        assert_eq!(ch.choose(&both, mode, 0), Some("wlan0"));
        // the kernel gives every new connection to it, not each second one to the cable
        assert_eq!(
            kernel_metrics(&both, mode, ch.current()),
            vec![("wlan0".to_owned(), 1), ("eth0".to_owned(), 102)]
        );
        // it has no internet: the other one, at once
        slow.no_internet = true;
        assert_eq!(ch.choose(&[slow, fast.clone()], mode, 1), Some("eth0"));
        // a backup carries it only alone, however slow the other is
        fast.backup = true;
        let phone = c("wwan0", true, 2);
        let mut ch = Chooser::default();
        assert_eq!(ch.choose(&[phone, fast.clone()], mode, 0), Some("wwan0"));
        assert_eq!(ch.choose(&[fast], mode, 1), Some("eth0"));
    }

    #[test]
    fn a_better_interface_waits_a_lost_one_is_left_at_once() {
        let mode = Mode::default();
        let mut ch = Chooser::default();
        let wifi = c("wlan0", true, 144);
        let mut cable = c("eth0", false, 1000);
        assert_eq!(
            ch.choose(std::slice::from_ref(&wifi), mode, 0),
            Some("wlan0")
        );
        // the cable comes: better by 20, but only after 10 s
        let both = [wifi.clone(), cable.clone()];
        assert_eq!(ch.choose(&both, mode, 1_000), Some("wlan0"));
        assert_eq!(
            kernel_metrics(&both, mode, ch.current()),
            vec![("wlan0".to_owned(), 45), ("eth0".to_owned(), 46)]
        );
        assert_eq!(ch.choose(&both, mode, 9_000), Some("wlan0"));
        assert_eq!(ch.choose(&both, mode, 11_000), Some("eth0"));
        assert_eq!(
            kernel_metrics(&both, mode, ch.current()),
            vec![("wlan0".to_owned(), 45), ("eth0".to_owned(), 25)]
        );
        // the cable goes: Wi-Fi at once
        cable.usable = false;
        assert_eq!(
            ch.choose(&[wifi.clone(), cable.clone()], mode, 12_000),
            Some("wlan0")
        );
        // back, but its router has no internet: Wi-Fi stays; then Wi-Fi loses it too
        cable.usable = true;
        cable.no_internet = true;
        assert_eq!(
            ch.choose(&[wifi.clone(), cable.clone()], mode, 60_000),
            Some("wlan0")
        );
        assert_eq!(ch.choose(&[], mode, 61_000), None);
        // a difference below ten points changes nothing
        let mut ch = Chooser::default();
        let a = c("eth0", false, 100);
        let b = c("eth1", false, 1000);
        ch.choose(std::slice::from_ref(&a), mode, 0);
        assert_eq!(
            ch.choose(&[a.clone(), b.clone()], mode, 100_000),
            Some("eth0")
        );
        assert_eq!(ch.choose(&[a, b], mode, 200_000), Some("eth1"));
    }

    #[test]
    fn the_one_in_use_without_internet_is_left_for_one_that_has_it() {
        let mode = Mode::default();
        let mut ch = Chooser::default();
        let mut cable = c("eth0", false, 1000);
        let wifi = c("wlan0", true, 144);
        assert_eq!(
            ch.choose(&[cable.clone(), wifi.clone()], mode, 0),
            Some("eth0")
        );
        cable.no_internet = true;
        assert_eq!(ch.choose(&[cable, wifi], mode, 500), Some("wlan0"));
    }
}
