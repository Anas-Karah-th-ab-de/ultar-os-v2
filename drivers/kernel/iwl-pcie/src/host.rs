//! Intel-WLAN als Zugangspunkt (OFFEN-PLAN 4.3f): Bake, Warteschlangen und Schlüssel, Rahmen von
//! und zu den Gästen. Die Karte ist entweder Station oder Zugangspunkt; der Wechsel nimmt den MAC
//! der einen Art aus der Firmware und legt den der anderen an.
//!
//! Wer sich anmelden darf und wie, entscheidet `netd` (`ultar_netproto::ap::Host`): die
//! Verwaltungsrahmen der Stationen gehen als Ereignis hinauf, was der Zugangspunkt sagt, kommen als
//! [`Order`] herunter. Hier zählt nur: Daten nur von offenen Gästen, nur entschlüsselt, jede
//! Paketnummer einmal. Gäste erreichen einander nicht: ihre Rahmen gehen an dieses Gerät, einer für
//! einen anderen Gast fällt weg. Die Reihenfolge der Befehle ist die des Linux-Treibers
//! (`iwl_mld_start_ap_ibss`, `iwl_mld_add_sta`; beschrieben, eigener Code).

use crate::dev::{Event, Wlan, ETH_P_PAE};
use crate::trans::TxQ;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_iwl::ap::{self, Guest, Key, Place};
use ultar_iwl::cmd::{self, Link};
use ultar_iwl::guard::{self, PnTrack, Repeats};
use ultar_iwl::{frame, rx, Mac};

/// Sendebefehl: Rate aus dem Befehl, ohne Schlüssel, bevorzugt (`IWL_TX_FLAGS_*`).
const RATE: u16 = 1 << 0;
const PLAIN: u16 = 1 << 1;
const FIRST: u16 = 1 << 2;
/// So viele Verwaltungsrahmen warten höchstens auf `netd` (wer mehr schickt, wird überhört).
const MOST_WAITING: usize = 64;
/// Ein Fremder, der Daten schickt, wird höchstens so oft gemeldet (ms).
const STRAY_EVERY: u64 = 100;

/// Der Platz eines Gastes.
struct Room {
    id: u8,
    guest: Guest,
    open: bool,
    keyed: bool,
    data: TxQ,
    frames: TxQ,
    /// Folgenummer seiner Daten.
    seq: u16,
    repeats: Repeats,
    pn: PnTrack,
    heard: u64,
    signal: i8,
}

/// Was ging und was nicht (seit dem Start des Netzes).
#[derive(Default)]
struct Count {
    /// Gesendete Baken, von denen die Firmware berichtet hat.
    beacons: u64,
    received: u64,
    sent: u64,
    /// Ohne Schlüssel, von keinem offenen Gast oder an einen anderen Gast.
    refused: u64,
    /// Alte oder wiederholte Paketnummern.
    replayed: u64,
    /// Kein Platz in der Warteschlange (der Gast schläft oder ist zu langsam).
    full: u64,
}

/// Ein laufendes Netz.
struct Net {
    at: Place,
    link: Link,
    group: TxQ,
    frames: TxQ,
    keys: Vec<Key>,
    rooms: Vec<Room>,
    seq: u16,
    stray: u64,
    count: Count,
}

/// Die Karte als Zugangspunkt.
#[derive(Default)]
pub struct Hosting {
    net: Option<Net>,
    /// Warteschlangen früherer Gäste: ihr Speicher bleibt bis zum nächsten Start der Karte.
    spare: Vec<TxQ>,
}

impl Hosting {
    /// Ob ein Netz läuft.
    pub fn on(&self) -> bool {
        self.net.is_some()
    }

    /// Sein Kanal.
    pub fn channel(&self) -> Option<u8> {
        self.net.as_ref().map(|n| n.at.channel)
    }

    /// Die Warteschlange `id` der Firmware.
    pub fn queue(&mut self, id: u16) -> Option<&mut TxQ> {
        let n = self.net.as_mut()?;
        let own = [&mut n.group, &mut n.frames].into_iter();
        let rooms = n.rooms.iter_mut().flat_map(|r| [&mut r.data, &mut r.frames]);
        own.chain(rooms).find(|q| q.id == id)
    }

    /// Die Station der Firmware für den Gast `mac`, wenn er Bündel senden darf.
    pub fn bundles(&self, mac: &Mac) -> Option<u8> {
        let r = self.net.as_ref()?.rooms.iter().find(|r| r.guest.mac == *mac && r.open)?;
        r.guest.ht.map(|_| r.id)
    }

