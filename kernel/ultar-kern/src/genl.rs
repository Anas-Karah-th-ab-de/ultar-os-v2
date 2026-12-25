//! Generic Netlink (`AF_NETLINK`/`NETLINK_GENERIC`): der Controller (`nlctrl`, Familien nach Namen)
//! und der Teil von `nl80211`, den `ultar-netd` braucht – Schnittstellen, Netzsuche, Verbinden,
//! Trennen, EAPOL über den Kontroll-Port, Schlüssel, Port öffnen, Signal. Die Konstanten sind die
//! von `linux/nl80211.h` und `linux/genetlink.h` (die Gegenseite: `ultar-hal-netlink`).
//!
//! Die Sockets sind dieselben Datagramm-Warteschlangen wie die Route-Sockets (`rtnl.rs`): eine
//! Anfrage wird sofort beantwortet; Ereignisse (Suche fertig, getrennt, EAPOL) legt `poll` in die
//! Warteschlangen der Sockets, die der Gruppe beigetreten sind bzw. – EAPOL – des Besitzers der
//! Verbindung.

use crate::drivers::wlan::{self as iwl_dev, Event};
use crate::pipe::Pipe;
use alloc::string::String;
use alloc::sync::Weak;
use alloc::vec::Vec;
use spin::{Mutex, MutexGuard};

/// `NETLINK_GENERIC`.
pub const NETLINK_GENERIC: u64 = 16;
const GENL_ID_CTRL: u16 = 16;
/// Kennung der Familie `nl80211` in diesem Kern.
const NL80211_ID: u16 = 28;
/// Multicast-Gruppen von nl80211.
pub const GRP_SCAN: u32 = 1;
pub const GRP_MLME: u32 = 2;

const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const NLM_F_MULTI: u16 = 2;
const NLM_F_ACK: u16 = 4;
const NLM_F_DUMP: u16 = 0x300;

const EPERM: i32 = 1;
const ENOENT: i32 = 2;
const EIO: i32 = 5;
const EINVAL: i32 = 22;
const EBUSY: i32 = 16;
const ENODEV: i32 = 19;
const ENOTCONN: i32 = 107;
const EOPNOTSUPP: i32 = 95;

#[path = "genl/host.rs"]
mod host;
#[path = "genl/wish.rs"]
mod wish;

mod ctrl {
    pub const CMD_NEWFAMILY: u8 = 1;
    pub const CMD_GETFAMILY: u8 = 3;
    pub const FAMILY_ID: u16 = 1;
    pub const FAMILY_NAME: u16 = 2;
    pub const VERSION: u16 = 3;
    pub const HDRSIZE: u16 = 4;
    pub const MAXATTR: u16 = 5;
    pub const MCAST_GROUPS: u16 = 7;
    pub const GRP_NAME: u16 = 1;
    pub const GRP_ID: u16 = 2;
}

mod cmd {
    pub const GET_INTERFACE: u8 = 5;
    pub const NEW_INTERFACE: u8 = 7;
    pub const NEW_KEY: u8 = 11;
    pub const GET_STATION: u8 = 17;
    pub const SET_STATION: u8 = 18;
    pub const NEW_STATION: u8 = 19;
    pub const GET_SCAN: u8 = 32;
    pub const TRIGGER_SCAN: u8 = 33;
    pub const NEW_SCAN_RESULTS: u8 = 34;
    pub const AUTHENTICATE: u8 = 37;
    pub const ASSOCIATE: u8 = 38;
    pub const CONNECT: u8 = 46;
    pub const DISCONNECT: u8 = 48;
    pub const CONTROL_PORT_FRAME: u8 = 129;
}

