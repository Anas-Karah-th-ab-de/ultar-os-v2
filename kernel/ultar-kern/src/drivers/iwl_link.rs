//! Intel-WLAN: die Verbindung zum Zugangspunkt – Kanal und Link einrichten, offene
//! Authentisierung, Assoziation, Link nach den Werten des Zugangspunkts, Port öffnen, Schlüssel und
//! der Abbau in der Reihenfolge des Linux-Treibers (`iwlmld`). Zustand und Rahmenweg liegen in
//! `iwl_dev.rs`.

use super::iwl_dev::{Ap, Event, Wlan};
use super::iwl_keys::GroupKey;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_iwl::cmd::{self, Ac, KeyKind, Link};
use ultar_iwl::frame::{self, AssocParams, Bss, Mgmt};
use ultar_iwl::{rx, Band, Mac};

/// Dauer des Sitzungsschutzes für die Anmeldung (TU, wie Linux knapp eine Sekunde).
const SESSION_TU: u32 = 900;
/// Versuche und Wartezeit (ms) je Anmeldeschritt.
const TRIES: usize = 3;
const AUTH_WAIT_MS: u64 = 400;
const ASSOC_WAIT_MS: u64 = 500;
/// Zusätzliche Assoziationsversuche nach „später erneut“.
const COMEBACKS: usize = 3;
/// Frist für die Antwort auf die eigene SA Query.
const SA_QUERY_MS: u64 = 1000;
/// Status „Assoziation vorläufig abgelehnt, später erneut“.
const STATUS_TRY_LATER: u16 = 30;
/// Längste Wartezeit vor dem nächsten Assoziationsversuch.
const COMEBACK_MAX_MS: u64 = 1500;

/// Die Wartezeit aus dem Element „Timeout Interval“ (Art 3, in Zeiteinheiten zu 1024 µs).
fn comeback_ms(ies: &[u8]) -> u64 {
    let tu = frame::element(ies, 56)
        .filter(|b| b.len() >= 5 && b[0] == 3)
        .map_or(1000, |b| {
            u32::from_le_bytes([b[1], b[2], b[3], b[4]]) as u64
        });
    (tu * 1024 / 1000 + 50).min(COMEBACK_MAX_MS)
}
/// Längstes Warten auf den Beginn des Sitzungsschutzes.
const ON_CHANNEL_WAIT_MS: u64 = 300;

impl Wlan {
    /// Mit dem Zugangspunkt `bssid` verbinden (er muss in der letzten Suche vorkommen), mit offener
    /// Authentisierung.
    pub(super) fn connect(
        &mut self,
        bssid: Mac,
        ssid: &[u8],
        rsn: Option<&[u8]>,
    ) -> Result<(), String> {
        self.begin(bssid)?;
        let r = self.authenticate(bssid).and_then(|()| {
            self.note("authenticated");
            self.finish(ssid, rsn)
        });
        self.or_teardown(r)
    }

    /// Kanal, Link, Station und Warteschlangen für `bssid` einrichten (eine alte Verbindung endet).
    fn begin(&mut self, bssid: Mac) -> Result<(), String> {
        if self.ap.is_some() {
            self.disconnect(3);
        }
        // ein Trennen vor diesem Verbinden ist für den Aufrufer erledigt: sein Ereignis käme sonst nach
        // dem Verbinden an und sähe wie das Ende der neuen Verbindung aus
        self.events
            .retain(|e| !matches!(e, Event::Disconnected { .. }));
        let bss = self
            .scan
            .iter()
            .find(|b| b.bssid == bssid)
            .cloned()
            .ok_or("network not in the scan results")?;
        let s = format!(
            "connect {} channel {} ssid {:?}",
            super::iwl_boot::fmt_mac(&bssid),
            bss.channel,
            core::str::from_utf8(bss.ssid()).unwrap_or("?")
        );
        self.note(&s);
        let ht = super::iwl_ht::offered(&bss);
        let (vht, vht_skipped) = super::iwl_ht::offered_vht(&bss, ht.as_ref());
        let phy = ht.map_or((0, 0), |h| (h.width() as u8, h.ctrl_pos()));
        self.send(
            cmd::PHY_CONTEXT,
            &cmd::phy_context(
                cmd::ADD,
                bss.channel,
                Band::of_channel(bss.channel),
                phy.0,
                phy.1,
            ),
        )?;
        self.ap = Some(Ap {
            radio: super::iwl_dev::Radio {
                ht,
                vht,
                vht_skipped,
                phy,
                ..Default::default()
            },
            ..Ap::new(&bss)
        });
        let r = self.prepare(&bss);
        self.or_teardown(r)
    }