    fn take(&mut self, t: &crate::trans::Trans) -> Result<TxQ, String> {
        self.spare.pop().map_or_else(|| TxQ::for_guest(&t.h), Ok)
    }

    /// Die Gäste.
    pub fn guests(&self, now: u64) -> Vec<Seen> {
        let seen = |r: &Room| Seen {
            mac: r.guest.mac,
            idle_ms: now.saturating_sub(r.heard).min(u64::from(u32::MAX)) as u32,
            signal_dbm: r.signal,
            open: r.open,
        };
        self.net.iter().flat_map(|n| n.rooms.iter().map(seen)).collect()
    }
}

fn is_group(mac: &[u8]) -> bool {
    mac.first().is_none_or(|b| b & 1 != 0)
}

impl Wlan {
    /// Ein Auftrag von `netd`.
    pub fn host(&mut self, order: Order) -> Result<(), String> {
        match order {
            Order::Start { channel, interval, dtim, head, tail } => {
                self.host_start(channel, (interval, dtim), &head, &tail)
            }
            Order::Stop => {
                self.host_stop();
                Ok(())
            }
            Order::Frame { frame } => self.host_frame(frame),
            Order::Station(asked) => self.host_station(&asked),
            Order::Key { station, idx, key } => self.host_key(station, idx, &key),
            Order::Open { station } => self.host_open(&station),
            Order::Gone { station } => {
                self.host_gone(&station);
                Ok(())
            }
        }
    }

    fn host_start(
        &mut self,
        channel: u8,
        times: (u16, u8),
        head: &[u8],
        tail: &[u8],
    ) -> Result<(), String> {
        if self.seen.running {
            return Err(String::from("busy scanning"));
        }
        if self.ap.is_some() {
            self.disconnect(3);
        }
        self.host_stop();
        let at = Place::read(channel, tail).ok_or("the beacon names another channel")?;
        let link = ap::link(self.mac, times.0, times.1.max(1), at.band());
        let (group, frames) = (self.hosting.take(&self.t)?, self.hosting.take(&self.t)?);
        self.hosting.net = Some(Net {
            at,
            link,
            group,
            frames,
            keys: Vec::new(),
            rooms: Vec::new(),
            seq: 0,
            stray: 0,
            count: Count::default(),
        });
        let beacon = ap::beacon(head, tail, times.1.max(1), at.band());
        let r = self.host_up(at, link, &beacon);
        match &r {
            Ok(()) => {
                let (width, _) = at.phy();
                self.note(&format!("access point on channel {channel}, {} MHz", 20u32 << width));
                crate::lauf::healthy();
            }
            Err(e) => {
                self.note(&format!("access point failed: {e}"));
                self.host_stop();
            }
        }
        r
    }