mod attr {
    pub const WIPHY: u16 = 1;
    pub const IFINDEX: u16 = 3;
    pub const IFNAME: u16 = 4;
    pub const IFTYPE: u16 = 5;
    pub const MAC: u16 = 6;
    pub const KEY_DATA: u16 = 7;
    pub const KEY_IDX: u16 = 8;
    pub const KEY_CIPHER: u16 = 9;
    pub const KEY_SEQ: u16 = 10;
    pub const STA_INFO: u16 = 21;
    pub const IE: u16 = 42;
    pub const BSS: u16 = 47;
    pub const FRAME: u16 = 51;
    pub const SSID: u16 = 52;
    pub const AUTH_TYPE: u16 = 53;
    pub const REASON_CODE: u16 = 54;
    pub const KEY_TYPE: u16 = 55;
    pub const USE_MFP: u16 = 66;
    pub const STA_FLAGS2: u16 = 67;
    pub const DISCONNECTED_BY_AP: u16 = 71;
    pub const STATUS_CODE: u16 = 72;
    pub const CONTROL_PORT_ETHERTYPE: u16 = 102;
    pub const CONTROL_PORT_NO_ENCRYPT: u16 = 103;
    pub const AUTH_DATA: u16 = 156;
    pub const MAX: u32 = 330;
}

mod bss {
    pub const BSSID: u16 = 1;
    pub const FREQUENCY: u16 = 2;
    pub const BEACON_INTERVAL: u16 = 4;
    pub const CAPABILITY: u16 = 5;
    pub const INFORMATION_ELEMENTS: u16 = 6;
    pub const SIGNAL_MBM: u16 = 7;
}

const IFTYPE_STATION: u32 = 2;
const STA_FLAG_AUTHORIZED: u32 = 1 << 1;
const STA_INFO_SIGNAL: u16 = 7;

/// Der Socket, der die laufende Verbindung bestellt hat: er bekommt die EAPOL-Rahmen.
static OWNER: Mutex<Owner> = Mutex::new(None);
type Owner = Option<Weak<Pipe>>;

/// Eine Nachricht: Kopf (Länge wird zuletzt gesetzt), genl-Kopf, Attribute.
struct Msg(Vec<u8>);

impl Msg {
    fn new(typ: u16, flags: u16, seq: u32, port: u32) -> Msg {
        let mut v = Vec::with_capacity(128);
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(&typ.to_le_bytes());
        v.extend_from_slice(&flags.to_le_bytes());
        v.extend_from_slice(&seq.to_le_bytes());
        v.extend_from_slice(&port.to_le_bytes());
        Msg(v)
    }
    fn genl(typ: u16, command: u8, flags: u16, seq: u32, port: u32) -> Msg {
        let mut m = Msg::new(typ, flags, seq, port);
        m.0.extend_from_slice(&[command, 1, 0, 0]);
        m
    }
    fn attr(mut self, typ: u16, data: &[u8]) -> Msg {
        put_attr(&mut self.0, typ, data);
        self
    }
    fn u16(self, typ: u16, v: u16) -> Msg {
        self.attr(typ, &v.to_le_bytes())
    }
    fn u32(self, typ: u16, v: u32) -> Msg {
        self.attr(typ, &v.to_le_bytes())
    }
    fn finish(mut self, out: &mut Vec<u8>) {
        let len = self.0.len() as u32;
        self.0[0..4].copy_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&self.0);
    }
}

fn put_attr(v: &mut Vec<u8>, typ: u16, data: &[u8]) {
    let len = 4 + data.len();
    v.extend_from_slice(&(len as u16).to_le_bytes());
    v.extend_from_slice(&typ.to_le_bytes());
    v.extend_from_slice(data);
    while !v.len().is_multiple_of(4) {
        v.push(0);
    }
}

/// Die Attribute einer Anfrage (nach dem genl-Kopf).
fn attrs(mut d: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    core::iter::from_fn(move || {
        if d.len() < 4 {
            return None;
        }
        let len = u16::from_le_bytes([d[0], d[1]]) as usize;
        if len < 4 || len > d.len() {
            return None;
        }
        let item = (u16::from_le_bytes([d[2], d[3]]) & 0x3fff, &d[4..len]);
        d = &d[((len + 3) & !3).min(d.len())..];
        Some(item)
    })
}