    /// Ein Fehler beim Verbinden baut ab, was schon eingerichtet ist.
    fn or_teardown(&mut self, r: Result<(), String>) -> Result<(), String> {
        if let Err(e) = &r {
            let s = format!("connect failed: {e}");
            self.note(&s);
            self.teardown();
        }
        r
    }

    /// Nach der Authentisierung: Assoziation, Link nach den Werten des Zugangspunkts, bei einem
    /// offenen Netz gleich den Port öffnen.
    fn finish(&mut self, ssid: &[u8], rsn: Option<&[u8]>) -> Result<(), String> {
        let bss = self
            .ap
            .as_ref()
            .map(|a| a.bss.clone())
            .ok_or("not connected")?;
        let (aid, ies) = self.associate(&bss, ssid, rsn)?;
        let s = format!("associated, aid {aid}");
        self.note(&s);
        if let Some(a) = self.ap.as_mut() {
            a.associated = true;
        }
        self.associated(&bss, aid, &ies)?;
        if rsn.is_none() {
            self.authorize()?;
        }
        Ok(())
    }

    /// Einen Authentisierungsrahmen senden, den `netd` gebaut hat (SAE). Der erste für einen
    /// Zugangspunkt richtet die Verbindung ein; die Antworten gehen als Ereignis hinauf.
    pub(super) fn auth_frame(
        &mut self,
        bssid: Mac,
        algorithm: u16,
        transaction: u16,
        status: u16,
        body: &[u8],
    ) -> Result<(), String> {
        if !self
            .ap
            .as_ref()
            .is_some_and(|a| a.bssid == bssid && a.external_auth && !a.authorized)
        {
            self.begin(bssid)?;
            if let Some(a) = self.ap.as_mut() {
                a.external_auth = true;
            }
        }
        let r = self.air_time().and_then(|()| {
            let seq = self.next_seq();
            self.tx_mgmt(&frame::auth(
                bssid,
                self.mac,
                seq,
                algorithm,
                transaction,
                status,
                body,
            ))
        });
        self.or_teardown(r)
    }

    /// Nach der Authentisierung durch `netd`: assoziieren. `mfp`: Verwaltungsrahmen werden geschützt.
    pub(super) fn associate_after_auth(
        &mut self,
        bssid: Mac,
        ssid: &[u8],
        rsn: Option<&[u8]>,
        mfp: bool,
    ) -> Result<(), String> {
        match self
            .ap
            .as_mut()
            .filter(|a| a.bssid == bssid && a.external_auth)
        {
            Some(a) => a.mfp.on = mfp,
            None => return Err(String::from("not authenticated with this access point")),
        }
        let r = self.finish(ssid, rsn);
        self.or_teardown(r)
    }

