//! Der Zugangspunkt in den Zeilen von `/sys/kernel/ultar/wlan`.

use crate::dev::Wlan;
use alloc::format;
use alloc::string::String;

impl Wlan {
    /// Die Zeilen für `/sys/kernel/ultar/wlan`.
    pub fn host_text(&self) -> String {
        let Some(n) = &self.hosting.net else { return String::new() };
        let now = crate::platform().now_ms();
        let c = &n.count;
        let mut t = format!(
            "state access point channel {} width {} MHz guests {} beacons {}\n\
             guest data in {} out {} refused {} replayed {} full {}\n",
            n.at.channel,
            20u32 << n.at.phy().0,
            n.rooms.len(),
            c.beacons,
            c.received,
            c.sent,
            c.refused,
            c.replayed,
            c.full
        );
        for r in &n.rooms {
            let kind = match (r.guest.ht, r.guest.vht) {
                (_, Some(_)) => "ac",
                (Some(_), None) => "n",
                _ => "legacy",
            };
            t += &format!(
                "guest {} aid {} 802.11{kind} {} signal {} dBm idle {} ms waiting {}\n",
                crate::boot::fmt_mac(&r.guest.mac),
                r.guest.aid,
                if r.open { "open" } else { "signing-in" },
                r.signal,
                now.saturating_sub(r.heard),
                r.data.inflight()
            );
        }
        t
    }
}
