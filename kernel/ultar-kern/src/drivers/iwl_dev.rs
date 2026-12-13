//! Intel-WLAN im Betrieb (MLD-Firmware, BE200): Grundeinstellungen nach dem Start, Netzsuche,
//! Verbinden als Station (offene Authentisierung, Assoziation – die SME liegt im Kern), Schlüssel,
//! Datenverkehr und die Ereignisse für `nl80211`. Den WPA-Handschlag führt `ultar-netd` über den
//! Kontroll-Port (EAPOL-Rahmen über nl80211), die Adresse holt der DHCP-Client des Kerns.
//!
//! Die Nutzlasten der Firmware-Befehle und die 802.11-Rahmen baut `ultar-iwl` (rein, getestet);
//! hier liegen Ablauf und Zustand. Raten: 802.11a/g, 802.11n und 802.11ac (`iwl_ht.rs`); HE folgt.

use super::iwl_trans::{Trans, TxQ};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;
use ultar_iwl::cmd::{self, Link, ScanChannel};
use ultar_iwl::frame::{self, Bss, Mgmt};
use ultar_iwl::{rx, Mac};

/// Die eine WLAN-Karte im Betrieb (`None`: keine oder nicht gestartet).
pub(super) static WLAN: Mutex<Option<Wlan>> = Mutex::new(None);

/// Sendebefehl-Flags (`IWL_TX_FLAGS_*`).
const TX_ENCRYPT_DIS: u16 = 1 << 1;
const TX_HIGH_PRI: u16 = 1 << 2;
/// Offload: Länge des MAC-Kopfs in 16-Bit-Wörtern ab Bit 8, Auffüllen nach dem Kopf (Bit 13).
const OFFLOAD_PAD: u32 = 1 << 13;
/// Größe des Sendebefehls vor dem Rahmen (`iwl_tx_cmd` v10–12).
const TX_CMD_LEN: usize = 28;
/// Ethernet-Typ von EAPOL.
pub const ETH_P_PAE: u16 = 0x888e;
/// Nach so vielen verpassten Baken in Folge gilt der Zugangspunkt als weg (wie Linux).
const MISSED_BEACONS_LOST: u32 = 19;
/// … und davon mindestens so viele, seit zuletzt überhaupt etwas ankam.
const MISSED_SINCE_RX: u32 = 6;
/// So viele empfangene Rahmen warten höchstens auf das Netz (ältere fallen weg).
const RX_QUEUE: usize = 256;

/// Was `nl80211` an Ereignissen weitergibt.
#[derive(Clone, Debug)]
pub enum Event {
    /// Die Netzsuche ist fertig.
    ScanDone,
    /// Die Verbindung ist weg (Grund nach 802.11).
    Disconnected { reason: u16, by_ap: bool },
    /// Ein EAPOL-Rahmen vom Zugangspunkt (für den Handschlag in `netd`).
    Eapol { from: Mac, frame: Vec<u8> },
    /// Ein Authentisierungsrahmen des Zugangspunkts (SAE führt `netd`): der ganze 802.11-Rahmen.
    AuthFrame { frame: Vec<u8> },
}

/// Der verbundene Zugangspunkt.
pub(super) struct Ap {
    pub(super) bssid: Mac,
    pub(super) channel: u8,
    /// Schlüssel für Unicast liegt in der Karte: Datenrahmen gehen verschlüsselt.
    pub(super) pairwise: bool,
    /// Gruppenschlüssel in der Karte (Index).
    pub(super) group_keys: Vec<super::iwl_keys::GroupKey>,
    /// Station und Warteschlangen des Zugangspunkts sind in der Firmware angelegt.
    pub(super) station: bool,
    /// Der Sitzungsschutz (Funk bleibt auf dem Kanal) läuft; ein zweites Entfernen lässt die
    /// Firmware abstürzen (UMAC 0x201010a3).
    pub(super) session: bool,
    /// Der Sitzungsschutz hat begonnen: der Funk steht auf dem Kanal des Zugangspunkts.
    pub(super) on_channel: bool,
    /// Die Assoziation steht.
    pub(super) associated: bool,
    /// Der Port ist offen (nach dem Handschlag oder bei einem offenen Netz).
    pub(super) authorized: bool,
    pub(super) signal_dbm: i8,
    /// Der Link, wie er zuletzt in der Firmware eingestellt wurde (der Abbau nennt dieselben Werte).
    pub(super) link: Option<Link>,
    /// Der Zugangspunkt, wie die Suche ihn sah.
    pub(super) bss: Bss,
    /// Die Authentisierung führt `netd` (SAE): Authentisierungsrahmen gehen als Ereignis hinauf.
    pub(super) external_auth: bool,
    /// Schutz der Verwaltungsrahmen.
    pub(super) mfp: Mfp,
    /// Funkkanal und 802.11n.
    pub(super) radio: Radio,
}