    /// Ein Verwaltungsrahmen (kein Bakeninhalt) an uns: Antworten der Anmeldung, Abmeldung, SA Query.
    pub(super) fn mgmt_frame(&mut self, m: &rx::Mpdu<'_>) {
        if m.header.get(4..10) != Some(&self.mac[..]) {
            return;
        }
        let Some(ap) = self.ap.as_ref() else { return };
        let (bssid, pmf_on, associated, ap_pmf) = (
            ap.bssid,
            ap.mfp.on && ap.authorized,
            ap.associated,
            ap.mfp.on,
        );
        let st = m.frame_control() & 0x00fc;
        if st == frame::FC_AUTH && ap.external_auth && !ap.authorized {
            self.events
                .push_back(Event::AuthFrame { frame: m.to_vec() });
            return;
        }
        if st == frame::FC_ACTION {
            // SA Query: der Zugangspunkt prüft, ob die Verbindung noch besteht (nur geschützt)
            if let Some(id) = frame::sa_query_request(m.body).filter(|_| pmf_on && m.decrypted) {
                let seq = self.next_seq();
                let _ = self.tx_mgmt(&frame::sa_query_response(bssid, self.mac, seq, id));
            } else if let Some(id) =
                frame::sa_query_answer(m.body).filter(|_| pmf_on && m.decrypted)
            {
                // der Zugangspunkt kennt die Verbindung noch: die ungeschützte Abmeldung war gefälscht
                if let Some(a) = self
                    .ap
                    .as_mut()
                    .filter(|a| a.mfp.sa_query.is_some_and(|q| q.0 == id))
                {
                    a.mfp.sa_query = None;
                }
            } else if !ap_pmf || m.decrypted {
                self.block_ack_action(bssid, m.body, ap_pmf);
            }
            return;
        }
        match frame::parse_mgmt(&m.to_vec()) {
            // mit Schutz zählt nur eine verschlüsselte Abmeldung (sonst könnte jeder die Verbindung trennen)
            // vor der Assoziation ist „Rahmen von nicht angemeldeter Station“ (6/7) die Antwort auf
            // Reste der vorigen Verbindung, nicht das Ende der neuen Anmeldung
            Some(Mgmt::Leave { reason: 6 | 7, .. }) if !associated => {}
            Some(Mgmt::Leave { from, reason }) if from == bssid && (!pmf_on || m.decrypted) => {
                let s = format!("left by access point, reason {reason}");
                self.note(&s);
                self.teardown();
                self.events.push_back(Event::Disconnected {
                    reason,
                    by_ap: true,
                });
            }
            // ungeschützt trotz Schutz: nachfragen statt glauben (SA Query); bleibt die Antwort aus,
            // hat der Zugangspunkt die Verbindung wirklich verloren (etwa nach seinem Neustart)
            Some(Mgmt::Leave { from, .. }) if from == bssid => self.sa_query_start(bssid),
            Some(Mgmt::Leave { .. }) | None => {}
            Some(g) => self.mgmt_in.push_back(g),
        }
    }

    /// Link auf den Kanal, Station des Zugangspunkts, Ratensteuerung, Sitzungsschutz, Warteschlangen.
    fn prepare(&mut self, bss: &Bss) -> Result<(), String> {
        let (cck, ofdm) = bss.basic_rates();
        let mut l = Link::new(self.mac);
        l.phy_id = cmd::PHY_ID;
        l.modify =
            cmd::link_modify::RATES | cmd::link_modify::QOS | cmd::link_modify::BEACON_TIMING;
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
        self.send(cmd::STA_CONFIG, &cmd::sta_config(bss.bssid, true, None))?;
        self.send(
            cmd::TLC_CONFIG,
            &cmd::tlc_config_legacy(cmd::legacy_rates(Band::of_channel(bss.channel))),
        )?;
        self.send(
            cmd::SESSION_PROTECTION,
            &cmd::session_protection(cmd::ADD, SESSION_TU),
        )?;
        if let Some(a) = self.ap.as_mut() {
            a.station = true;
            a.session = true;
        }
        self.add_queue(false)?;
        self.add_queue(true)?;
        self.air_time()
    }

    /// Vor jedem Rahmen der Anmeldung (wie Linux): der Funk muss auf dem Kanal des Zugangspunkts
    /// stehen – ein laufender Sitzungsschutz, sonst ein neuer (er kann abgelaufen oder von der
    /// Firmware nicht eingeplant worden sein, etwa gleich nach einer Suche). Ohne das geht die
    /// Antwort des Zugangspunkts ins Leere.
    fn air_time(&mut self) -> Result<(), String> {
        for _ in 0..TRIES {
            let (session, on_channel) = self
                .ap
                .as_ref()
                .map_or((false, false), |a| (a.session, a.on_channel));
            if session && on_channel {
                return Ok(());
            }
            if !session {
                self.send(
                    cmd::SESSION_PROTECTION,
                    &cmd::session_protection(cmd::ADD, SESSION_TU),
                )?;
                if let Some(a) = self.ap.as_mut() {
                    a.session = true;
                }
            }
            let end = crate::arch::uptime_ms() + ON_CHANNEL_WAIT_MS;
            while self.ap.as_ref().is_some_and(|a| a.session && !a.on_channel)
                && crate::arch::uptime_ms() < end
            {
                self.pump();
                crate::arch::pause();
            }
        }
        self.note("no air time on the channel yet");
        Ok(())
    }

