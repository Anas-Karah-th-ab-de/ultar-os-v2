//! Intel-WLAN: 802.11n („Wi-Fi 4“) und 802.11ac („Wi-Fi 5“) – was der Zugangspunkt bietet, Station,
//! Funkkanal und Ratensteuerung nach der Assoziation, abgelehnte Block-Ack-Sitzungen. Die Breite
//! 20 oder 40 MHz steht schon mit dem Funkkanal fest (`iwl_link.rs`); auf 80 MHz wird er erst
//! verbreitert, wenn die Assoziationsantwort 802.11ac bestätigt (so auch Linux in der Aufzeichnung).
//! 802.11ax (HE) wird nicht angekündigt.

use super::iwl_dev::{Radio, Wlan};
use alloc::format;
use alloc::string::String;
use spin::Mutex;
use ultar_iwl::frame::{self, Bss};
use ultar_iwl::ht::{self, cap, HtPeer, Width};
use ultar_iwl::vht::{self, Trust, VhtPeer};
use ultar_iwl::{cmd, Band, Mac};

/// Ob die nächste Verbindung 802.11ac nutzen darf: nach einer Verbindung damit, die nie Daten trug,
/// geht ein Versuch ohne; klappt der, bleibt 802.11ac bis zum nächsten Start aus.
static VHT: Mutex<Trust> = Mutex::new(Trust::Try);
/// So lange muss ein offener Port ohne einen einzigen empfangenen Datenrahmen bestehen, bevor das
/// als „trägt keine Daten“ zählt.
const SILENT_MS: u64 = 8000;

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

/// 802.11ac eines Zugangspunkts aus der Suche: nur im 5-GHz-Band und nur zusammen mit 802.11n.
/// Der zweite Wert: geboten, aber nach einem gescheiterten Versuch zurückgehalten.
pub(super) fn offered_vht(bss: &Bss, ht: Option<&HtPeer>) -> (Option<VhtPeer>, bool) {
    let found = ht.filter(|_| Band::of_channel(bss.channel) == Band::B5).and_then(|_| VhtPeer::parse(&bss.ies, bss.channel));
    match (found, *VHT.lock()) {
        (Some(v), Trust::Try) => (Some(v), false),
        (Some(_), _) => (None, true),
        (None, _) => (None, false),
    }
}

fn mhz(w: Width) -> u32 {
    match w {
        Width::W20 => 20,
        Width::W40 => 40,
        Width::W80 => 80,
    }
}

/// Standard der Verbindung („ac“, „n“, „legacy“ für 802.11a/g), Kanalbreite in MHz und höchste
/// Rate in Mbit/s.
pub(super) fn mode(r: &Radio) -> (&'static str, u32, u32) {
    match (r.ht, r.vht) {
        (Some(h), Some(v)) => ("ac", mhz(v.width(&h)), v.max_mbit(&h)),
        (Some(h), None) => ("n", mhz(h.width()), h.max_mbit()),
        _ => ("legacy", 20, 54),
    }
}

impl Wlan {
    /// Nach der Assoziation: bestätigt die Antwort 802.11n, gehen Station und Ratensteuerung auf
    /// die HT-Raten; bestätigt sie auch 802.11ac, wird der Funkkanal auf 80 MHz verbreitert (wenn
    /// der Zugangspunkt so breit sendet) und die Ratensteuerung nimmt die VHT-Raten. Sonst bleibt
    /// es bei den alten Raten; die Breite 20/40 MHz bleibt die des Funkkanals.
    pub(super) fn ht_associated(&mut self, ies: &[u8]) -> Result<Option<HtPeer>, String> {
        let Some(ap) = self.ap.as_mut() else { return Ok(None) };
        let Some(planned) = ap.radio.ht else { return Ok(None) };
        let Some(mut p) = HtPeer::parse(ies) else {
            ap.radio.ht = None;
            ap.radio.vht = None;
            return Ok(None);
        };
        p.secondary = planned.secondary;
        p.cap = (p.cap & !cap::WIDTH_40) | (planned.cap & cap::WIDTH_40);
        ap.radio.ht = Some(p);
        // die Lage des 80-MHz-Blocks bleibt die aus der Bake, mit der die Verbindung geplant wurde
        let vht = ap.radio.vht.and_then(|plan| VhtPeer::parse(ies, ap.channel).map(|v| VhtPeer { centre: plan.centre, ..v }));
        ap.radio.vht = vht;
        let (bssid, channel, band) = (ap.bssid, ap.channel, Band::of_channel(ap.channel));
        let non_ht = cmd::legacy_rates(band);
        let tlc = match vht {
            Some(v) => {
                let width = v.width(&p);
                if width == Width::W80 {
                    let pos = v.ctrl_pos(channel);
                    self.send(cmd::PHY_CONTEXT, &cmd::phy_context(cmd::MODIFY, channel, band, width as u8, pos))?;
                    if let Some(a) = self.ap.as_mut() {
                        a.radio.phy = (width as u8, pos);
                    }
                }
                vht::tlc_config(&p, &v, non_ht)
            }
            None => ht::tlc_config(&p, non_ht),
        };
        self.send(cmd::STA_CONFIG, &cmd::sta_config(bssid, true, Some(&p)))?;
        self.send(cmd::TLC_CONFIG, &tlc)?;
        let (standard, width, mbit) = self.ap.as_ref().map_or(("n", 20, 0), |a| mode(&a.radio));
        let s = format!("802.11{standard}, {width} MHz, up to {mbit} Mbit/s");
        self.note(&s);
        Ok(Some(p))
    }

    /// Am Ende einer Verbindung: hat sie mit 802.11ac nie Daten getragen, geht der nächste Versuch
    /// ohne; trägt der, bleibt 802.11ac bis zum nächsten Start aus (`Trust`).
    pub(super) fn vht_verdict(&mut self, r: &Radio) {
        let worked = match r.opened_at {
            None => Some(false),
            Some(_) if r.rx_open > 0 => Some(true),
            Some(t) if crate::arch::uptime_ms() >= t + SILENT_MS => Some(false),
            Some(_) => None,
        };
        let (old, new) = {
            let mut g = VHT.lock();
            let old = *g;
            *g = old.after(r.vht.is_some(), r.vht_skipped, worked);
            (old, *g)
        };
        if new != old {
            self.note(match new {
                Trust::SkipOnce => "802.11ac: connection carried no data, next attempt without it",
                Trust::Off => "802.11ac: off until restart (the connection works without it)",
                Trust::Try => "802.11ac: will be tried again",
            });
        }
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
