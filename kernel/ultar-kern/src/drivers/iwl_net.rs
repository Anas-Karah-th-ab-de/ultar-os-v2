//! Intel-WLAN: die Netzwerkschnittstelle `wlan0` in der Liste der Netzkarten des Kerns – Ethernet-
//! Rahmen hinein und heraus; Zustand und Rahmenweg liegen in `iwl_dev.rs`.

use super::iwl_dev::{BUSY_DROPS, WLAN};
use alloc::format;
use alloc::string::String;
use ultar_iwl::Mac;

/// Die Netzwerkschnittstelle `wlan0` in der Liste der Netzkarten des Kerns.
pub struct WlanNet {
    mac: Mac,
}

impl WlanNet {
    pub fn new(mac: Mac) -> WlanNet {
        WlanNet { mac }
    }
}

impl crate::driver::NetDev for WlanNet {
    fn name(&self) -> String {
        String::from("wlan0")
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn driver(&self) -> &'static str {
        "gen-iwl"
    }
    fn link(&self) -> Option<bool> {
        Some(WLAN.try_lock().and_then(|g| g.as_ref().map(|w| w.ap.as_ref().is_some_and(|a| a.authorized))).unwrap_or(false))
    }
    fn speed_mbit(&self) -> Option<u32> {
        let g = WLAN.try_lock()?;
        let ap = g.as_ref()?.ap.as_ref().filter(|a| a.authorized)?;
        Some(ap.radio.ht.map_or(54, |h| h.max_mbit()))
    }
    fn send(&mut self, frame: &[u8]) -> crate::driver::Result<()> {
        // die Netzabfrage hält die Karte nur kurz: einen Moment warten statt den Rahmen zu verlieren
        let end = crate::arch::uptime_ms() + 3;
        let mut g = loop {
            match WLAN.try_lock() {
                Some(g) => break g,
                None if crate::arch::uptime_ms() > end => {
                    BUSY_DROPS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    return Err(String::from("wifi busy"));
                }
                None => crate::arch::pause(),
            }
        };
        let w = g.as_mut().ok_or_else(|| String::from("no wifi"))?;
        let r = w.send_eth(frame, true);
        if let Err(e) = &r {
            w.tx_errors += 1;
            if w.tx_errors <= 5 || w.tx_errors % 100 == 0 {
                let s = format!("tx refused ({}): {e}", w.tx_errors);
                w.note(&s);
            }
        }
        r
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        let mut g = WLAN.try_lock()?;
        let w = g.as_mut()?;
        if w.rx_eth.is_empty() {
            w.pump();
        }
        let f = w.rx_eth.pop_front()?;
        let n = f.len().min(buf.len());
        buf[..n].copy_from_slice(&f[..n]);
        Some(n)
    }
}
