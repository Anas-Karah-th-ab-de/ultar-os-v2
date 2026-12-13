//! Intel-WLAN: Entwickler-Steuerung über `/sys/kernel/ultar/wlan` (Netzsuche, Verbinden ohne
//! `netd`, Trennen, Ping über `wlan0`). Für Prüfungen am Gerät; im Betrieb steuert `netd` über
//! nl80211 (`genl.rs`).

use super::iwl_dev::{connect, disconnect, scan, with};
use alloc::format;
use alloc::string::String;
use ultar_iwl::Mac;

/// Entwickler-Steuerung über `/sys/kernel/ultar/wlan` (Rechte: Netz verwalten):
/// `scan`, `connect <bssid> <ssid> [wpa2]`, `disconnect`, `ping <a.b.c.d>`. Im Betrieb steuert
/// `netd` über nl80211.
pub fn control(text: &str) -> Result<(), i64> {
    const EINVAL: i64 = -22;
    const EIO: i64 = -5;
    let mut it = text.split_whitespace();
    let r = match it.next() {
        Some("scan") => scan(),
        Some("connect") => {
            let bssid = it.next().and_then(parse_mac).ok_or(EINVAL)?;
            let ssid = it.next().ok_or(EINVAL)?;
            let rsn: Option<&[u8]> = (it.next() == Some("wpa2")).then_some(&RSN_WPA2_PSK[..]);
            connect(bssid, ssid.as_bytes(), rsn)
        }
        Some("disconnect") => {
            disconnect(3);
            Ok(())
        }
        Some("ping") => {
            // Erreichbarkeit über wlan0 prüfen (auch wenn eine andere Karte die aktive ist)
            let dst = it.next().and_then(crate::net::parse_ip).ok_or(EINVAL)?;
            let n = crate::driver::NET
                .lock()
                .iter()
                .position(|d| d.name() == "wlan0")
                .ok_or(EINVAL)?;
            let r = crate::net::ping(n, dst);
            let s = match r {
                Some(us) => format!(
                    "ping {}.{}.{}.{} over wlan0: answer after {us} ms",
                    dst[0], dst[1], dst[2], dst[3]
                ),
                None => format!(
                    "ping {}.{}.{}.{} over wlan0: no answer",
                    dst[0], dst[1], dst[2], dst[3]
                ),
            };
            crate::kprintln!("[wlan] {s}");
            with(|w| w.note(&s));
            r.map(|_| ()).ok_or_else(|| String::from("no answer"))
        }
        _ => return Err(EINVAL),
    };
    r.map_err(|e| {
        crate::kprintln!("[wlan] {e}");
        EIO
    })
}

/// RSN-Element einer WPA2-Personal-Station: CCMP für Gruppe und Paar, PSK.
const RSN_WPA2_PSK: [u8; 22] = [
    48, 20, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2, 0, 0,
];

fn parse_mac(s: &str) -> Option<Mac> {
    let mut m = [0u8; 6];
    let mut parts = s.split(':');
    for b in m.iter_mut() {
        *b = u8::from_str_radix(parts.next()?, 16).ok()?;
    }
    parts.next().is_none().then_some(m)
}