/// Schutz der Verwaltungsrahmen einer Verbindung (WPA3).
#[derive(Default)]
pub(super) struct Mfp {
    /// Der Schutz ist ausgehandelt.
    pub(super) on: bool,
    /// Integritäts-Gruppenschlüssel in der Karte (Index 4/5).
    pub(super) igtks: Vec<u8>,
    /// Eigene SA Query (Kennung, Frist): läuft sie ohne Antwort ab, kennt der Zugangspunkt uns nicht mehr.
    pub(super) sa_query: Option<([u8; 2], u64)>,
}

/// Funkkanal einer Verbindung.
#[derive(Default)]
pub(super) struct Radio {
    /// 802.11n: was der Zugangspunkt bietet (`None`: nur die alten Raten).
    pub(super) ht: Option<ultar_iwl::ht::HtPeer>,
    /// 802.11ac: was der Zugangspunkt bietet (`None`: höchstens 802.11n).
    pub(super) vht: Option<ultar_iwl::vht::VhtPeer>,
    /// Der Zugangspunkt bietet 802.11ac, es blieb nach einem gescheiterten Versuch aber aus.
    pub(super) vht_skipped: bool,
    /// Wann der Port geöffnet wurde (`None`: nie).
    pub(super) opened_at: Option<u64>,
    /// Empfangene Datenrahmen seit dem Öffnen des Ports.
    pub(super) rx_open: u32,
    /// Breite und Lage des Hauptkanals, mit denen der Funkkanal angelegt wurde.
    pub(super) phy: (u8, u8),
}

impl Ap {
    pub(super) fn new(bss: &Bss) -> Ap {
        Ap {
            bssid: bss.bssid,
            channel: bss.channel,
            pairwise: false,
            group_keys: Vec::new(),
            station: false,
            session: false,
            on_channel: false,
            associated: false,
            authorized: false,
            signal_dbm: bss.signal_dbm,
            link: None,
            bss: bss.clone(),
            external_auth: false,
            mfp: Mfp::default(),
            radio: Radio::default(),
        }
    }
}

pub struct Wlan {
    pub(super) t: Trans,
    pub mac: Mac,
    pub(super) scan: Vec<Bss>,
    pub(super) scanning: bool,
    pub(super) scan_uid: u32,
    pub(super) ap: Option<Ap>,
    pub(super) mgmt_q: TxQ,
    pub(super) data_q: TxQ,
    /// Folgenummern, gebündelte Rahmen, Zähler des Datenwegs (`iwl_ba.rs`).
    pub(super) dp: super::iwl_ba::DataPath,
    pub(super) mgmt_in: VecDeque<Mgmt>,
    pub(super) rx_eth: VecDeque<Vec<u8>>,
    pub(super) events: VecDeque<Event>,
    pub(super) log: String,
    /// Die Firmware ist abgestürzt; `poll` startet sie neu.
    pub(super) dead: bool,
    /// Abgelehnte Senderahmen (Port zu, Warteschlange voll).
    pub(super) tx_errors: u32,
}

impl Wlan {
    pub(super) fn note(&mut self, s: &str) {
        if self.log.len() > 8192 {
            let cut = self.log.len() - 4096;
            let at = self.log[cut..].find('\n').map_or(cut, |i| cut + i + 1);
            self.log.drain(..at);
        }
        self.log += &format!("[{}] {s}\n", crate::arch::uptime_ms());
    }