    /// Offene Authentisierung, bis zu drei Versuche.
    fn authenticate(&mut self, bssid: Mac) -> Result<(), String> {
        for _ in 0..TRIES {
            self.air_time()?;
            let seq = self.next_seq();
            self.tx_mgmt(&frame::auth_open(bssid, self.mac, seq))?;
            match self.await_mgmt(
                AUTH_WAIT_MS,
                |g| matches!(g, Mgmt::Auth { from, transaction: 2, .. } if *from == bssid),
            ) {
                Some(Mgmt::Auth { status: 0, .. }) => return Ok(()),
                Some(Mgmt::Auth { status, .. }) => {
                    return Err(format!("authentication refused, status {status}"))
                }
                _ => {}
            }
        }
        Err(String::from("no answer to authentication"))
    }

    /// Assoziation, bis zu drei Versuche: die Kennung und die Elemente der Antwort.
    fn associate(
        &mut self,
        bss: &Bss,
        ssid: &[u8],
        rsn: Option<&[u8]>,
    ) -> Result<(u16, Vec<u8>), String> {
        let wmm = frame::wmm_parameters(&bss.ies).is_some();
        let caps = self
            .ap
            .as_ref()
            .and_then(|a| a.radio.ht)
            .map(|h| ultar_iwl::ht::capabilities(h.width() == ultar_iwl::ht::Width::W40));
        let vht_caps = self
            .ap
            .as_ref()
            .and_then(|a| a.radio.vht)
            .map(|_| ultar_iwl::vht::capabilities());
        let p = AssocParams {
            ssid,
            channel: bss.channel,
            rsn,
            wmm,
            short_slot: bss.capability & 0x0400 != 0,
            ht: caps.as_deref(),
            vht: vht_caps.as_deref(),
        };
        let bssid = bss.bssid;
        for _ in 0..TRIES + COMEBACKS {
            self.air_time()?;
            let seq = self.next_seq();
            self.tx_mgmt(&frame::assoc_request(bssid, self.mac, seq, &p))?;
            match self.await_mgmt(
                ASSOC_WAIT_MS,
                |g| matches!(g, Mgmt::AssocResp { from, .. } if *from == bssid),
            ) {
                Some(Mgmt::AssocResp {
                    status: 0,
                    aid,
                    ies,
                    ..
                }) => return Ok((aid, ies)),
                // „später erneut“: der Zugangspunkt prüft erst eine alte geschützte Anmeldung (SA Query)
                Some(Mgmt::AssocResp {
                    status: STATUS_TRY_LATER,
                    ies,
                    ..
                }) => self.idle(comeback_ms(&ies)),
                Some(Mgmt::AssocResp { status, .. }) => {
                    return Err(format!("association refused, status {status}"))
                }
                _ => {}
            }
        }
        Err(String::from("no answer to association"))
    }

