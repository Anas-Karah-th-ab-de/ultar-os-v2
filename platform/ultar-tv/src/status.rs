//! The status in the home screen's corner: the time and whether the box is online.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_hal_linux::net::Interfaces;

/// The setting of the time zone (as the desktop and the lock screen read it).
pub const ZONE: &str = "datetime.timezone.name";

/// What the corner shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    /// `HH:MM`, local time.
    pub time: String,
    /// An interface besides loopback is up.
    pub online: bool,
}

impl Status {
    /// Now, in the time `zone` (`Asia/Damascus` …), with the interfaces below `root`.
    pub fn read(zone: &str, root: &Path) -> Status {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        Status {
            time: clock(now, ultar_i18n::tz::offset(zone, now)),
            online: online(root),
        }
    }
}

/// `HH:MM` of `unix_s` in a zone `offset_s` seconds east of UTC (digits 0–9 in every
/// language, as the desktop's clock).
pub fn clock(unix_s: i64, offset_s: i32) -> String {
    let local = unix_s
        .saturating_add(i64::from(offset_s))
        .rem_euclid(86_400);
    format!("{:02}:{:02}", local / 3600, (local % 3600) / 60)
}

/// Online: an Ethernet or Wi-Fi interface below `root` (`/` on the box) is up with a carrier,
/// as the HAL reads the kernel's interfaces.
pub fn online(root: &Path) -> bool {
    Interfaces::new(root).list().iter().any(|i| i.up)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_shows_local_hours_and_minutes() {
        // 2026-12-11 15:57:48 UTC
        let t = 1_797_004_668;
        assert_eq!(clock(t, 0), "15:57");
        assert_eq!(clock(t, 3 * 3600), "18:57");
        assert_eq!(clock(t, 10 * 3600), "01:57", "past midnight");
        assert_eq!(clock(0, -3600), "23:00", "before the epoch's day");
    }

    #[test]
    fn online_is_an_interface_up_with_a_carrier() {
        let root = std::env::temp_dir().join(format!("ultar-tv-net-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let iface = |name: &str, kind: &str, state: &str, carrier: &str| {
            let p = root.join("sys/class/net").join(name);
            std::fs::create_dir_all(&p).unwrap();
            for (file, value) in [("type", kind), ("operstate", state), ("carrier", carrier)] {
                std::fs::write(p.join(file), format!("{value}\n")).unwrap();
            }
        };
        assert!(!online(&root), "no interfaces");
        iface("lo", "772", "unknown", "1");
        iface("wlan0", "1", "dormant", "0");
        assert!(!online(&root), "loopback and a WLAN not associated");
        iface("wlan0", "1", "up", "1");
        assert!(online(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