    pub(super) fn send(&mut self, id: cmd::Id, payload: &[u8]) -> Result<Vec<u8>, String> {
        if self.dead {
            return Err(String::from("firmware stopped, restart pending"));
        }
        let r = self.t.send(id, payload);
        if r.is_err() {
            self.check_alive();
        }
        r
    }

    /// Firmware-Fehler (CSR_INT.SW_ERR)? Dann ist die Karte bis zum Wiederanlauf (`poll`) aus.
    fn check_alive(&mut self) {
        if !self.dead && self.t.h.fw_failed() {
            self.dead = true;
            let s = format!("firmware error{}", self.t.fw_error());
            crate::kprintln!("[wlan] {s}");
            self.note(&s);
        }
    }

    /// Grundeinstellungen nach INIT_COMPLETE (wie `iwl_mld_config_fw` und das Anlegen der
    /// Station-Schnittstelle): Antennen, Bluetooth-Koexistenz, SoC, Suche, Land, MAC und Link.
    fn configure(&mut self) -> Result<(), String> {
        self.send(cmd::SHARED_MEM_CFG, &[])?;
        self.send(cmd::TX_ANT_CONFIG, &cmd::tx_ant_config(3))?;
        self.send(cmd::BT_CONFIG, &cmd::bt_config())?;
        self.send(cmd::SOC_CONFIG, &cmd::soc_config())?;
        self.send(cmd::SCAN_CFG, &cmd::scan_config(3, 3))?;
        self.send(cmd::POWER_TABLE, &cmd::device_power())?;
        self.send(cmd::MCC_UPDATE, &cmd::mcc_update(*b"ZZ"))?;
        let mac = self.mac;
        self.send(
            cmd::MAC_CONFIG,
            &cmd::mac_config(
                cmd::ADD,
                mac,
                cmd::FILTER_ACCEPT_GRP | cmd::FILTER_ACCEPT_BEACON,
                None,
            ),
        )?;
        self.send(
            cmd::LINK_CONFIG,
            &cmd::link_config(cmd::ADD, &Link::new(mac)),
        )?;
        let mut l = Link::new(mac);
        l.modify = cmd::link_modify::RATES | cmd::link_modify::PROTECT;
        self.send(cmd::LINK_CONFIG, &cmd::link_config(cmd::MODIFY, &l))?;
        self.note("configured");
        Ok(())
    }

    /// Alles Eingetroffene verarbeiten.
    pub(super) fn pump(&mut self) {
        if self.dead {
            return;
        }
        self.check_alive();
        self.t.poll();
        while let Some(raw) = self.t.pending.pop_front() {
            self.dispatch(&raw);
        }
    }

    fn dispatch(&mut self, raw: &[u8]) {
        let Some(p) = rx::packet(raw) else { return };
        if self.datapath_notif(&p) {
            return;
        }
        if p.is(cmd::notif::RX_MPDU) {
            if let Some(m) = rx::mpdu(p.payload) {
                // TKIP-Gruppenrahmen, dann wiederholte Rahmen (vor dem Umordnen), dann Block Ack
                let same_pn = if super::iwl_keys::admit(self.ap.as_mut(), &m) {
                    self.rx_arrive(&m)
                } else {
                    None
                };
                if let Some(same) = same_pn.filter(|&same| !self.ba_rx_frame(raw, &m, same)) {
                    self.frame_in(&m, same);
                }
            }
        } else if p.is(cmd::notif::SCAN_COMPLETE) && p.seq & 0x8000 != 0 {
            if self.scanning {
                self.scanning = false;
                let s = format!("scan done: {} networks", self.scan.len());
                self.note(&s);
                self.events.push_back(Event::ScanDone);
            }
        } else if p.is(cmd::notif::SESSION_PROTECTION) {
            // Nutzlast: Link, Status, Beginn (1) oder Ende (0), Art
            // läuft nur nach „Erfolg“ und „Beginn“; ein nicht eingeplanter Schutz meldet sich ebenfalls
            let set = |o: usize| p.payload.get(o..o + 4).is_some_and(|x| x != [0, 0, 0, 0]);
            let running = set(4) && set(8);
            if let Some(a) = self.ap.as_mut() {
                a.session = running;
                a.on_channel = running;
            }
        } else if p.is(cmd::notif::MISSED_BEACONS) {
            // Nutzlast: Link, verpasste Baken seit dem letzten Empfang, verpasste Baken in Folge
            let word = |o: usize| {
                p.payload
                    .get(o..o + 4)
                    .map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
            };
            let (since_rx, missed) = (word(4), word(8));
            // wie Linux: verloren erst, wenn auch sonst nichts mehr ankommt – und nicht während einer Suche
            if missed >= MISSED_BEACONS_LOST
                && since_rx >= MISSED_SINCE_RX
                && !self.scanning
                && self.ap.is_some()
            {
                let s = format!("access point lost ({missed} beacons missed)");
                self.note(&s);
                self.teardown();
                self.events.push_back(Event::Disconnected {
                    reason: 4,
                    by_ap: false,
                });
            }
        }
    }