    /// Der MAC wechselt die Art, dann Kanal, Link, Bake und die beiden eigenen Stationen.
    fn host_up(&mut self, at: Place, link: Link, beacon: &[u8]) -> Result<(), String> {
        let (mac, (width, pos)) = (self.mac, at.phy());
        self.send(cmd::LINK_CONFIG, &cmd::link_remove())?;
        self.send(cmd::MAC_CONFIG, &ap::mac_remove())?;
        self.send(cmd::MAC_CONFIG, &ap::mac_config(cmd::ADD, mac, false))?;
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::ADD, &Link::new(mac)))?;
        let phy = cmd::phy_context(cmd::ADD, at.channel, at.band(), width, pos);
        self.send(cmd::PHY_CONTEXT, &phy)?;
        // erst der Kanal, dann senden, dann die Bake und alles Übrige
        let rates = Link { modify: cmd::link_modify::RATES, ..link };
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::MODIFY, &rates))?;
        let active = Link { modify: cmd::link_modify::ACTIVE, active: true, ..link };
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::MODIFY, &active))?;
        self.send(ap::BEACON_TEMPLATE, beacon)?;
        let whole = Link { active: true, ..link };
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::MODIFY, &whole))?;
        for id in [ap::GROUP_ID, ap::FRAMES_ID] {
            self.send(cmd::STA_CONFIG, &ap::own_station(id))?;
            let tid = if id == ap::GROUP_ID { ap::DATA_TID } else { cmd::MGMT_TID };
            self.host_queue(id, tid)?;
        }
        Ok(())
    }

    /// Die Warteschlange der Station `id` für `tid` in der Firmware anlegen.
    fn host_queue(&mut self, id: u8, tid: u8) -> Result<(), String> {
        fn of(n: &mut Net, id: u8, tid: u8) -> Option<&mut TxQ> {
            match id {
                ap::GROUP_ID => Some(&mut n.group),
                ap::FRAMES_ID => Some(&mut n.frames),
                _ => {
                    let r = n.rooms.iter_mut().find(|r| r.id == id)?;
                    Some(if tid == ap::DATA_TID { &mut r.data } else { &mut r.frames })
                }
            }
        }
        let net = self.hosting.net.as_mut().ok_or("no access point")?;
        let q = of(net, id, tid).ok_or("no such station")?;
        // (keine Meldung für eine alte Nummer trifft sie, bis die Firmware die neue nennt)
        q.reset(u16::MAX, 0);
        let c = cmd::scd_queue_add(1 << id, tid, q.slots(), q.bc_addr(), q.tfd_addr());
        let a = self.send(cmd::SCD_QUEUE_CONFIG, &c)?;
        let word = |o: usize| a.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]));
        if let Some(q) = self.hosting.net.as_mut().and_then(|n| of(n, id, tid)) {
            q.reset(word(0), usize::from(word(4)));
        }
        Ok(())
    }

    /// Befehle des Abbaus: einer, den die Firmware ablehnt, hält den Rest nicht auf.
    fn host_steps(&mut self, steps: Vec<(cmd::Id, Vec<u8>)>) {
        for (id, p) in steps {
            if let Err(e) = self.send(id, &p) {
                self.note(&format!("access point teardown {:#x}/{:#x}: {e}", id.0, id.1));
            }
        }
    }

    /// Das Netz endet: Gäste, Schlüssel, eigene Stationen, Link, Kanal; dann ist der MAC wieder der
    /// einer Station (der Stand nach `configure`).
    pub fn host_stop(&mut self) {
        let guests: Vec<Mac> = self.hosting.guests(0).iter().map(|g| g.mac).collect();
        guests.iter().for_each(|m| self.host_gone(m));
        let Some(n) = self.hosting.net.take() else { return };
        let mut steps: Vec<_> = n.keys.iter().map(|k| (cmd::SEC_KEY, k.remove())).collect();
        for (id, tid) in [(ap::FRAMES_ID, cmd::MGMT_TID), (ap::GROUP_ID, ap::DATA_TID)] {
            steps.push((cmd::TX_FLUSH, ap::flush(id)));
            steps.push((cmd::SCD_QUEUE_CONFIG, cmd::scd_queue_remove(1 << id, tid)));
            steps.push((cmd::STA_REMOVE, ap::station_remove(id)));
        }
        let quiet = Link { modify: cmd::link_modify::ACTIVE, active: false, ..n.link };
        let (width, pos) = n.at.phy();
        let phy = cmd::phy_context(cmd::REMOVE, n.at.channel, n.at.band(), width, pos);
        steps.push((cmd::LINK_CONFIG, cmd::link_config(cmd::MODIFY, &quiet)));
        steps.push((cmd::LINK_CONFIG, cmd::link_remove()));
        steps.push((cmd::MAC_CONFIG, ap::mac_remove()));
        steps.push((cmd::PHY_CONTEXT, phy));
        self.host_steps(steps);
        self.hosting.spare.extend([n.group, n.frames]);
        if let Err(e) = self.station_interface() {
            self.note(&format!("back to a station: {e}"));
        }
        self.rx_eth.clear();
        self.note("access point ended");
    }

    fn host_station(&mut self, asked: &Asked) -> Result<(), String> {
        self.host_gone(&asked.mac);
        let (data, frames) = (self.hosting.take(&self.t)?, self.hosting.take(&self.t)?);
        let net = self.hosting.net.as_mut().ok_or("no access point")?;
        let free = |id: &u8| net.rooms.iter().all(|r| r.id != *id);
        let ids = ap::FIRST_GUEST..ap::FIRST_GUEST + ap::MOST_GUESTS as u8;
        let Some(id) = ids.into_iter().find(free) else {
            self.hosting.spare.extend([data, frames]);
            return Err(String::from("too many guests"));
        };
        let mut guest = Guest::new(asked.mac, asked.aid, net.at, &asked.rates);
        (guest.qos, guest.protects) = (asked.qos, asked.protects);
        guest.speeds(net.at, asked.ht.as_ref(), asked.vht.as_ref());
        let first = net.rooms.is_empty();
        let (station, rates) = (guest.station(id, false), guest.rate_control(id));
        net.rooms.push(Room {
            id,
            guest,
            open: false,
            keyed: false,
            data,
            frames,
            seq: 0,
            repeats: Repeats::default(),
            pn: PnTrack::default(),
            heard: crate::platform().now_ms(),
            signal: 0,
        });
        let r = self.host_room(id, first, &station, &rates);
        match &r {
            Ok(()) => self.note(&format!("guest {} joins", crate::boot::fmt_mac(&asked.mac))),
            Err(_) => self.host_gone(&asked.mac),
        }
        r
    }

    fn host_room(
        &mut self,
        id: u8,
        first: bool,
        station: &[u8],
        rates: &[u8],
    ) -> Result<(), String> {
        self.send(cmd::STA_CONFIG, station)?;
        self.send(cmd::TLC_CONFIG, rates)?;
        if first {
            self.send(cmd::MAC_CONFIG, &ap::mac_config(cmd::MODIFY, self.mac, true))?;
        }
        self.host_queue(id, ap::DATA_TID)?;
        self.host_queue(id, cmd::MGMT_TID)
    }

    fn room(&mut self, mac: &Mac) -> Option<&mut Room> {
        self.hosting.net.as_mut()?.rooms.iter_mut().find(|r| r.guest.mac == *mac)
    }

    fn host_key(&mut self, station: Option<Mac>, idx: u8, key: &[u8; 16]) -> Result<(), String> {
        let kind = match (station, idx) {
            (Some(mac), _) => {
                let r = self.room(&mac).ok_or("no such guest")?;
                Key::Guest { id: r.id, mfp: r.guest.protects }
            }
            (None, 1 | 2) => Key::Group(idx),
            (None, 4 | 5) => Key::Frames(idx),
            _ => return Err(String::from("no such key number")),
        };
        if let Some(mac) = station {
            self.send(cmd::SEC_KEY, &kind.put(key))?;
            if let Some(r) = self.room(&mac) {
                (r.keyed, r.pn) = (true, PnTrack::default());
            }
            return Ok(());
        }
        // der alte Schlüssel derselben Art geht erst hinaus, wenn der neue sendet
        let net = self.hosting.net.as_mut().ok_or("no access point")?;
        let group = matches!(kind, Key::Group(_));
        let same = |k: &Key| matches!(k, Key::Group(_)) == group;
        let (old, keep): (Vec<Key>, Vec<Key>) = net.keys.iter().partition(|k| same(k));
        net.keys = keep;
        net.keys.push(kind);
        let again = old.contains(&kind);
        let out = |k: &Key| (cmd::SEC_KEY, k.remove());
        if again {
            self.host_steps(old.iter().filter(|k| **k == kind).map(out).collect());
        }
        self.send(cmd::SEC_KEY, &kind.put(key))?;
        self.host_steps(old.iter().filter(|k| **k != kind).map(out).collect());
        Ok(())
    }

    fn host_open(&mut self, mac: &Mac) -> Result<(), String> {
        let r = self.room(mac).filter(|r| r.keyed).ok_or("no key for this guest")?;
        let (station, rates) = (r.guest.station(r.id, true), r.guest.rate_control(r.id));
        self.send(cmd::STA_CONFIG, &station)?;
        self.send(cmd::TLC_CONFIG, &rates)?;
        if let Some(r) = self.room(mac) {
            r.open = true;
        }
        self.note(&format!("guest {} open", crate::boot::fmt_mac(mac)));
        Ok(())
    }

    fn host_gone(&mut self, mac: &Mac) {
        let me = self.mac;
        let Some(net) = self.hosting.net.as_mut() else { return };
        let Some(i) = net.rooms.iter().position(|r| r.guest.mac == *mac) else { return };
        let r = net.rooms.remove(i);
        let last = net.rooms.is_empty();
        self.ba_end_of(r.id);
        let mut steps = alloc::vec![(cmd::TX_FLUSH, ap::flush(r.id))];
        if r.keyed {
            let key = Key::Guest { id: r.id, mfp: r.guest.protects };
            steps.push((cmd::SEC_KEY, key.remove()));
        }
        for tid in [ap::DATA_TID, cmd::MGMT_TID] {
            steps.push((cmd::SCD_QUEUE_CONFIG, cmd::scd_queue_remove(1 << r.id, tid)));
        }
        steps.push((cmd::STA_REMOVE, ap::station_remove(r.id)));
        if last {
            steps.push((cmd::MAC_CONFIG, ap::mac_config(cmd::MODIFY, me, false)));
        }
        self.host_steps(steps);
        self.hosting.spare.extend([r.data, r.frames]);
        self.note(&format!("guest {} gone", crate::boot::fmt_mac(mac)));
    }

    /// Einen Verwaltungsrahmen senden: mit dem Schlüssel des Gastes über seine Warteschlange, sonst
    /// mit der niedrigsten Rate über die der Verwaltungsrahmen.
    pub fn host_frame(&mut self, mut f: Vec<u8>) -> Result<(), String> {
        self.alive()?;
        let to: Mac = f.get(4..10).and_then(|m| m.try_into().ok()).ok_or("no frame")?;
        let net = self.hosting.net.as_mut().ok_or("no access point")?;
        if f.len() < 24 {
            return Err(String::from("no frame"));
        }
        net.seq = (net.seq + 1) & 0x0fff;
        f[22..24].copy_from_slice(&(net.seq << 4).to_le_bytes());
        let guarded = |r: &&mut Room| r.guest.mac == to && r.keyed && r.guest.protects;
        if let Some(room) = net.rooms.iter_mut().find(guarded).filter(|_| ap::robust(&f)) {
            f[1] |= (frame::FC_PROTECTED >> 8) as u8;
            let (h, b) = f.split_at(24);
            return room.frames.frame(&self.t.h, (h, b), FIRST, 0);
        }
        let (h, b) = f.split_at(24);
        let rate = ap::lowest_rate(net.at.band());
        net.frames.frame(&self.t.h, (h, b), PLAIN | FIRST | RATE, rate)
    }

    /// Ein Ethernet-Rahmen an einen Gast oder an alle. Ist die Warteschlange eines Gastes voll (er
    /// schläft oder ist zu langsam), fällt der Rahmen weg: die anderen warten nicht auf ihn.
    pub fn host_send(&mut self, eth: &[u8], encrypt: bool) -> Result<(), String> {
        self.alive()?;
        let me = self.mac;
        let net = self.hosting.net.as_mut().ok_or("no access point")?;
        let to: Mac = eth.get(..6).and_then(|m| m.try_into().ok()).ok_or("frame too short")?;
        let eapol = eth.get(12..14) == Some(&ETH_P_PAE.to_be_bytes()[..]);
        let r = if is_group(&to) {
            // niemand da – oder noch kein Schlüssel: im Klaren geht nichts hinaus
            let keyed = net.keys.iter().any(|k| matches!(k, Key::Group(_)));
            if !keyed || !net.rooms.iter().any(|r| r.open) {
                return Ok(());
            }
            net.seq = (net.seq + 1) & 0x0fff;
            let (h, b) = ap::to_guest(eth, me, false, true, net.seq).ok_or("frame too short")?;
            net.group.frame(&self.t.h, (&h, &b), RATE, ap::lowest_rate(net.at.band()))
        } else {
            let room = net.rooms.iter_mut().find(|r| r.guest.mac == to && (r.open || eapol));
            let Some(room) = room else {
                net.count.refused += 1;
                return Ok(());
            };
            let keyed = room.keyed && (encrypt || !eapol);
            room.seq = (room.seq + 1) & 0x0fff;
            let f = ap::to_guest(eth, me, room.guest.qos, keyed, room.seq);
            let (h, b) = f.ok_or("frame too short")?;
            let flags = if keyed { 0 } else { PLAIN } | if eapol { FIRST } else { 0 };
            room.data.frame(&self.t.h, (&h, &b), flags, 0)
        };
        *(if r.is_ok() { &mut net.count.sent } else { &mut net.count.full }) += 1;
        // (EAPOL geht beim Ausbleiben noch einmal hinaus, `netd` soll es wissen)
        if eapol {
            r
        } else {
            Ok(())
        }
    }

    /// Ein empfangener Rahmen; Baken und Antworten anderer Netze gehen niemanden an.
    pub fn host_in(&mut self, m: &rx::Mpdu<'_>, same_pn: bool) {
        let fc = m.frame_control();
        match fc & 0x00fc {
            frame::FC_BEACON | frame::FC_PROBE_RESP => {}
            _ if fc & 0x000c == 0 => self.host_heard(m),
            _ if fc & 0x000c == 0x0008 => self.host_data(m, same_pn),
            _ => {}
        }
    }

    /// Ein Verwaltungsrahmen einer Station: Bündelung hier, alles andere für `netd`.
    fn host_heard(&mut self, m: &rx::Mpdu<'_>) {
        let protected = m.frame_control() & frame::FC_PROTECTED != 0;
        if protected && !m.decrypted {
            return;
        }
        let from: Mac = core::array::from_fn(|i| m.header[10 + i]);
        let now = crate::platform().now_ms();
        let protects = self.room(&from).map(|r| {
            (r.heard, r.signal) = (now, m.signal_dbm);
            r.guest.protects
        });
        if m.frame_control() & 0x00fc == frame::FC_ACTION && m.body.first() == Some(&3) {
            // (Block Ack gilt nur geschützt, wenn der Schutz der Verwaltungsrahmen vereinbart ist)
            if protects.is_some_and(|p| !p || protected) {
                self.block_ack_action(from, m.body, protected);
            }
            return;
        }
        let waiting = self.events.iter().filter(|e| matches!(e, Event::Heard { .. })).count();
        if waiting < MOST_WAITING {
            self.events.push_back(Event::Heard { signal_dbm: m.signal_dbm, frame: m.to_vec() });
        }
    }

    /// Ankunft eines Datenrahmens (vor dem Umordnen): `None`, wenn der Gast ihn wiederholt sandte.
    pub fn host_arrive(&mut self, m: &rx::Mpdu<'_>) -> Option<bool> {
        let fc = m.frame_control();
        let data = fc & 0x000c == 0x0008 && fc & 0x0040 == 0;
        let from: Mac = core::array::from_fn(|i| m.header[10 + i]);
        match self.room(&from).filter(|_| data) {
            Some(r) => r.repeats.arrive(m.header, m.subframe),
            None => Some(false),
        }
    }

    /// Ein Datenrahmen: nur von einem offenen Gast, nur entschlüsselt, jede Paketnummer einmal, und
    /// nur an dieses Gerät oder an alle. EAPOL geht an `netd`.
    fn host_data(&mut self, m: &rx::Mpdu<'_>, same_pn: bool) {
        let (me, now) = (self.mac, crate::platform().now_ms());
        let from: Mac = core::array::from_fn(|i| m.header[10 + i]);
        let Some(net) = self.hosting.net.as_mut() else { return };
        if m.header.get(4..10) != Some(&me[..]) || is_group(&from) {
            return;
        }
        let Some(r) = net.rooms.iter_mut().find(|r| r.guest.mac == from) else {
            if now >= net.stray {
                net.stray = now + STRAY_EVERY;
                self.events.push_back(Event::Stray { from });
            }
            return;
        };
        (r.heard, r.signal) = (now, m.signal_dbm);
        let eapol = frame::ethertype(m.body) == Some(ETH_P_PAE);
        if (r.keyed && !m.decrypted) || !(r.open || eapol) {
            // (ein leerer Rahmen sagt nur, dass er da ist oder schlafen geht)
            net.count.refused += u64::from(m.frame_control() & 0x0040 == 0);
            return;
        }
        if let Some((_, pn)) = m.ccmp {
            if !guard::place(m.header).is_some_and(|at| r.pn.admit(at, pn, same_pn)) {
                net.count.replayed += 1;
                return;
            }
        }
        let Some(eth) = ap::from_guest(m.header, m.body, m.amsdu) else { return };
        if eapol {
            self.events.push_back(Event::Eapol { from, frame: eth[14..].to_vec() });
        } else if eth[..6] == me || is_group(&eth[..6]) {
            net.count.received += 1;
            self.rx_push(eth);
        } else {
            net.count.refused += 1;
        }
    }
}

impl Wlan {
    /// Die Meldung der Firmware über eine gesendete Bake.
    pub(crate) fn beacon_sent(&mut self, p: &rx::Packet<'_>) -> bool {
        let net = self.hosting.net.as_mut().filter(|_| p.is(ap::BEACON_SENT));
        net.map(|n| n.count.beacons += 1).is_some()
    }
}

/// Ein Auftrag an die Karte als Zugangspunkt.
pub fn order(order: Order) -> Result<(), String> {
    crate::dev::with(|w| w.host(order)).unwrap_or_else(|| Err(String::from("no wifi")))
}

/// Die Gäste des Zugangspunkts.
pub fn guests() -> Vec<Seen> {
    crate::dev::with(|w| w.hosting.guests(crate::platform().now_ms())).unwrap_or_default()
}

mod order;
mod text;
pub use order::{Asked, Order, Seen};
#[cfg(test)]
mod tests;