    /// Nach der Assoziation: MAC, Link (Raten, Schutz, EDCA, Bakenabstand), Multicast, Sitzungsschutz.
    fn associated(&mut self, bss: &Bss, aid: u16, ies: &[u8]) -> Result<(), String> {
        let mut l = self
            .ap
            .as_ref()
            .and_then(|a| a.link)
            .ok_or("link not set up")?;
        let edca = frame::wmm_parameters(ies)
            .or(frame::wmm_parameters(&bss.ies))
            .and_then(frame::wmm_edca);
        l.modify = cmd::link_modify::RATES
            | cmd::link_modify::PROTECT
            | cmd::link_modify::QOS
            | cmd::link_modify::BEACON_TIMING
            | cmd::link_modify::BSS_COLOR_DISABLE;
        l.short_slot = Band::of_channel(bss.channel) == Band::B5 || bss.capability & 0x0400 != 0;
        // 802.11n/ac: Funkkanal, Station und Ratensteuerung zuerst (wie Linux), dann der Link mit dem Schutz des Netzes
        let ht = self.ht_associated(ies)?;
        l.protection = ht.map_or(0, |h| h.link_protection());
        l.qos_flags = edca.is_some() as u32 | if ht.is_some() { 2 } else { 0 };
        l.ac = edca.unwrap_or([Ac::DEFAULT; 4]);
        l.dtim_interval = bss.beacon_interval as u32 * bss.dtim_period() as u32;
        l.flags = cmd::LINK_FLAG_BSS_COLOR_DIS;
        self.send(
            cmd::MAC_CONFIG,
            &cmd::mac_config(
                cmd::MODIFY,
                self.mac,
                cmd::FILTER_ACCEPT_GRP,
                Some(cmd::MacAssoc { aid }),
            ),
        )?;
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::MODIFY, &l))?;
        if let Some(a) = self.ap.as_mut() {
            a.link = Some(l);
        }
        self.stay_awake(bss);
        self.send(cmd::MCAST_FILTER, &cmd::mcast_pass_all(bss.bssid))
            .map(|_| ())
    }

    /// Die Station bleibt wach (wie Linux ohne Energiesparen): der Zugangspunkt hält keine Rahmen
    /// für sie zurück, eingehende Verbindungen und Rundrufe (ARP) kommen sofort an. Dazu der
    /// Abstand der Lebenszeichen nach dem Bakentakt. Lehnt die Firmware ab, bleibt die Verbindung.
    fn stay_awake(&mut self, bss: &Bss) {
        let keep_alive = ultar_iwl::power::keep_alive_s(bss.beacon_interval, bss.dtim_period());
        let version =
            match super::iwl_fw::MAC_POWER_VERSION.load(core::sync::atomic::Ordering::Relaxed) {
                0 => None,
                v => Some(v),
            };
        let c = ultar_iwl::power::mac_power_awake(keep_alive, version);
        let s = match self.send(ultar_iwl::power::MAC_POWER, &c) {
            Ok(_) => format!("power: always awake, keep-alive {keep_alive} s"),
            Err(e) => format!("power: command refused ({e})"),
        };
        self.note(&s);
    }

    /// Den Zugangspunkt geschützt fragen, ob die Verbindung noch besteht (höchstens eine Frage zugleich).
    fn sa_query_start(&mut self, bssid: Mac) {
        if self.ap.as_ref().is_none_or(|a| a.mfp.sa_query.is_some()) {
            return;
        }
        let seq = self.next_seq();
        let id = seq.to_le_bytes();
        if self
            .tx_mgmt(&frame::sa_query_ask(bssid, self.mac, seq, id))
            .is_ok()
        {
            if let Some(a) = self.ap.as_mut() {
                a.mfp.sa_query = Some((id, crate::arch::uptime_ms() + SA_QUERY_MS));
            }
        }
    }

    /// Blieb die Antwort auf die eigene SA Query aus, ist die Verbindung zu Ende.
    pub(super) fn sa_query_tick(&mut self) {
        let due = self
            .ap
            .as_ref()
            .and_then(|a| a.mfp.sa_query)
            .is_some_and(|q| crate::arch::uptime_ms() >= q.1);
        if due {
            self.note("access point no longer knows this station");
            self.teardown();
            self.events.push_back(Event::Disconnected {
                reason: 6,
                by_ap: true,
            });
        }
    }

    /// Eine Zeit lang nur empfangen.
    fn idle(&mut self, ms: u64) {
        let end = crate::arch::uptime_ms() + ms;
        while crate::arch::uptime_ms() < end {
            self.pump();
            crate::arch::pause();
        }
    }

    /// Den Sitzungsschutz beenden, falls er noch läuft: er hält den Funk bis zum Ende des
    /// Handschlags auf dem Kanal. Ein zweites Entfernen nach dem Ablauf stürzt die Firmware.
    fn end_session(&mut self) -> Result<(), String> {
        self.pump();
        if self.ap.as_ref().is_some_and(|a| a.session) {
            self.send(
                cmd::SESSION_PROTECTION,
                &cmd::session_protection(cmd::REMOVE, 0),
            )?;
            if let Some(a) = self.ap.as_mut() {
                a.session = false;
            }
        }
        Ok(())
    }

    /// Den Port öffnen: Datenverkehr frei (bei WPA nach dem Handschlag).
    pub(super) fn authorize(&mut self) -> Result<(), String> {
        let (bssid, pmf, ht) = self
            .ap
            .as_ref()
            .map(|a| (a.bssid, a.mfp.on, a.radio.ht))
            .ok_or("not connected")?;
        self.send(cmd::STA_CONFIG, &cmd::sta_config(bssid, pmf, ht.as_ref()))?;
        self.end_session()?;
        if let Some(a) = self.ap.as_mut() {
            a.authorized = true;
            a.radio.opened_at = Some(crate::arch::uptime_ms());
        }
        super::iwl_dev::healthy();
        self.note("port open");
        Ok(())
    }

    /// Einen Schlüssel in die Karte: paarweise (`group == false`), für die Gruppe (Index 1–3) oder
    /// den Integritäts-Gruppenschlüssel der geschützten Verwaltungsrahmen (Index 4/5).
    /// A 32-byte key is the TKIP group key of a WPA/WPA2 mixed network (nl80211 order, receive
    /// only); a pairwise key is never TKIP.
    pub(super) fn install_key(
        &mut self,
        group: bool,
        idx: u8,
        key: &[u8],
        rsc: u64,
    ) -> Result<(), String> {
        let pmf = self.ap.as_ref().map(|a| a.mfp.on).ok_or("not connected")?;
        let (id, kind, name) = match (group, idx, key.len()) {
            (false, _, 16) => (0, KeyKind::Pairwise { mfp: pmf }, "pairwise"),
            (true, 4 | 5, 16) => (idx as u32, KeyKind::Igtk, "integrity group"),
            (true, 1..=3, 32) => (idx as u32, KeyKind::GroupTkip, "tkip group"),
            (true, _, 16) => (idx as u32, KeyKind::Group, "group"),
            _ => {
                return Err(String::from(
                    "only 128-bit keys, or a 256-bit TKIP group key",
                ))
            }
        };
        let add = match kind {
            KeyKind::GroupTkip => {
                cmd::sec_key_add_tkip_group(id, key.try_into().map_err(|_| "key length")?, rsc)
            }
            _ => cmd::sec_key_add(id, kind, key.try_into().map_err(|_| "key length")?, rsc),
        };
        // wie Linux beim Schlüsselwechsel: die Karte hält nur einen Integritäts-Gruppenschlüssel, und
        // ein Gruppenschlüssel mit schon belegtem Index wird erst entfernt (ein zweites Entfernen
        // beim Abbau stürzte die Firmware ab, UMAC 0x20101f54)
        let stale: Vec<(u8, KeyKind)> = self.ap.as_mut().map_or(Vec::new(), |a| match kind {
            KeyKind::Igtk => core::mem::take(&mut a.mfp.igtks)
                .into_iter()
                .map(|i| (i, kind))
                .collect(),
            KeyKind::Group | KeyKind::GroupTkip => {
                let old = a
                    .group_keys
                    .iter()
                    .filter(|k| k.idx == idx)
                    .map(|k| (idx, k.kind()))
                    .collect();
                a.group_keys.retain(|k| k.idx != idx);
                old
            }
            KeyKind::Pairwise { .. } => Vec::new(),
        });
        for (old, as_kind) in stale {
            self.send(cmd::SEC_KEY, &cmd::sec_key_remove(old as u32, as_kind))?;
        }
        self.send(cmd::SEC_KEY, &add)?;
        if let Some(a) = self.ap.as_mut() {
            match kind {
                KeyKind::Pairwise { .. } => a.pairwise = true,
                KeyKind::Group | KeyKind::GroupTkip => {
                    a.group_keys.push(GroupKey::new(idx, kind, rsc))
                }
                KeyKind::Igtk if !a.mfp.igtks.contains(&idx) => a.mfp.igtks.push(idx),
                KeyKind::Igtk => {}
            }
        }
        // ein neuer paarweiser Schlüssel: seine Paketnummern beginnen wieder bei 1
        if matches!(kind, KeyKind::Pairwise { .. }) {
            self.dp.pn = ultar_iwl::guard::PnTrack::default();
        }
        let s = format!("{name} key {idx} installed");
        self.note(&s);
        Ok(())
    }

    /// Station, Schlüssel, Warteschlangen, Link und Kanal in der Firmware abbauen (ohne Rahmen an den
    /// Zugangspunkt) – in der Reihenfolge des Linux-Treibers: Warteschlangen leeren, MAC nicht mehr
    /// assoziiert, Schlüssel, Warteschlangen und Station entfernen, Link stilllegen, entfernen und neu
    /// anlegen, Kanal entfernen. Danach ist die Karte wie nach `configure`.
    pub(super) fn teardown(&mut self) {
        let Some(ap) = self.ap.take() else { return };
        self.vht_verdict(&ap.radio);
        // Empfangssitzungen gebündelter Rahmen zuerst (wie Linux vor dem Entfernen der Station);
        // was noch im Umordnungspuffer wartet, gehört zur alten Verbindung und fällt weg
        self.rx_guard_reset();
        for s in core::mem::take(&mut self.dp.rx) {
            let _ = self.send(cmd::RX_BAID_CONFIG, &cmd::baid_remove(s.tid));
        }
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
        let Some(bssid) = self.ap.as_ref().map(|a| a.bssid) else {
            return;
        };
        let protected = self.ap.as_ref().is_some_and(|a| a.mfp.on && a.pairwise);
        if let Some(a) = self.ap.as_mut() {
            a.authorized = false; // ab jetzt keine Datenrahmen mehr
        }
        let seq = self.next_seq();
        let _ = self.tx_mgmt(&frame::deauth(bssid, self.mac, seq, reason, protected));
        let end = crate::arch::uptime_ms() + 30;
        while crate::arch::uptime_ms() < end {
            self.pump();
        }
        self.teardown();
        self.events.push_back(Event::Disconnected {
            reason,
            by_ap: false,
        });
    }
}