    /// `same_pn`: ein späterer A-MSDU-Teilrahmen, der die Paketnummer des vorigen tragen darf.
    pub(super) fn frame_in(&mut self, m: &rx::Mpdu<'_>, same_pn: bool) {
        let fc = m.frame_control();
        if fc & 0x000c == 0 {
            // Verwaltung
            let st = fc & 0x00fc;
            if st == frame::FC_BEACON || st == frame::FC_PROBE_RESP {
                if let Some(b) = frame::parse_bss(&m.to_vec(), m.channel, m.signal_dbm) {
                    if let Some(ap) = self.ap.as_mut().filter(|a| a.bssid == b.bssid) {
                        ap.signal_dbm = b.signal_dbm;
                    }
                    if self.scanning {
                        match self.scan.iter_mut().find(|x| x.bssid == b.bssid) {
                            Some(x) => *x = b,
                            None => self.scan.push(b),
                        }
                    }
                }
                return;
            }
            self.mgmt_frame(m);
            return;
        }
        // Daten nur vom verbundenen Zugangspunkt
        let from_ap = self
            .ap
            .as_ref()
            .is_some_and(|a| m.header.get(10..16) == Some(&a.bssid[..]));
        if !from_ap || !self.rx_fresh(m, same_pn) {
            return;
        }
        let Some(ap) = self.ap.as_ref() else { return };
        if frame::ethertype(m.body) == Some(ETH_P_PAE) {
            let mut from = [0u8; 6];
            from.copy_from_slice(&m.header[16..22]);
            let s = format!("eapol in, {} bytes", m.body.len() - 8);
            self.events.push_back(Event::Eapol {
                from,
                frame: m.body[8..].to_vec(),
            });
            self.note(&s);
            return;
        }
        if !ap.authorized || (ap.pairwise && !m.decrypted) {
            if ap.authorized {
                self.dp.rx_count.undecrypted = self.dp.rx_count.undecrypted.saturating_add(1);
            }
            return;
        }
        self.count_rx(m);
        if let Some(eth) = frame::from_80211(m.header, m.body, m.amsdu) {
            if self.rx_eth.len() >= RX_QUEUE {
                self.rx_eth.pop_front();
            }
            self.rx_eth.push_back(eth);
            if let Some(a) = self.ap.as_mut() {
                a.radio.rx_open = a.radio.rx_open.saturating_add(1);
            }
        }
    }

    /// Einen fertigen Rahmen einreihen: Sendebefehl (`len`, `flags`, `offload`), Kopf, Auffüllung, Rumpf.
    fn tx(&mut self, data: bool, header: &[u8], body: &[u8], flags: u16) -> Result<(), String> {
        let pad = if header.len() % 4 != 0 { 2 } else { 0 };
        let len = (header.len() + body.len()) as u16;
        let mut offload = ((header.len() / 2) as u32) << 8;
        if pad != 0 {
            offload |= OFFLOAD_PAD;
        }
        let mut c = Vec::with_capacity(TX_CMD_LEN + header.len() + pad + body.len());
        c.extend_from_slice(&len.to_le_bytes());
        c.extend_from_slice(&flags.to_le_bytes());
        c.extend_from_slice(&offload.to_le_bytes());
        c.extend_from_slice(&[0u8; TX_CMD_LEN - 8]); // dram_info, rate_n_flags (die Firmware wählt), Zeitstempel
        c.extend_from_slice(header);
        c.extend_from_slice(&[0u8; 2][..pad]);
        c.extend_from_slice(body);
        let q = if data {
            &mut self.data_q
        } else {
            &mut self.mgmt_q
        };
        q.push(&self.t.h, &c, len)
    }

