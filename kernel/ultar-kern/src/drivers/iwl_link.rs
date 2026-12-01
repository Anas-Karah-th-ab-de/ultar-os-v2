//! Intel-WLAN: die Verbindung zum Zugangspunkt – Kanal und Link einrichten, offene
//! Authentisierung, Assoziation, Link nach den Werten des Zugangspunkts, Port öffnen, Schlüssel und
//! der Abbau in der Reihenfolge des Linux-Treibers (`iwlmld`). Zustand und Rahmenweg liegen in
//! `iwl_dev.rs`.

use super::iwl_dev::{Ap, Event, Wlan};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_iwl::cmd::{self, Ac, Link};
use ultar_iwl::frame::{self, AssocParams, Bss, Mgmt};
use ultar_iwl::{Band, Mac};

/// Dauer des Sitzungsschutzes für die Anmeldung (TU, wie Linux knapp eine Sekunde).
const SESSION_TU: u32 = 900;
/// Versuche und Wartezeit (ms) je Anmeldeschritt.
const TRIES: usize = 3;
const AUTH_WAIT_MS: u64 = 400;
const ASSOC_WAIT_MS: u64 = 500;

impl Wlan {
    /// Mit dem Zugangspunkt `bssid` verbinden (er muss in der letzten Suche vorkommen).
    pub(super) fn connect(&mut self, bssid: Mac, ssid: &[u8], rsn: Option<&[u8]>) -> Result<(), String> {
        if self.ap.is_some() {
            self.disconnect(3);
        }
        // ein Trennen vor diesem Verbinden ist für den Aufrufer erledigt: sein Ereignis käme sonst nach
        // dem Verbinden an und sähe wie das Ende der neuen Verbindung aus
        self.events.retain(|e| !matches!(e, Event::Disconnected { .. }));
        let bss = self.scan.iter().find(|b| b.bssid == bssid).cloned().ok_or("network not in the scan results")?;
        let s = format!("connect {} channel {} ssid {:?}", super::iwl_boot::fmt_mac(&bssid), bss.channel, core::str::from_utf8(ssid).unwrap_or("?"));
        self.note(&s);
        self.send(cmd::PHY_CONTEXT, &cmd::phy_context(cmd::ADD, bss.channel, Band::of_channel(bss.channel)))?;
        self.ap = Some(Ap::new(&bss));
        let r = self.join(&bss, ssid, rsn);
        if let Err(e) = &r {
            let s = format!("connect failed: {e}");
            self.note(&s);
            self.teardown();
        }
        r
    }

    fn join(&mut self, bss: &Bss, ssid: &[u8], rsn: Option<&[u8]>) -> Result<(), String> {
        let mut l = self.prepare(bss)?;
        self.authenticate(bss.bssid)?;
        self.note("authenticated");
        let (aid, ies) = self.associate(bss, ssid, rsn)?;
        let s = format!("associated, aid {aid}");
        self.note(&s);
        self.associated(bss, &mut l, aid, &ies)?;
        if rsn.is_none() {
            self.authorize()?;
        }
        Ok(())
    }

