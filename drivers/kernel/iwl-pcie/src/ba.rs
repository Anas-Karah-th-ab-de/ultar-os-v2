//! Intel-WLAN: gebündelte Rahmen (A-MPDU, Block Ack). Empfang: eine ADDBA-Anfrage des
//! Zugangspunkts wird angenommen, wenn die Verbindung 802.11n trägt – die Firmware bekommt eine
//! Empfangssitzung (BAID) und bestätigt in Blöcken, der Treiber bringt die Rahmen mit dem
//! Umordnungspuffer (`ultar_iwl::ba::Reorder`) wieder in Folge. Senden: die Firmware bündelt
//! selbst und meldet den Abschluss mit `BA_NOTIF` (`iwl_dev.rs`, `iwl_trans.rs`).
//! Dazu der Wiederholschutz empfangener Daten (`ultar_iwl::guard`): wiederholte Rahmen vor dem
//! Umordnen, die CCMP-Paketnummer je TID danach – die Firmware prüft beides für Daten nicht.
//! Unterlage: `iwl_mld_ampdu_rx_start`/`iwl_mld_reorder`/`iwl_mld_is_dup`/`iwl_mld_check_pn` des
//! Linux-Treibers (beschrieben, eigener Code).

use crate::dev::Wlan;
use crate::trans::TxQ;
use alloc::format;
use alloc::vec::Vec;
use ultar_iwl::ba::{self, AddbaRequest, Mark, Reorder, Verdict};
use ultar_iwl::guard::{self, PnTrack, Repeats};
use ultar_iwl::{cmd, rx, Mac};

/// Eine Empfangssitzung: Verkehrsklasse, Sitzung der Firmware, Umordnungspuffer (ganze
/// Empfangspakete, wie sie die Firmware lieferte, mit dem Befund der Wiederholprüfung: darf die
/// Paketnummer die des vorigen Teilrahmens sein). `sta`: die Station der Firmware, von der sie
/// kommen (der Zugangspunkt; als Zugangspunkt ein Gast).
pub struct RxSession {
    pub sta: u8,
    pub tid: u8,
    pub baid: u8,
    token: u8,
    buf: Reorder<(Vec<u8>, bool)>,
}

/// Der Datenweg einer Karte: Folgenummern, Empfangssitzungen und Zähler (seit dem Start der Firmware).
#[derive(Default)]
pub struct DataPath {
    /// Folgenummer der Verwaltungsrahmen …
    pub seq: u16,
    /// … und eigene der QoS-Datenrahmen (TID 0): ein Empfänger mit Block-Ack-Sitzung wartet sonst
    /// auf Nummern, die als Verwaltungsrahmen hinausgingen.
    data_seq: u16,
    /// Empfangssitzungen gebündelter Rahmen.
    pub rx: Vec<RxSession>,
    /// Angenommene und abgelehnte ADDBA-Anfragen, beendete Sitzungen.
    accepted: u32,
    declined: u32,
    ended: u32,
    /// Eigene Rahmen, die die Firmware gebündelt sandte: gesendet, vom Zugangspunkt bestätigt.
    tx_sent: u64,
    tx_acked: u64,
    /// Einzeln gesendete Datenrahmen, die der Zugangspunkt nicht bestätigt hat.
    tx_failed: u32,
    /// Wiederholte Unicast-Datenrahmen des Zugangspunkts (je TID) …
    pub repeats: Repeats,
    /// … und die Paketnummern des paarweisen Schlüssels (je TID; neu mit jedem Schlüssel).
    pub pn: PnTrack,
    /// Verworfene Rahmen mit alter Paketnummer (paarweise und Gruppe).
    replays: u32,
    /// Dieselben, nach Art (HW-3 K5: „replayed 431“ ohne Hinweis auf die Ursache).
    replay_kinds: ReplayKinds,
    /// Datenrahmen des Zugangspunkts, die weitergingen oder fehlten (für die Fehlersuche am Gerät).
    pub rx_count: RxCount,
}