    /// Einen Verwaltungsrahmen senden; mit gesetztem Schutz-Bit verschlüsselt ihn die Karte.
    pub(super) fn tx_mgmt(&mut self, f: &[u8]) -> Result<(), String> {
        let (h, b) = f.split_at(24.min(f.len()));
        let protected = f.len() > 1 && u16::from_le_bytes([f[0], f[1]]) & frame::FC_PROTECTED != 0;
        self.tx(
            false,
            h,
            b,
            if protected {
                TX_HIGH_PRI
            } else {
                TX_ENCRYPT_DIS | TX_HIGH_PRI
            },
        )
    }

    pub(super) fn next_seq(&mut self) -> u16 {
        self.dp.seq = (self.dp.seq + 1) & 0x0fff;
        self.dp.seq
    }

    /// Eine Suche über alle Kanäle starten (DFS-Kanäle nur hörend).
    fn scan_start(&mut self) -> Result<(), String> {
        if self.scanning {
            return Ok(());
        }
        let chans: Vec<ScanChannel> = ultar_iwl::SCAN_CHANNELS
            .iter()
            .map(|&c| ScanChannel {
                channel: c,
                active: !ultar_iwl::dfs(c),
            })
            .collect();
        self.scan_uid = self.scan_uid.wrapping_add(1) % 4;
        let req = cmd::scan_request(self.scan_uid, self.mac, &chans, self.ap.is_some());
        self.scan.clear();
        self.scanning = true;
        if let Err(e) = self.send(cmd::SCAN_REQ, &req) {
            self.scanning = false;
            return Err(e);
        }
        self.note("scan started");
        Ok(())
    }

    /// Wartet bis `ms` auf eine Verwaltungsantwort, die `want` erfüllt.
    pub(super) fn await_mgmt(&mut self, ms: u64, want: impl Fn(&Mgmt) -> bool) -> Option<Mgmt> {
        let end = crate::arch::uptime_ms() + ms;
        loop {
            self.pump();
            if let Some(i) = self.mgmt_in.iter().position(&want) {
                return self.mgmt_in.remove(i);
            }
            if crate::arch::uptime_ms() >= end {
                return None;
            }
            crate::arch::pause();
        }
    }