fn find(d: &[u8], typ: u16) -> Option<&[u8]> {
    attrs(d).find(|(t, _)| *t == typ).map(|(_, v)| v)
}

fn mac_of(v: &[u8]) -> Option<[u8; 6]> {
    v.get(..6).and_then(|x| x.try_into().ok())
}

fn le_u32(v: &[u8]) -> Option<u32> {
    v.get(..4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}

/// Antwort `nlmsgerr` (0: Bestätigung).
fn error(out: &mut Vec<u8>, err: i32, req: &[u8], seq: u32, port: u32) {
    let mut m = Msg::new(NLMSG_ERROR, 0, seq, port);
    m.0.extend_from_slice(&(-err).to_le_bytes());
    m.0.extend_from_slice(&req[..16.min(req.len())]);
    m.finish(out);
}

/// Schnittstellen-Index von `wlan0` (wie in den Route-Dumps: Platz in der Liste + 2).
fn wlan_index() -> Option<u32> {
    if !iwl_dev::present() && !iwl_dev::events_waiting() {
        return None;
    }
    crate::driver::NET.lock().iter().position(|d| d.name() == "wlan0").map(|i| i as u32 + 2)
}

/// Ob der Aufrufer im ersten Netz-Namensraum ist: ihm gehört die Karte, keiner Zelle.
fn at_home() -> bool {
    use crate::isolation::net::{NetView, HOST};
    NetView::current().ns == HOST
}

/// Ob er das Netz verwalten darf. Wie bei Linux steuert nur er die Karte. Auch die Netze ringsum und
/// der Zugangspunkt der Verbindung sind nur für ihn: sie verraten den Ort.
fn manages() -> bool {
    crate::isolation::calls::holds(crate::isolation::rights::Rights::NET_ADMIN)
}

/// Ob er die Ereignisse der Karte hören darf (einer Gruppe beitreten): sie nennen den Zugangspunkt.
pub fn may_listen() -> bool {
    at_home() && manages()
}

/// Eine Anfrage an einen Generic-Netlink-Socket (`p`, Port `port`); Antworten in `out`.
pub fn request(p: &alloc::sync::Arc<Pipe>, data: &[u8], port: u32, out: &mut Vec<u8>) {
    if data.len() < 20 {
        return;
    }
    let typ = u16::from_le_bytes([data[4], data[5]]);
    let flags = u16::from_le_bytes([data[6], data[7]]);
    let seq = u32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    let command = data[16];
    let a = &data[20..];
    let ack = flags & NLM_F_ACK != 0;
    let dump = flags & NLM_F_DUMP == NLM_F_DUMP;
    let r = match typ {
        GENL_ID_CTRL if command == ctrl::CMD_GETFAMILY => family(a, seq, port, out),
        NL80211_ID if !at_home() || wlan_index().is_none() => Err(ENODEV),
        // (welche WLAN-Karte es gibt, darf jeder wissen)
        NL80211_ID if command != cmd::GET_INTERFACE && !manages() => Err(EPERM),
        NL80211_ID => {
            end_with(OWNER.lock());
            nl80211(p, command, a, dump, seq, port, out)
        }
        _ => Err(EOPNOTSUPP),
    };
    match r {
        Ok(Reply::Ack) if ack => error(out, 0, data, seq, port),
        Ok(Reply::Ack) => {}
        Ok(Reply::Done) => {
            let mut m = Msg::new(NLMSG_DONE, NLM_F_MULTI, seq, port);
            m.0.extend_from_slice(&0i32.to_le_bytes());
            m.finish(out);
        }
        Err(e) => error(out, e, data, seq, port),
    }
}

enum Reply {
    /// Bestätigen, wenn verlangt.
    Ack,
    /// Ende eines Dumps.
    Done,
}

fn family(a: &[u8], seq: u32, port: u32, out: &mut Vec<u8>) -> Result<Reply, i32> {
    let name = find(a, ctrl::FAMILY_NAME).ok_or(EINVAL)?;
    let name = name.split(|b| *b == 0).next().unwrap_or(&[]);
    let (id, groups): (u16, &[(&str, u32)]) = match name {
        b"nlctrl" => (GENL_ID_CTRL, &[]),
        b"nl80211" if at_home() && wlan_index().is_some() => (NL80211_ID, &[("scan", GRP_SCAN), ("mlme", GRP_MLME)]),
        _ => return Err(ENOENT),
    };
    let mut list = Vec::new();
    for (i, (n, gid)) in groups.iter().enumerate() {
        let mut g = Vec::new();
        let mut s = Vec::from(n.as_bytes());
        s.push(0);
        put_attr(&mut g, ctrl::GRP_NAME, &s);
        put_attr(&mut g, ctrl::GRP_ID, &gid.to_le_bytes());
        put_attr(&mut list, i as u16 + 1, &g);
    }
    let mut n = Vec::from(name);
    n.push(0);
    Msg::genl(GENL_ID_CTRL, ctrl::CMD_NEWFAMILY, 0, seq, port)
        .u16(ctrl::FAMILY_ID, id)
        .attr(ctrl::FAMILY_NAME, &n)
        .u32(ctrl::VERSION, 1)
        .u32(ctrl::HDRSIZE, 0)
        .u32(ctrl::MAXATTR, attr::MAX)
        .attr(ctrl::MCAST_GROUPS, &list)
        .finish(out);
    Ok(Reply::Ack)
}

fn nl80211(p: &alloc::sync::Arc<Pipe>, command: u8, a: &[u8], dump: bool, seq: u32, port: u32, out: &mut Vec<u8>) -> Result<Reply, i32> {
    let index = wlan_index().ok_or(ENODEV)?;
    let at = Answer { index, seq, port };
    if let Some(done) = host::command(p, command, a, at, out).or_else(|| wish::command(command, a, at, out)) {
        return done;
    }
    match command {
        cmd::GET_INTERFACE => get_interface(at, dump, out),
        cmd::TRIGGER_SCAN => {
            iwl_dev::scan().map_err(|e| if e.contains("busy") { EBUSY } else { fail(e) })?;
            Ok(Reply::Ack)
        }
        cmd::GET_SCAN => get_scan(at, out),
        cmd::CONNECT => connect(p, a, index),
        cmd::AUTHENTICATE => authenticate(p, a),
        cmd::ASSOCIATE => associate(a, index),
        cmd::DISCONNECT => {
            let reason = find(a, attr::REASON_CODE).and_then(|v| v.get(..2)).map_or(3, |x| u16::from_le_bytes([x[0], x[1]]));
            iwl_dev::disconnect(reason);
            Ok(Reply::Ack)
        }
        cmd::CONTROL_PORT_FRAME => {
            let frame = find(a, attr::FRAME).ok_or(EINVAL)?;
            let to = find(a, attr::MAC).and_then(mac_of).ok_or(EINVAL)?;
            let encrypt = find(a, attr::CONTROL_PORT_NO_ENCRYPT).is_none();
            iwl_dev::send_eapol(to, frame, encrypt).map_err(fail)?;
            Ok(Reply::Ack)
        }
        cmd::NEW_KEY => new_key(a),
        cmd::SET_STATION => {
            let f = find(a, attr::STA_FLAGS2).ok_or(EINVAL)?;
            let (mask, set) = (le_u32(f).unwrap_or(0), f.get(4..).and_then(le_u32).unwrap_or(0));
            if mask & STA_FLAG_AUTHORIZED != 0 && set & STA_FLAG_AUTHORIZED != 0 {
                iwl_dev::authorize().map_err(fail)?;
            }
            Ok(Reply::Ack)
        }
        cmd::GET_STATION => get_station(at, out),
        _ => Err(EOPNOTSUPP),
    }
}

/// Wohin eine Antwort geht: Schnittstelle, Folgenummer und Port der Anfrage.
#[derive(Clone, Copy)]
struct Answer {
    index: u32,
    seq: u32,
    port: u32,
}

fn fail(e: String) -> i32 {
    crate::kprintln!("[nl80211] {e}");
    EIO
}

fn get_interface(at: Answer, dump: bool, out: &mut Vec<u8>) -> Result<Reply, i32> {
    let mac = iwl_dev::mac().ok_or(ENODEV)?;
    let f = if dump { NLM_F_MULTI } else { 0 };
    Msg::genl(NL80211_ID, cmd::NEW_INTERFACE, f, at.seq, at.port)
        .u32(attr::WIPHY, 0)
        .u32(attr::IFINDEX, at.index)
        .attr(attr::IFNAME, b"wlan0\0")
        .u32(attr::IFTYPE, host::kind())
        .attr(attr::MAC, &mac)
        .finish(out);
    Ok(if dump { Reply::Done } else { Reply::Ack })
}

fn get_scan(at: Answer, out: &mut Vec<u8>) -> Result<Reply, i32> {
    for b in iwl_dev::scan_results() {
        let mut n = Vec::new();
        put_attr(&mut n, bss::BSSID, &b.bssid);
        put_attr(&mut n, bss::FREQUENCY, &ultar_iwl::freq_mhz(b.channel).to_le_bytes());
        put_attr(&mut n, bss::BEACON_INTERVAL, &b.beacon_interval.to_le_bytes());
        put_attr(&mut n, bss::CAPABILITY, &b.capability.to_le_bytes());
        put_attr(&mut n, bss::INFORMATION_ELEMENTS, &b.ies);
        put_attr(&mut n, bss::SIGNAL_MBM, &(b.signal_dbm as i32 * 100).to_le_bytes());
        Msg::genl(NL80211_ID, cmd::NEW_SCAN_RESULTS, NLM_F_MULTI, at.seq, at.port).u32(attr::IFINDEX, at.index).attr(attr::BSS, &n).finish(out);
    }
    Ok(Reply::Done)
}

/// Verbinden (die SME liegt im Kern): erst die Bestätigung, das Ergebnis folgt als Ereignis.
fn connect(p: &alloc::sync::Arc<Pipe>, a: &[u8], index: u32) -> Result<Reply, i32> {
    let bssid = find(a, attr::MAC).and_then(mac_of).ok_or(EINVAL)?;
    let ssid = find(a, attr::SSID).ok_or(EINVAL)?;
    let rsn = find(a, attr::IE).filter(|ie| ie.first() == Some(&48));
    *OWNER.lock() = Some(alloc::sync::Arc::downgrade(p));
    let status = match iwl_dev::connect(bssid, ssid, rsn) {
        Ok(()) => 0u16,
        Err(e) => {
            crate::kprintln!("[nl80211] connect: {e}");
            1
        }
    };
    let mut ev = Vec::new();
    Msg::genl(NL80211_ID, cmd::CONNECT, 0, 0, 0).u32(attr::IFINDEX, index).attr(attr::MAC, &bssid).u16(attr::STATUS_CODE, status).finish(&mut ev);
    PENDING.lock().push(ev);
    Ok(Reply::Ack)
}

/// Ein Authentisierungsrahmen, den der Aufrufer führt (SAE): Art, dann Transaktion, Status und Felder.
fn authenticate(p: &alloc::sync::Arc<Pipe>, a: &[u8]) -> Result<Reply, i32> {
    let bssid = find(a, attr::MAC).and_then(mac_of).ok_or(EINVAL)?;
    let algorithm = match find(a, attr::AUTH_TYPE).and_then(le_u32) {
        Some(4) => ultar_iwl::frame::AUTH_SAE,
        _ => return Err(EOPNOTSUPP),
    };
    let data = find(a, attr::AUTH_DATA).filter(|d| d.len() >= 4).ok_or(EINVAL)?;
    let word = |o: usize| u16::from_le_bytes([data[o], data[o + 1]]);
    *OWNER.lock() = Some(alloc::sync::Arc::downgrade(p));
    iwl_dev::authenticate(bssid, algorithm, word(0), word(2), &data[4..]).map_err(fail)?;
    Ok(Reply::Ack)
}

/// Assoziieren nach `authenticate`; das Ergebnis folgt als Ereignis wie beim Verbinden.
fn associate(a: &[u8], index: u32) -> Result<Reply, i32> {
    let bssid = find(a, attr::MAC).and_then(mac_of).ok_or(EINVAL)?;
    let ssid = find(a, attr::SSID).ok_or(EINVAL)?;
    let rsn = find(a, attr::IE).filter(|ie| ie.first() == Some(&48));
    let mfp = find(a, attr::USE_MFP).and_then(le_u32).is_some_and(|v| v != 0);
    let status = match iwl_dev::associate(bssid, ssid, rsn, mfp) {
        Ok(()) => 0u16,
        Err(e) => {
            crate::kprintln!("[nl80211] associate: {e}");
            1
        }
    };
    let mut ev = Vec::new();
    Msg::genl(NL80211_ID, cmd::CONNECT, 0, 0, 0).u32(attr::IFINDEX, index).attr(attr::MAC, &bssid).u16(attr::STATUS_CODE, status).finish(&mut ev);
    PENDING.lock().push(ev);
    Ok(Reply::Ack)
}

/// Cipher suites of a key (`NL80211_ATTR_KEY_CIPHER`): CCMP-128, BIP-CMAC-128, TKIP.
const CIPHER_CCMP: u32 = 0x000f_ac04;
const CIPHER_AES_CMAC: u32 = 0x000f_ac06;
const CIPHER_TKIP: u32 = 0x000f_ac02;

/// A key from the supplicant. TKIP is taken only as the 32-byte group key of a WPA/WPA2 mixed
/// network (index 1-3), never as a pairwise key; WEP and every other cipher are refused.
fn new_key(a: &[u8]) -> Result<Reply, i32> {
    let key = find(a, attr::KEY_DATA).ok_or(EINVAL)?;
    let idx = find(a, attr::KEY_IDX).and_then(|v| v.first().copied()).unwrap_or(0);
    let group = find(a, attr::KEY_TYPE).and_then(le_u32) == Some(0) || find(a, attr::MAC).is_none();
    match (find(a, attr::KEY_CIPHER).and_then(le_u32), key.len()) {
        (None | Some(CIPHER_CCMP | CIPHER_AES_CMAC), 16) => {}
        (Some(CIPHER_TKIP), 32) if group && (1..=3).contains(&idx) => {}
        _ => return Err(EINVAL),
    }
    let mut rsc = [0u8; 8];
    if let Some(s) = find(a, attr::KEY_SEQ) {
        let n = s.len().min(8);
        rsc[..n].copy_from_slice(&s[..n]);
    }
    iwl_dev::install_key(group, idx, key, u64::from_le_bytes(rsc)).map_err(fail)?;
    Ok(Reply::Ack)
}

fn get_station(at: Answer, out: &mut Vec<u8>) -> Result<Reply, i32> {
    let (bssid, _, signal) = iwl_dev::link().ok_or(ENOTCONN)?;
    let mut info = Vec::new();
    put_attr(&mut info, STA_INFO_SIGNAL, &[signal as u8]);
    Msg::genl(NL80211_ID, cmd::NEW_STATION, 0, at.seq, at.port).u32(attr::IFINDEX, at.index).attr(attr::MAC, &bssid).attr(attr::STA_INFO, &info).finish(out);
    Ok(Reply::Ack)
}

/// Ereignisse, die nach der Antwort auf eine Anfrage kommen (Ergebnis des Verbindens).
static PENDING: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// Wie Linux bei NL80211_ATTR_SOCKET_OWNER: schließt der Besitzer seinen Socket (Dienst beendet),
/// endet auch sein Netz, selbst wenn danach niemand mehr einen solchen Socket hat. Die Sperre bleibt so
/// lange zu, und vor jedem Befehl wird nachgesehen: sonst träfe das Ende das Netz eines neuen Programms.
fn end_with(mut owner: MutexGuard<Owner>) {
    let open = |p: alloc::sync::Arc<Pipe>| p.readers.load(core::sync::atomic::Ordering::SeqCst) != 0;
    let gone = owner.as_ref().is_some_and(|w| !w.upgrade().is_some_and(open));
    if gone && iwl_dev::try_disconnect(3) {
        *owner = None;
        host::over();
    }
}

/// Aus der Netzabfrage: Ereignisse der Karte an die Sockets (ohne zu warten, wenn die Karte belegt ist).
pub fn poll() {
    if let Some(owner) = OWNER.try_lock() {
        end_with(owner);
    }
    let Some(index) = (if crate::rtnl::any_generic() { wlan_index() } else { None }) else { return };
    // erst die Ereignisse der Karte (ein Trennen vor dem neuen Verbinden), dann dessen Ergebnis
    let queued: Vec<Vec<u8>> = core::mem::take(&mut *PENDING.lock());
    while let Some(e) = iwl_dev::try_next_event() {
        let mut m = Vec::new();
        match e {
            Event::ScanDone => {
                Msg::genl(NL80211_ID, cmd::NEW_SCAN_RESULTS, 0, 0, 0).u32(attr::IFINDEX, index).finish(&mut m);
                crate::rtnl::multicast(GRP_SCAN, &m);
            }
            Event::Heard { signal_dbm, frame } => to_owner(&host::heard(index, signal_dbm, &frame)),
            Event::Stray { from } => to_owner(&host::stray(index, &from)),
            Event::Disconnected { reason, by_ap } => {
                host::over();
                let mut msg = Msg::genl(NL80211_ID, cmd::DISCONNECT, 0, 0, 0).u32(attr::IFINDEX, index).u16(attr::REASON_CODE, reason);
                if by_ap {
                    msg = msg.attr(attr::DISCONNECTED_BY_AP, &[]);
                }
                msg.finish(&mut m);
                crate::rtnl::multicast(GRP_MLME, &m);
            }
            Event::AuthFrame { frame } => {
                Msg::genl(NL80211_ID, cmd::AUTHENTICATE, 0, 0, 0).u32(attr::IFINDEX, index).attr(attr::FRAME, &frame).finish(&mut m);
                to_owner(&m);
            }
            Event::Eapol { from, frame } => {
                Msg::genl(NL80211_ID, cmd::CONTROL_PORT_FRAME, 0, 0, 0)
                    .u32(attr::IFINDEX, index)
                    .attr(attr::MAC, &from)
                    .attr(attr::FRAME, &frame)
                    .u16(attr::CONTROL_PORT_ETHERTYPE, iwl_dev::ETH_P_PAE)
                    .finish(&mut m);
                to_owner(&m);
            }
        }
    }
    for m in queued {
        crate::rtnl::multicast(GRP_MLME, &m);
    }
}

/// Ein Ereignis nur für den Socket, der die Verbindung bestellt hat (sonst an die Gruppe `mlme`).
fn to_owner(m: &[u8]) {
    let owner = OWNER.lock().as_ref().and_then(|w| w.upgrade());
    match owner {
        Some(p) => {
            p.push_packet(m); // (wakes the owner out of poll())
        }
        None => crate::rtnl::multicast(GRP_MLME, m),
    }
}