/// Verworfene Paketnummern nach Art: an eine Gruppe, mit unbekanntem Gruppenschlüssel, gleich der
/// zuletzt genommenen (ein wiederholter Rahmen oder ein A-MSDU-Teilrahmen ohne Vorgänger), mit
/// gesetztem Retry-Bit (der Zugangspunkt sandte ihn erneut). Ein Rahmen kann in mehreren zählen.
#[derive(Default)]
struct ReplayKinds {
    group: u32,
    unknown_key: u32,
    equal: u32,
    retry: u32,
}

/// Empfangene Datenrahmen des Zugangspunkts: an uns allein, an eine Gruppe (Rundruf, ARP-Fragen
/// anderer Geräte) und davon ARP; verworfen, weil verschlüsselt erwartet und nicht entschlüsselt.
/// Ethernet-Typ ARP (nur gezählt).
const ETH_P_ARP: u16 = 0x0806;

#[derive(Default)]
pub struct RxCount {
    pub unicast: u64,
    pub group: u64,
    pub arp: u64,
    pub undecrypted: u32,
}

impl DataPath {
    /// Nächste Folgenummer der QoS-Datenrahmen (TID 0).
    pub fn next_data_seq(&mut self) -> u16 {
        self.data_seq = (self.data_seq + 1) & 0x0fff;
        self.data_seq
    }
}

impl Wlan {
    /// Meldungen des Datenwegs: Sendeergebnis, Block-Ack-Meldung, Freigaben des Umordnens.
    /// `true`: die Meldung war eine davon.
    pub fn datapath_notif(&mut self, p: &rx::Packet<'_>) -> bool {
        if p.is(cmd::notif::TX_RESP) {
            // ein einzeln gesendeter Rahmen: frei bis zum gemeldeten Index (wie Linux, nicht gezählt)
            let Some(r) = rx::tx_result(p.payload) else { return true };
            if let Some(q) = self.queue(r.queue) {
                match r.ssn {
                    Some(ssn) => q.reclaim(ssn, false),
                    None => q.reclaim_one(),
                };
            }
            // (als Zugangspunkt bleiben Antworten an Stationen, die weitergehen, oft unbestätigt)
            if !r.delivered() && r.frame_ctrl & 0x000c == 0 && !self.hosting.on() {
                let s = format!("tx {:#06x} status {:#x}", r.frame_ctrl, r.status);
                self.note(&s);
            } else if !r.delivered() {
                self.dp.tx_failed = self.dp.tx_failed.saturating_add(1);
            }
        } else if p.is(cmd::notif::BA_NOTIF) {
            // gebündelt gesendete Rahmen (die Firmware bündelt selbst): nur hier kommen sie zurück
            let Some(n) = rx::ba_notif(p.payload) else { return true };
            for t in &n.tfds {
                if let Some(q) = self.queue(t.queue) {
                    q.reclaim(t.index, true);
                }
            }
            self.dp.tx_sent += n.txed as u64;
            self.dp.tx_acked += n.done as u64;
        } else if p.is(cmd::notif::FRAME_RELEASE) {
            if let Some((baid, nssn)) = rx::frame_release(p.payload) {
                self.ba_release(baid, nssn);
            }
        } else if p.is(cmd::notif::BAR_FRAME_RELEASE) {
            if let Some((baid, nssn, _, tid)) = rx::bar_frame_release(p.payload) {
                if self.dp.rx.iter().any(|s| s.baid == baid && s.tid == tid) {
                    self.ba_release(baid, nssn);
                }
            }
        } else {
            return false;
        }
        true
    }

    /// Die Warteschlange `id` der Firmware: die der Verbindung oder eine des Zugangspunkts.
    fn queue(&mut self, id: u16) -> Option<&mut TxQ> {
        if self.hosting.on() {
            return self.hosting.queue(id);
        }
        [&mut self.mgmt_q, &mut self.data_q].into_iter().find(|q| q.id == id)
    }