    /// Sende-Warteschlange `tid` für die Station des Zugangspunkts in der Firmware anlegen.
    pub(super) fn add_queue(&mut self, data: bool) -> Result<(), String> {
        let tid = if data { 0 } else { cmd::MGMT_TID };
        let q = if data { &self.data_q } else { &self.mgmt_q };
        let payload = cmd::scd_queue_add(
            1 << cmd::AP_STA_ID,
            tid,
            q.slots(),
            q.bc_addr(),
            q.tfd_addr(),
        );
        let a = self.send(cmd::SCD_QUEUE_CONFIG, &payload)?;
        let id = a.get(0..2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]));
        let wp = a.get(4..6).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]));
        let q = if data {
            &mut self.data_q
        } else {
            &mut self.mgmt_q
        };
        q.reset(id, wp as usize);
        Ok(())
    }

    /// Ein Ethernet-Rahmen ins WLAN (nach dem Öffnen des Ports; EAPOL auch davor).
    pub(super) fn send_eth(&mut self, eth: &[u8], encrypt: bool) -> Result<(), String> {
        let ap = self.ap.as_ref().ok_or("not connected")?;
        let eapol = eth.len() >= 14 && u16::from_be_bytes([eth[12], eth[13]]) == ETH_P_PAE;
        if !ap.authorized && !eapol {
            return Err(String::from("port closed"));
        }
        let protected = encrypt && ap.pairwise;
        let bssid = ap.bssid;
        let seq = self.dp.next_data_seq();
        let (h, b) = frame::to_80211(eth, bssid, protected, seq).ok_or("frame too short")?;
        let mut flags = if protected { 0 } else { TX_ENCRYPT_DIS };
        if eapol {
            flags |= TX_HIGH_PRI;
            let s = format!("eapol out, {} bytes", eth.len() - 14);
            self.note(&s);
        }
        self.tx(true, &h, &b, flags)
    }

    fn text(&self) -> String {
        let mut t = format!("mac {}\n", super::iwl_boot::fmt_mac(&self.mac));
        match &self.ap {
            Some(a) => {
                t += &format!(
                    "state {} bssid {} channel {} signal {} dBm\n",
                    if a.authorized {
                        "connected"
                    } else {
                        "associated"
                    },
                    super::iwl_boot::fmt_mac(&a.bssid),
                    a.channel,
                    a.signal_dbm
                );
                let (standard, width, mbit) = super::iwl_ht::mode(&a.radio);
                t += &format!("mode 802.11{standard} {width} MHz, up to {mbit} Mbit/s\n");
                t += &super::iwl_keys::text(a);
            }
            None => {
                t += if self.scanning {
                    "state scanning\n"
                } else {
                    "state idle\n"
                }
            }
        }
        for b in &self.scan {
            let ssid = core::str::from_utf8(b.ssid()).unwrap_or("?");
            let sec = if b.rsn().is_some() {
                "rsn"
            } else if b.capability & 0x10 != 0 {
                "wep"
            } else {
                "open"
            };
            t += &format!(
                "bss {} ch {} {} dBm {} {:?}\n",
                super::iwl_boot::fmt_mac(&b.bssid),
                b.channel,
                b.signal_dbm,
                sec,
                ssid
            );
        }
        t += &format!(
            "tx refused {} busy drops {} inflight {}/{}\n",
            self.tx_errors,
            BUSY_DROPS.load(core::sync::atomic::Ordering::Relaxed),
            self.mgmt_q.inflight(),
            self.data_q.inflight()
        );
        t += &self.ba_text();
        t += &self.log;
        t
    }
}

/// Nach dem Start der Firmware (`iwl_boot::start`): Grundeinstellungen, dann ist die Karte bereit.
pub fn install(t: Trans) -> Result<Mac, String> {
    let mac = super::iwl_boot::mac(&t.h);
    let (mgmt_q, data_q) = (TxQ::alloc(&t.h)?, TxQ::alloc(&t.h)?);
    let mut w = Wlan {
        t,
        mac,
        scan: Vec::new(),
        scanning: false,
        scan_uid: 0,
        ap: None,
        mgmt_q,
        data_q,
        dp: Default::default(),
        mgmt_in: VecDeque::new(),
        rx_eth: VecDeque::new(),
        events: VecDeque::new(),
        log: String::new(),
        dead: false,
        tx_errors: 0,
    };
    w.configure()?;
    let mut g = WLAN.lock();
    // Wiederanlauf: Verlauf und offene Ereignisse bleiben, eine Verbindung ist weg
    if let Some(old) = g.take() {
        w.log = old.log;
        w.events = old.events;
        if old.ap.is_some() {
            w.events.push_back(Event::Disconnected {
                reason: 1,
                by_ap: false,
            });
        }
        w.note("firmware restarted");
    }
    *g = Some(w);
    Ok(mac)
}

/// Aus der Netzabfrage des Kerns: Eingetroffenes verarbeiten (ohne zu warten, wenn die Karte belegt ist).
pub fn poll() {
    let dead = match WLAN.try_lock() {
        Some(mut g) => g.as_mut().is_some_and(|w| {
            w.pump();
            w.sa_query_tick();
            w.dead
        }),
        None => false,
    };
    if dead {
        restart();
    }
}

/// Wiederanlauf nach einem Firmware-Absturz: frühestens alle 3 s, höchstens `MAX_RESTARTS` Mal in
/// Folge ohne eine gelungene Verbindung dazwischen (dann bleibt die Karte aus).
fn restart() {
    use core::sync::atomic::Ordering;
    let now = crate::arch::uptime_ms();
    if now < NEXT_RESTART.load(Ordering::Relaxed)
        || RESTARTS.load(Ordering::Relaxed) >= MAX_RESTARTS
    {
        return;
    }
    NEXT_RESTART.store(now + 3000, Ordering::Relaxed);
    RESTARTS.fetch_add(1, Ordering::Relaxed);
    super::gen_iwl::restart();
}

