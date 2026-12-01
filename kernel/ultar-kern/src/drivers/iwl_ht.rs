//! Intel-WLAN: 802.11n („Wi-Fi 4“) – was der Zugangspunkt bietet, Station und Ratensteuerung nach der
//! Assoziation, abgelehnte Block-Ack-Sitzungen. Die Kanalbreite (20 oder 40 MHz) steht schon mit
//! dem Funkkanal fest (`iwl_link.rs`).

use super::iwl_dev::Wlan;
use alloc::format;
use alloc::string::String;
use ultar_iwl::frame::{self, Bss};
use ultar_iwl::ht::{self, cap, HtPeer, Width};
use ultar_iwl::{cmd, Band, Mac};

/// 802.11n eines Zugangspunkts aus der Suche – nur mit WMM (HT-Raten tragen nur QoS-Datenrahmen).
/// 40 MHz gilt im 5-GHz-Band (am Gerät geprüft, Kanal 36); im 2,4-GHz-Band, wo sich breite Kanäle
/// mit den Nachbarn überlappen und es an keinem Zugangspunkt geprüft ist, nur mit der
/// Entwickler-Datei `wlan-40mhz`.
pub(super) fn offered(bss: &Bss) -> Option<HtPeer> {
    frame::wmm_parameters(&bss.ies)?;
    let mut p = HtPeer::parse(&bss.ies)?;
    let forced = super::gen_iwl::WIDE.load(core::sync::atomic::Ordering::Relaxed);
    if !forced && Band::of_channel(bss.channel) != Band::B5 {
        p.secondary = 0;
    }
    Some(p)
}

impl Wlan {
    /// Nach der Assoziation: bestätigt die Antwort 802.11n, gehen Station und Ratensteuerung auf
    /// die HT-Raten; sonst bleibt es bei den alten. Die Breite bleibt die des Funkkanals.
    pub(super) fn ht_associated(&mut self, ies: &[u8]) -> Result<Option<HtPeer>, String> {
        let Some(ap) = self.ap.as_mut() else { return Ok(None) };
        let Some(planned) = ap.radio.ht else { return Ok(None) };
        let Some(mut p) = HtPeer::parse(ies) else {
            ap.radio.ht = None;
            return Ok(None);
        };
        p.secondary = planned.secondary;
        p.cap = (p.cap & !cap::WIDTH_40) | (planned.cap & cap::WIDTH_40);
        ap.radio.ht = Some(p);
        let (bssid, band) = (ap.bssid, Band::of_channel(ap.channel));
        self.send(cmd::STA_CONFIG, &cmd::sta_config(bssid, true, Some(&p)))?;
        self.send(cmd::TLC_CONFIG, &ht::tlc_config(&p, cmd::legacy_rates(band)))?;
        let s = format!("802.11n, {} MHz, up to {} Mbit/s", if p.width() == Width::W40 { 40 } else { 20 }, p.max_mbit());
        self.note(&s);
        Ok(Some(p))
    }

    /// Eine Block-Ack-Sitzung, die der Zugangspunkt öffnen will, ablehnen: er sendet dann weiter
    /// Rahmen für Rahmen (das Umordnen gebündelter Rahmen gibt es hier noch nicht).
    pub(super) fn decline_block_ack(&mut self, bssid: Mac, body: &[u8], protected: bool) {
        if let Some(request) = ht::addba_request(body) {
            let seq = self.next_seq();
            let _ = self.tx_mgmt(&ht::addba_decline(bssid, self.mac, seq, protected, request));
            self.note("block ack session declined");
        }
    }
}