    /// Die Station der Firmware für `peer`, wenn sie Bündel senden darf (eine 802.11n-Verbindung).
    fn ba_station(&self, peer: &Mac) -> Result<u8, &'static str> {
        if self.hosting.on() {
            return self.hosting.bundles(peer).ok_or("no guest with 802.11n");
        }
        let ap = self.ap.as_ref().ok_or("not connected")?;
        match ap.associated && ap.radio.ht.is_some() {
            true => Ok(cmd::AP_STA_ID as u8),
            false => Err("no 802.11n connection"),
        }
    }

    /// Ein Block-Ack-Aktionsrahmen des Zugangspunkts (oder eines Gastes): ADDBA-Anfrage annehmen
    /// oder ablehnen, DELBA beendet die Sitzung. `protected`: Verwaltungsrahmen sind geschützt.
    pub fn block_ack_action(&mut self, bssid: Mac, body: &[u8], protected: bool) {
        let sta = self.ba_station(&bssid);
        if let Some(req) = ba::addba_request(body) {
            let status = match sta.and_then(|sta| self.ba_start(sta, &req)) {
                Ok(()) => ba::SUCCESS,
                Err(e) => {
                    let s = format!("block ack tid {} declined: {e}", req.tid);
                    self.note(&s);
                    ba::DECLINED
                }
            };
            let seq = self.next_seq();
            let mut answer = ba::addba_response(bssid, self.mac, seq, protected, &req, status);
            let _ = if self.hosting.on() {
                answer[16..22].copy_from_slice(&self.mac);
                self.host_frame(answer)
            } else {
                self.tx_mgmt(&answer)
            };
            if status == ba::SUCCESS {
                self.dp.accepted = self.dp.accepted.saturating_add(1);
                let s = format!("block ack tid {} accepted, window {}", req.tid, req.our_window());
                self.note(&s);
            } else {
                self.dp.declined = self.dp.declined.saturating_add(1);
            }
        } else if let Some((tid, true)) = ba::delba(body) {
            if sta.is_ok_and(|sta| self.ba_stop(sta, tid)) {
                let s = format!("block ack tid {tid} ended by the other side");
                self.note(&s);
            }
        }
    }

    /// Eine Empfangssitzung in der Firmware anlegen (eine alte derselben Klasse endet vorher).
    fn ba_start(&mut self, sta: u8, req: &AddbaRequest) -> Result<(), &'static str> {
        if !req.acceptable() {
            return Err("only immediate block ack for data");
        }
        // dieselbe Anfrage noch einmal (die Antwort ging verloren): die Sitzung steht schon
        if self.dp.rx.iter().any(|s| s.sta == sta && s.tid == req.tid && s.token == req.token) {
            return Ok(());
        }
        self.ba_stop(sta, req.tid);
        let window = req.our_window();
        let add = cmd::baid_add(sta, req.tid, req.ssn, window);
        let a = self.send(cmd::RX_BAID_CONFIG, &add).map_err(|_| "firmware refused")?;
        let baid = a.get(0..4).map_or(u32::MAX, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if baid >= rx::NO_BAID as u32 || self.dp.rx.iter().any(|s| s.baid == baid as u8) {
            let _ = self.send(cmd::RX_BAID_CONFIG, &cmd::baid_remove(sta, req.tid));
            return Err("firmware gave no usable session");
        }
        let buf = Reorder::new(req.ssn, window);
        let (tid, token) = (req.tid, req.token);
        self.dp.rx.push(RxSession { sta, tid, baid: baid as u8, token, buf });
        Ok(())
    }

    /// Alle Empfangssitzungen der Station `sta` beenden; was noch wartet, fällt mit ihr weg.
    pub fn ba_end_of(&mut self, sta: u8) {
        let all = core::mem::take(&mut self.dp.rx);
        let (gone, stay): (Vec<_>, Vec<_>) = all.into_iter().partition(|s| s.sta == sta);
        self.dp.rx = stay;
        for s in gone {
            let _ = self.send(cmd::RX_BAID_CONFIG, &cmd::baid_remove(sta, s.tid));
        }
    }

    /// Die Empfangssitzung der Klasse `tid` beenden: Firmware, dann alles Wartende hinauf.
    pub fn ba_stop(&mut self, sta: u8, tid: u8) -> bool {
        let of = |s: &RxSession| s.sta == sta && s.tid == tid;
        let Some(i) = self.dp.rx.iter().position(of) else { return false };
        let mut s = self.dp.rx.remove(i);
        let _ = self.send(cmd::RX_BAID_CONFIG, &cmd::baid_remove(sta, tid));
        let mut out = Vec::new();
        s.buf.flush(&mut out);
        self.dp.ended = self.dp.ended.saturating_add(1);
        for (raw, same) in out {
            self.frame_in_raw(&raw, same);
        }
        true
    }

    /// Ein empfangener Rahmen einer Sitzung: `true`, wenn der Puffer ihn übernommen, verworfen
    /// oder schon weitergegeben hat; `false`: er gehört zu keiner Sitzung und geht direkt hinauf.
    /// Umgeordnet werden nur Unicast-QoS-Datenrahmen mit Inhalt (wie Linux).
    pub fn ba_rx_frame(&mut self, raw: &[u8], m: &rx::Mpdu<'_>, same_pn: bool) -> bool {
        let r = m.reorder;
        if r.baid == rx::NO_BAID || m.frame_control() & 0x00fc != 0x0088 || m.header.get(4).is_some_and(|b| b & 1 != 0) {
            return false;
        }
        let tid = m.header.get(24).map_or(0, |q| q & 0xf);
        let Some(s) = self.dp.rx.iter_mut().find(|s| s.baid == r.baid && s.tid == tid) else { return false };
        let mark = Mark { sn: r.sn, nssn: r.nssn, old_sn: r.old_sn, duplicate: m.duplicate, amsdu: m.amsdu, last_subframe: m.last_subframe };
        let mut out = Vec::new();
        match s.buf.admit(mark, || (raw.to_vec(), same_pn), &mut out) {
            Verdict::Pass => self.frame_in(m, same_pn),
            Verdict::Drop => {}
            Verdict::Held => {
                for (f, same) in out {
                    self.frame_in_raw(&f, same);
                }
            }
        }
        true
    }

    /// Die Firmware lässt die Rahmen der Sitzung `baid` vor `nssn` frei (Zeitablauf oder BAR).
    pub fn ba_release(&mut self, baid: u8, nssn: u16) {
        let mut out = Vec::new();
        if let Some(s) = self.dp.rx.iter_mut().find(|s| s.baid == baid) {
            s.buf.release(nssn, &mut out);
        }
        for (f, same) in out {
            self.frame_in_raw(&f, same);
        }
    }

    /// Ein gespeichertes Empfangspaket (aus dem Umordnungspuffer) verarbeiten.
    fn frame_in_raw(&mut self, raw: &[u8], same_pn: bool) {
        if let Some(m) = rx::packet(raw).and_then(|p| rx::mpdu(p.payload)) {
            self.frame_in(&m, same_pn);
        }
    }

    /// Ankunft eines Rahmens (vor dem Umordnen): Unicast-Daten des Zugangspunkts, die er
    /// wiederholt gesendet hat, fallen weg (`None`). `Some(true)`: ein späterer Teilrahmen des
    /// zuletzt gesehenen A-MSDU, der dessen Paketnummer tragen darf.
    pub fn rx_arrive(&mut self, m: &rx::Mpdu<'_>) -> Option<bool> {
        if self.hosting.on() {
            return self.host_arrive(m);
        }
        let fc = m.frame_control();
        // Daten mit Inhalt (keine Null-Rahmen), an uns allein, vom verbundenen Zugangspunkt
        let unicast_data = fc & 0x000c == 0x0008 && fc & 0x0040 == 0 && m.header.get(4).is_some_and(|b| b & 1 == 0);
        let from_ap = self.ap.as_ref().is_some_and(|a| m.header.get(10..16) == Some(&a.bssid[..]));
        if !unicast_data || !from_ap {
            return Some(false);
        }
        self.dp.repeats.arrive(m.header, m.subframe)
    }

    /// Paketnummer eines mit CCMP entschlüsselten Datenrahmens (nach dem Umordnen): Unicast gegen
    /// den paarweisen Schlüssel, Gruppenrahmen gegen ihren Gruppenschlüssel, je TID. `false`:
    /// eine alte oder wiederholte Nummer (oder ein Gruppenschlüssel, den der Treiber nicht kennt).
    pub fn rx_fresh(&mut self, m: &rx::Mpdu<'_>, same_pn: bool) -> bool {
        let Some((key, pn)) = m.ccmp else { return true };
        let Some(place) = guard::place(m.header) else { return false };
        let group = m.header.get(4).is_some_and(|b| b & 1 != 0);
        let (ok, known, last) = if group {
            let keys = self.ap.as_mut().map(|a| &mut a.group_keys);
            let track = keys.and_then(|k| k.iter_mut().find(|k| k.idx == key)).and_then(|k| k.ccmp.as_mut());
            let last = track.as_ref().and_then(|t| t.last(place));
            (track.is_some_and(|t| t.admit(place, pn, false)), last.is_some(), last)
        } else {
            let last = self.dp.pn.last(place);
            (self.dp.pn.admit(place, pn, same_pn), true, last)
        };
        if !ok {
            let (dp, inc) = (&mut self.dp, |n: &mut u32| *n = n.saturating_add(1));
            inc(&mut dp.replays);
            let k = &mut dp.replay_kinds;
            if group {
                inc(&mut k.group);
            }
            if !known {
                inc(&mut k.unknown_key);
            }
            if last == Some(pn) {
                inc(&mut k.equal);
            }
            if m.header.get(1).is_some_and(|b| b & 0x08 != 0) {
                inc(&mut k.retry);
            }
        }
        ok
    }

    /// Ein Datenrahmen des Zugangspunkts geht nach oben: an uns allein oder an eine Gruppe, ARP
    /// eigens (Anzeige `rx data …`: kommen Rundrufe wie ARP-Fragen anderer Geräte an?).
    pub fn count_rx(&mut self, m: &rx::Mpdu<'_>) {
        let c = &mut self.dp.rx_count;
        if m.header.get(4).is_some_and(|b| b & 1 != 0) {
            c.group += 1;
        } else {
            c.unicast += 1;
            if let Some(a) = self.ap.as_mut().filter(|_| m.decrypted) {
                a.mfp.query.heard();
            }
        }
        if ultar_iwl::frame::ethertype(m.body) == Some(ETH_P_ARP) {
            c.arp += 1;
        }
    }

    /// Neuer paarweiser Schlüssel oder neue Verbindung: Paketnummern und Folgenummern zählen neu.
    pub fn rx_guard_reset(&mut self) {
        self.dp.repeats = Repeats::default();
        self.dp.pn = PnTrack::default();
    }

    /// Datenweg für `/sys/kernel/ultar/wlan`: zurückgegebene Senderahmen, Sitzungen.
    pub fn ba_text(&self) -> alloc::string::String {
        let (d, dp) = (&self.data_q, &self.dp);
        let mut t = format!(
            "tx data done {} single {} aggregated, failed {}, bad index {}\nblock ack tx sent {} acked {}; rx sessions {} accepted {} declined {} ended {}\nrx repeated {} replayed {} (group {} unknown key {} equal {} retry {})\nrx data unicast {} group {} arp {}, not decrypted {}\n",
            d.done_single,
            d.done_ba,
            dp.tx_failed,
            d.bad_index + self.mgmt_q.bad_index,
            dp.tx_sent,
            dp.tx_acked,
            dp.rx.len(),
            dp.accepted,
            dp.declined,
            dp.ended,
            dp.repeats.dropped,
            dp.replays,
            dp.replay_kinds.group,
            dp.replay_kinds.unknown_key,
            dp.replay_kinds.equal,
            dp.replay_kinds.retry,
            dp.rx_count.unicast,
            dp.rx_count.group,
            dp.rx_count.arp,
            dp.rx_count.undecrypted
        );
        for s in &self.dp.rx {
            let d = s.buf.dropped;
            t += &format!(
                "  tid {} baid {} waiting {} held {} dropped {} (repeated {} late {} full {})\n",
                s.tid,
                s.baid,
                s.buf.stored(),
                s.buf.held,
                d.total(),
                d.repeated,
                d.late,
                d.full
            );
        }
        t
    }
}