    /// Link auf den Kanal, Station des Zugangspunkts, Ratensteuerung, Sitzungsschutz, Warteschlangen.
    fn prepare(&mut self, bss: &Bss) -> Result<Link, String> {
        let (cck, ofdm) = bss.basic_rates();
        let mut l = Link::new(self.mac);
        l.phy_id = cmd::PHY_ID;
        l.modify = cmd::link_modify::RATES | cmd::link_modify::QOS | cmd::link_modify::BEACON_TIMING;
        l.cck_rates = cck;
        l.ofdm_rates = if ofdm == 0 { 0x15 } else { ofdm };
        l.ac = [Ac::DEFAULT; 4];
        l.beacon_interval = bss.beacon_interval as u32;
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::MODIFY, &l))?;
        l.modify = cmd::link_modify::ACTIVE;
        l.active = true;
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::MODIFY, &l))?;
        if let Some(a) = self.ap.as_mut() {
            a.link = Some(l);
        }
        self.send(cmd::STA_CONFIG, &cmd::sta_config(bss.bssid, false))?;
        self.send(cmd::TLC_CONFIG, &cmd::tlc_config_legacy(cmd::legacy_rates(Band::of_channel(bss.channel))))?;
        self.send(cmd::SESSION_PROTECTION, &cmd::session_protection(cmd::ADD, SESSION_TU))?;
        if let Some(a) = self.ap.as_mut() {
            a.station = true;
            a.session = true;
        }
        self.add_queue(false)?;
        self.add_queue(true)?;
        Ok(l)
    }

    /// Offene Authentisierung, bis zu drei Versuche.
    fn authenticate(&mut self, bssid: Mac) -> Result<(), String> {
        for _ in 0..TRIES {
            let seq = self.next_seq();
            self.tx_mgmt(&frame::auth_open(bssid, self.mac, seq))?;
            match self.await_mgmt(AUTH_WAIT_MS, |g| matches!(g, Mgmt::Auth { from, transaction: 2, .. } if *from == bssid)) {
                Some(Mgmt::Auth { status: 0, .. }) => return Ok(()),
                Some(Mgmt::Auth { status, .. }) => return Err(format!("authentication refused, status {status}")),
                _ => {}
            }
        }
        Err(String::from("no answer to authentication"))
    }

    /// Assoziation, bis zu drei Versuche: die Kennung und die Elemente der Antwort.
    fn associate(&mut self, bss: &Bss, ssid: &[u8], rsn: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
        let wmm = frame::wmm_parameters(&bss.ies).is_some();
        let p = AssocParams { ssid, channel: bss.channel, rsn, wmm, short_slot: bss.capability & 0x0400 != 0 };
        let bssid = bss.bssid;
        for _ in 0..TRIES {
            let seq = self.next_seq();
            self.tx_mgmt(&frame::assoc_request(bssid, self.mac, seq, &p))?;
            match self.await_mgmt(ASSOC_WAIT_MS, |g| matches!(g, Mgmt::AssocResp { from, .. } if *from == bssid)) {
                Some(Mgmt::AssocResp { status: 0, aid, ies, .. }) => return Ok((aid, ies)),
                Some(Mgmt::AssocResp { status, .. }) => return Err(format!("association refused, status {status}")),
                _ => {}
            }
        }
        Err(String::from("no answer to association"))
    }

    /// Nach der Assoziation: MAC, Link (Raten, Schutz, EDCA, Bakenabstand), Multicast, Sitzungsschutz.
    fn associated(&mut self, bss: &Bss, l: &mut Link, aid: u16, ies: &[u8]) -> Result<(), String> {
        let edca = frame::wmm_parameters(ies).or(frame::wmm_parameters(&bss.ies)).and_then(frame::wmm_edca);
        l.modify = cmd::link_modify::RATES
            | cmd::link_modify::PROTECT
            | cmd::link_modify::QOS
            | cmd::link_modify::BEACON_TIMING
            | cmd::link_modify::BSS_COLOR_DISABLE;
        l.short_slot = Band::of_channel(bss.channel) == Band::B5 || bss.capability & 0x0400 != 0;
        l.qos_flags = edca.is_some() as u32;
        l.ac = edca.unwrap_or([Ac::DEFAULT; 4]);
        l.dtim_interval = bss.beacon_interval as u32 * bss.dtim_period() as u32;
        l.flags = cmd::LINK_FLAG_BSS_COLOR_DIS;
        self.send(cmd::MAC_CONFIG, &cmd::mac_config(cmd::MODIFY, self.mac, cmd::FILTER_ACCEPT_GRP, Some(cmd::MacAssoc { aid })))?;
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::MODIFY, l))?;
        if let Some(a) = self.ap.as_mut() {
            a.link = Some(*l);
        }
        self.send(cmd::MCAST_FILTER, &cmd::mcast_pass_all(bss.bssid))?;
        // der Sitzungsschutz kann schon abgelaufen sein (Meldung); ein zweites Entfernen stürzt die Firmware
        self.pump();
        if self.ap.as_ref().is_some_and(|a| a.session) {
            self.send(cmd::SESSION_PROTECTION, &cmd::session_protection(cmd::REMOVE, 0))?;
            if let Some(a) = self.ap.as_mut() {
                a.session = false;
            }
        }
        Ok(())
    }

    /// Den Port öffnen: Datenverkehr frei (bei WPA nach dem Handschlag).
    pub(super) fn authorize(&mut self) -> Result<(), String> {
        let bssid = self.ap.as_ref().map(|a| a.bssid).ok_or("not connected")?;
        self.send(cmd::STA_CONFIG, &cmd::sta_config(bssid, true))?;
        if let Some(a) = self.ap.as_mut() {
            a.authorized = true;
        }
        super::iwl_dev::healthy();
        self.note("port open");
        Ok(())
    }

    /// Einen CCMP-Schlüssel in die Karte: paarweise (`group == false`) oder für die Gruppe mit `idx`.
    pub(super) fn install_key(&mut self, group: bool, idx: u8, key: &[u8], rsc: u64) -> Result<(), String> {
        let k: &[u8; 16] = key.try_into().map_err(|_| String::from("only CCMP-128 keys"))?;
        let id = if group { idx as u32 } else { 0 };
        self.send(cmd::SEC_KEY, &cmd::sec_key_add(id, group, k, rsc))?;
        if let Some(a) = self.ap.as_mut() {
            if !group {
                a.pairwise = true;
            } else if !a.group_keys.contains(&idx) {
                a.group_keys.push(idx);
            }
        }
        let s = format!("{} key {idx} installed", if group { "group" } else { "pairwise" });
        self.note(&s);
        Ok(())
    }

    /// Station, Schlüssel, Warteschlangen, Link und Kanal in der Firmware abbauen (ohne Rahmen an den
    /// Zugangspunkt) – in der Reihenfolge des Linux-Treibers: Warteschlangen leeren, MAC nicht mehr
    /// assoziiert, Schlüssel, Warteschlangen und Station entfernen, Link stilllegen, entfernen und neu
    /// anlegen, Kanal entfernen. Danach ist die Karte wie nach `configure`.
    pub(super) fn teardown(&mut self) {
        let Some(ap) = self.ap.take() else { return };
        for (id, p) in teardown_steps(&ap, self.mac) {
            if let Err(e) = self.send(id, &p) {
                let s = format!("teardown {:#x}/{:#x}: {e}", id.0, id.1);
                self.note(&s);
            }
        }
        self.rx_eth.clear();
        self.mgmt_in.clear();
        self.note("link down");
    }

    /// Verbindung trennen: Abmeldung an den Zugangspunkt, dann abbauen.
    pub(super) fn disconnect(&mut self, reason: u16) {
        let Some(bssid) = self.ap.as_ref().map(|a| a.bssid) else { return };
        let seq = self.next_seq();
        let mut f = frame::auth_open(bssid, self.mac, seq);
        f[0] = 0xc0; // Deauthentisierung
        f.truncate(24);
        f.extend_from_slice(&reason.to_le_bytes());
        let _ = self.tx_mgmt(&f);
        let end = crate::arch::uptime_ms() + 30;
        while crate::arch::uptime_ms() < end {
            self.pump();
        }
        self.teardown();
        self.events.push_back(Event::Disconnected { reason, by_ap: false });
    }
}