/// Eine Verbindung steht: die Zählung der Wiederanläufe beginnt neu.
pub(super) fn healthy() {
    RESTARTS.store(0, core::sync::atomic::Ordering::Relaxed);
}

/// Senderahmen, die verloren gingen, weil die Karte belegt war.
pub(super) static BUSY_DROPS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static NEXT_RESTART: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static RESTARTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
const MAX_RESTARTS: u32 = 5;

/// Mit der Karte arbeiten (wartet auf die Sperre).
pub fn with<R>(f: impl FnOnce(&mut Wlan) -> R) -> Option<R> {
    WLAN.lock().as_mut().map(f)
}

/// Ob eine Karte im Betrieb ist.
pub fn present() -> bool {
    WLAN.lock().is_some()
}

pub fn mac() -> Option<Mac> {
    with(|w| w.mac)
}
pub fn scan() -> Result<(), String> {
    with(|w| w.scan_start()).unwrap_or_else(|| Err(String::from("no wifi")))
}
pub fn scan_results() -> Vec<Bss> {
    with(|w| w.scan.clone()).unwrap_or_default()
}
pub fn connect(bssid: Mac, ssid: &[u8], rsn: Option<&[u8]>) -> Result<(), String> {
    with(|w| w.connect(bssid, ssid, rsn)).unwrap_or_else(|| Err(String::from("no wifi")))
}
/// Einen Authentisierungsrahmen an `bssid` senden (SAE in `netd`); der erste richtet die Verbindung ein.
pub fn authenticate(
    bssid: Mac,
    algorithm: u16,
    transaction: u16,
    status: u16,
    body: &[u8],
) -> Result<(), String> {
    with(|w| w.auth_frame(bssid, algorithm, transaction, status, body))
        .unwrap_or_else(|| Err(String::from("no wifi")))
}
/// Nach einer Authentisierung über `authenticate`: assoziieren (`mfp`: Verwaltungsrahmen schützen).
pub fn associate(bssid: Mac, ssid: &[u8], rsn: Option<&[u8]>, mfp: bool) -> Result<(), String> {
    with(|w| w.associate_after_auth(bssid, ssid, rsn, mfp))
        .unwrap_or_else(|| Err(String::from("no wifi")))
}
pub fn disconnect(reason: u16) {
    with(|w| w.disconnect(reason));
}
/// Trennen, wenn die Karte gerade frei ist; `false`: belegt, später nochmal.
pub fn try_disconnect(reason: u16) -> bool {
    let Some(mut g) = WLAN.try_lock() else {
        return false;
    };
    if let Some(w) = g.as_mut() {
        w.disconnect(reason);
    }
    true
}
pub fn send_eapol(to: Mac, eapol: &[u8], encrypt: bool) -> Result<(), String> {
    with(|w| {
        let mut eth = Vec::with_capacity(14 + eapol.len());
        eth.extend_from_slice(&to);
        eth.extend_from_slice(&w.mac);
        eth.extend_from_slice(&ETH_P_PAE.to_be_bytes());
        eth.extend_from_slice(eapol);
        w.send_eth(&eth, encrypt)
    })
    .unwrap_or_else(|| Err(String::from("no wifi")))
}
pub fn install_key(group: bool, idx: u8, key: &[u8], rsc: u64) -> Result<(), String> {
    with(|w| w.install_key(group, idx, key, rsc)).unwrap_or_else(|| Err(String::from("no wifi")))
}
pub fn authorize() -> Result<(), String> {
    with(|w| w.authorize()).unwrap_or_else(|| Err(String::from("no wifi")))
}
/// Verbunden: BSSID, Kanal, Signal.
pub fn link() -> Option<(Mac, u8, i8)> {
    with(|w| w.ap.as_ref().map(|a| (a.bssid, a.channel, a.signal_dbm))).flatten()
}
/// Das nächste Ereignis für nl80211 (ohne zu warten, wenn die Karte belegt ist).
pub fn try_next_event() -> Option<Event> {
    let mut g = WLAN.try_lock()?;
    let w = g.as_mut()?;
    w.pump();
    w.events.pop_front()
}
pub fn text() -> String {
    with(|w| w.text()).unwrap_or_default()
}
