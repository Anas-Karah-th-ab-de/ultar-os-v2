//! Intel-WLAN: die Netzwerkschnittstelle `wlan0` in der Liste der Netzkarten des Kerns – Ethernet-
//! Rahmen hinein und heraus; Zustand und Rahmenweg liegen in `iwl_dev.rs`.

use super::iwl_dev::{BUSY_DROPS, WLAN};
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use ultar_iwl::Mac;

/// Verbindung und Rate, wie sie zuletzt mit der Sperre der Karte gelesen wurden. Ist die Karte
/// belegt (ein anderer Prozessorkern pumpt sie gerade, `iwl_dev::poll`), gilt der letzte Stand:
/// eine belegte Sperre ist keine getrennte Verbindung (sonst nähme der Kern `wlan0` kurz aus der
/// Wegetabelle und finge DHCP neu an, OFFEN-PLAN 4.3m).
static LINKED: AtomicBool = AtomicBool::new(false);
static RATE: AtomicU32 = AtomicU32::new(0);

/// Den Stand der Karte lesen, wenn sie frei ist; sonst bleibt der letzte.
fn look() {
    if let Some(g) = WLAN.try_lock() {
        let ap = g.as_ref().and_then(|w| w.ap.as_ref()).filter(|a| a.authorized);
        // (als Zugangspunkt steht die Verbindung, solange das eigene Netz läuft)
        LINKED.store(ap.is_some() || g.as_ref().is_some_and(|w| w.hosting.on()), Relaxed);
        RATE.store(ap.map_or(0, |a| super::iwl_ht::mode(&a.radio).2), Relaxed);
    }
}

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
        look();
        Some(LINKED.load(Relaxed))
    }
    fn speed_mbit(&self) -> Option<u32> {
        look();
        Some(RATE.load(Relaxed)).filter(|&r| r > 0 && LINKED.load(Relaxed))
    }
    /// Für die Wahl der Standardroute zählt, was ohne gebündelte Rahmen (A-MPDU) netto höchstens
    /// durchgeht, nicht die Rate auf dem Funkkanal: sonst zöge eine 866-Mbit/s-Funkverbindung an
    /// einem 100-Mbit/s-Kabel vorbei, obwohl sie langsamer ist.
    fn metric_mbit(&self) -> Option<u32> {
        self.speed_mbit().map(|m| m.min(54))
    }
    /// The data ring is full until the next poll takes the firmware's reports; a busy lock (the
    /// poll is running) counts as full too – the frame waits for the next round.
    fn tx_full(&self) -> bool {
        WLAN.try_lock().is_none_or(|g| g.as_ref().is_some_and(|w| w.busy()))
    }
    fn wifi_text(&self) -> Option<String> {
        let g = WLAN.try_lock()?;
        if let Some(channel) = g.as_ref()?.hosting.channel() {
            return Some(format!("hotspot=1\nchannel={channel}\n"));
        }
        let Some(ap) = g.as_ref()?.ap.as_ref().filter(|a| a.authorized) else { return Some(String::new()) };
        let (standard, width, mbit) = super::iwl_ht::mode(&ap.radio);
        Some(format!("standard={standard}\nwidth={width}\nchannel={}\nrate={mbit}\n", ap.channel))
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
        if w.busy() {
            // not a refusal: the network layer keeps the frame for its next round (`tx_full`)
            return Err(String::from("tx queue full"));
        }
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