/// Die Befehle des Abbaus für den Zustand `ap`.
fn teardown_steps(ap: &Ap, mac: Mac) -> Vec<(cmd::Id, Vec<u8>)> {
    let mask = 1u32 << cmd::AP_STA_ID;
    let mut steps = Vec::new();
    if ap.session {
        steps.push((
            cmd::SESSION_PROTECTION,
            cmd::session_protection(cmd::REMOVE, 0),
        ));
    }
    if ap.station {
        steps.push((cmd::TX_FLUSH, cmd::tx_flush()));
    }
    steps.push((
        cmd::MAC_CONFIG,
        cmd::mac_config(
            cmd::MODIFY,
            mac,
            cmd::FILTER_ACCEPT_GRP | cmd::FILTER_ACCEPT_BEACON,
            None,
        ),
    ));
    if ap.station {
        if ap.pairwise {
            steps.push((
                cmd::SEC_KEY,
                cmd::sec_key_remove(0, KeyKind::Pairwise { mfp: ap.mfp.on }),
            ));
        }
        steps.push((cmd::TX_FLUSH, cmd::tx_flush()));
        steps.push((cmd::SCD_QUEUE_CONFIG, cmd::scd_queue_remove(mask, 0)));
        steps.push((
            cmd::SCD_QUEUE_CONFIG,
            cmd::scd_queue_remove(mask, cmd::MGMT_TID),
        ));
        for k in &ap.group_keys {
            steps.push((cmd::SEC_KEY, cmd::sec_key_remove(k.idx as u32, k.kind())));
        }
        for idx in &ap.mfp.igtks {
            steps.push((
                cmd::SEC_KEY,
                cmd::sec_key_remove(*idx as u32, KeyKind::Igtk),
            ));
        }
        steps.push((cmd::STA_REMOVE, cmd::sta_remove()));
    }
    if let Some(mut l) = ap.link {
        l.modify = cmd::link_modify::ACTIVE;
        l.active = false;
        steps.push((cmd::LINK_CONFIG, cmd::link_config(cmd::MODIFY, &l)));
    }
    steps.push((cmd::LINK_CONFIG, cmd::link_remove()));
    steps.push((
        cmd::LINK_CONFIG,
        cmd::link_config(cmd::ADD, &Link::new(mac)),
    ));
    steps.push((
        cmd::PHY_CONTEXT,
        cmd::phy_context(
            cmd::REMOVE,
            ap.channel,
            Band::of_channel(ap.channel),
            ap.radio.phy.0,
            ap.radio.phy.1,
        ),
    ));
    steps
}