/// Die Befehle des Abbaus für den Zustand `ap`.
fn teardown_steps(ap: &Ap, mac: Mac) -> Vec<(cmd::Id, Vec<u8>)> {
    let mask = 1u32 << cmd::AP_STA_ID;
    let mut steps = Vec::new();
    if ap.session {
        steps.push((cmd::SESSION_PROTECTION, cmd::session_protection(cmd::REMOVE, 0)));
    }
    if ap.station {
        steps.push((cmd::TX_FLUSH, cmd::tx_flush()));
    }
    steps.push((cmd::MAC_CONFIG, cmd::mac_config(cmd::MODIFY, mac, cmd::FILTER_ACCEPT_GRP | cmd::FILTER_ACCEPT_BEACON, None)));
    if ap.station {
        if ap.pairwise {
            steps.push((cmd::SEC_KEY, cmd::sec_key_remove(0, false)));
        }
        steps.push((cmd::TX_FLUSH, cmd::tx_flush()));
        steps.push((cmd::SCD_QUEUE_CONFIG, cmd::scd_queue_remove(mask, 0)));
        steps.push((cmd::SCD_QUEUE_CONFIG, cmd::scd_queue_remove(mask, cmd::MGMT_TID)));
        for idx in &ap.group_keys {
            steps.push((cmd::SEC_KEY, cmd::sec_key_remove(*idx as u32, true)));
        }
        steps.push((cmd::STA_REMOVE, cmd::sta_remove()));
    }
    if let Some(mut l) = ap.link {
        l.modify = cmd::link_modify::ACTIVE;
        l.active = false;
        steps.push((cmd::LINK_CONFIG, cmd::link_config(cmd::MODIFY, &l)));
    }
    steps.push((cmd::LINK_CONFIG, cmd::link_remove()));
    steps.push((cmd::LINK_CONFIG, cmd::link_config(cmd::ADD, &Link::new(mac))));
    steps.push((cmd::PHY_CONTEXT, cmd::phy_context(cmd::REMOVE, ap.channel, Band::of_channel(ap.channel))));
    steps
}
