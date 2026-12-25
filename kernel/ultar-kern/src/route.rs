//! Wegewahl über mehrere Netzkarten: jede Karte mit Adresse trägt ihr eigenes Netz, die Karte mit
//! der kleinsten Metrik den Weg ins Internet. Die Metrik folgt der Verbindungsgeschwindigkeit
//! (Tabelle „Automatic Metric“ von Windows 10+) oder dem Wert, den der Netzdienst setzt.
//! Zusätzliche Wege (Ziel, Maske, Router, Karte, Metrik) kommen vom Netzdienst.

use crate::karten::Cards;
use crate::net::Config;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

/// Ein Weg der Tabelle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Route {
    pub dst: [u8; 4],
    pub mask: [u8; 4],
    /// Router (`0.0.0.0`: das Ziel liegt direkt am Netz der Karte)
    pub gw: [u8; 4],
    pub nic: usize,
    pub metric: u32,
}

/// Der nächste Schritt zu einem Ziel: Karte, ihre Adresse, nächste Station.
#[derive(Clone, Copy)]
pub struct Hop {
    pub nic: usize,
    pub cfg: Config,
    pub via: [u8; 4],
}

/// Wege, die der Netzdienst zusätzlich gesetzt hat.
static EXTRA: Mutex<Vec<Route>> = Mutex::new(Vec::new());
const MAX_EXTRA: usize = 64;

/// Grundwert der Metrik nach Geschwindigkeit in Mbit/s (`None`: unbekannt), Funk mit Aufschlag.
pub fn auto_metric(mbit: Option<u32>, wireless: bool) -> u32 {
    // (ab Mbit/s, Kabel, Funk)
    const TABLE: [(u32, u32, u32); 11] = [
        (100_000, 5, 5),
        (40_000, 10, 10),
        (10_000, 15, 15),
        (2_000, 20, 25),
        (500, 25, 30),
        (200, 25, 35),
        (150, 35, 40),
        (80, 35, 45),
        (50, 45, 50),
        (20, 45, 55),
        (10, 55, 60),
    ];
    let Some(m) = mbit else { return if wireless { 50 } else { 25 } };
    let row = TABLE.iter().find(|r| m >= r.0).map_or((55, 65), |r| (r.1, r.2));
    if wireless {
        row.1
    } else {
        row.0
    }
}

fn masked(a: [u8; 4], m: [u8; 4]) -> [u8; 4] {
    [a[0] & m[0], a[1] & m[1], a[2] & m[2], a[3] & m[3]]
}

/// Die ganze Tabelle: je Karte mit Adresse ihr Netz und – mit Router – der Standardweg, dann die
/// zusätzlichen Wege (nur über Karten, die eine Adresse haben).
pub fn table() -> Vec<Route> {
    let ifs = crate::dhcp::configs();
    let mut t = Vec::new();
    for (nic, c, metric) in &ifs {
        t.push(Route { dst: masked(c.ip, c.mask), mask: c.mask, gw: [0; 4], nic: *nic, metric: *metric });
        // (`internet aus`: the router of this network is no way out)
        if c.gw != [0; 4] && !crate::karten::local(*nic) {
            t.push(Route { dst: [0; 4], mask: [0; 4], gw: c.gw, nic: *nic, metric: *metric });
        }
    }
    t.extend(EXTRA.lock().iter().filter(|r| ifs.iter().any(|i| i.0 == r.nic)).copied());
    t
}

/// Der beste Weg unter `routes` zu `dst`: längste Maske, dann kleinste Metrik; `only`: nur diese Karte.
pub fn pick(routes: &[Route], dst: [u8; 4], only: Option<usize>) -> Option<Route> {
    routes
        .iter()
        .filter(|r| only.is_none_or(|n| n == r.nic) && masked(dst, r.mask) == r.dst)
        .min_by_key(|r| (32 - u32::from_be_bytes(r.mask).count_ones(), r.metric))
        .copied()
}

fn hop(r: Route, dst: [u8; 4]) -> Option<Hop> {
    let cfg = crate::dhcp::if_config(r.nic)?;
    Some(Hop { nic: r.nic, cfg, via: if r.gw == [0; 4] { dst } else { r.gw } })
}

/// Die Tabelle, wie sie für `dst` und einen Absender mit den Karten `cards` gilt: zum Server eines VPN
/// führt nie ein Weg durch dessen Tunnel – die Pakete, die der Tunnel selbst sendet, liefen sonst wieder
/// hinein.
fn table_for(dst: [u8; 4], cards: Cards) -> Vec<Route> {
    let mut t = table();
    t.retain(|r| cards.has(r.nic));
    if crate::vpn::server() == Some(ultar_firewall::Ip::V4(dst)) {
        t.retain(|r| Some(r.nic) != crate::vpn::tunnel());
    }
    t
}

/// MTU des Wegs zu `dst`, soweit die eigene Karte reicht.
pub fn mtu(dst: [u8; 4]) -> u32 {
    match crate::vpn::tunnel() {
        Some(_) if dst[0] != 127 => lookup(dst).map_or(1500, |h| crate::net::mtu(h.nic)),
        _ => 1500,
    }
}

/// Der Weg zu `dst`.
pub fn lookup(dst: [u8; 4]) -> Option<Hop> {
    lookup_over(dst, Cards::ALL)
}

/// Der Weg zu `dst` über eine der Karten `cards`.
pub fn lookup_over(dst: [u8; 4], cards: Cards) -> Option<Hop> {
    pick(&table_for(dst, cards), dst, None).and_then(|r| hop(r, dst))
}

/// Der Weg zu `dst` für ein Paket mit der Absenderadresse `src`: bestehende Verbindungen bleiben auf
/// der Karte, der ihre Adresse gehört, solange diese das Ziel erreicht. `cards`: was der Absender darf.
pub fn lookup_from(src: [u8; 4], dst: [u8; 4], cards: Cards) -> Option<Hop> {
    let t = table_for(dst, cards);
    let mine = crate::dhcp::configs().into_iter().find(|i| i.1.ip == src).map(|i| i.0);
    mine.and_then(|n| pick(&t, dst, Some(n))).or_else(|| pick(&t, dst, None)).and_then(|r| hop(r, dst))
}

/// Die Verteilung neuer TCP-Verbindungen über die Standardwege (zuletzt vergebene Stelle).
static SPREAD: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// Karten, über die ein Verbindungsaufbau unbeantwortet blieb, mit dem Zeitpunkt (ms seit Start),
/// bis zu dem sie aus der Verteilung bleiben.
static NO_WAY: Mutex<Vec<(usize, u64)>> = Mutex::new(Vec::new());
/// So lange setzt eine Karte nach einem unbeantworteten Verbindungsaufbau aus.
const NO_WAY_MS: u64 = 60_000;

/// Abstand zur besten Metrik, bis zu dem ein Standardweg mitverteilt wird: der Netzdienst schlägt
/// „kein Internet hinter dem Router“ (+1000) und getaktete Netze (+100) auf – die bleiben außen vor.
const SPREAD_METRIC: u32 = 100;

/// Die Karten mit Standardweg, die gerade an der Verteilung teilnehmen (aufsteigend).
fn spread_nics(t: &[Route], now: u64) -> Vec<usize> {
    let blocked = NO_WAY.lock().iter().filter(|b| b.1 > now).map(|b| b.0).collect::<Vec<usize>>();
    let defaults = || t.iter().filter(|r| r.mask == [0; 4] && r.gw != [0; 4]);
    let Some(best) = defaults().map(|r| r.metric).min() else { return Vec::new() };
    let mut nics = defaults().filter(|r| r.metric < best.saturating_add(SPREAD_METRIC)).map(|r| r.nic).filter(|n| !blocked.contains(n)).collect::<Vec<usize>>();
    nics.sort_unstable();
    nics.dedup();
    nics
}

/// Absender einer neuen TCP-Verbindung zu `dst`, wenn mehrere Wege ins Internet bestehen: führt der
/// beste Weg über einen Standardweg und haben mehrere Karten einen (WLAN und Kabel), wechseln neue
/// Verbindungen reihum zwischen ihnen – mehrere Verbindungen zugleich (Store-Stücke, Browser)
/// nutzen so alle Wege zusammen. `None`: nur ein Weg, oder das Ziel liegt im eigenen Netz.
pub fn spread_from(dst: [u8; 4], cards: Cards) -> Option<[u8; 4]> {
    // die Schleife (127/8) und die eigenen Adressen gehen nie hinaus, auch wenn kein Netz sie abdeckt
    if dst[0] == 127 || own(dst) {
        return None;
    }
    let t = table_for(dst, cards);
    if pick(&t, dst, None)?.mask != [0; 4] {
        return None;
    }
    let nics = spread_nics(&t, crate::arch::uptime_ms());
    if nics.len() < 2 {
        return None;
    }
    let i = SPREAD.fetch_add(1, core::sync::atomic::Ordering::Relaxed) % nics.len();
    crate::dhcp::if_config(nics[i]).map(|c| c.ip)
}

/// Ein Verbindungsaufbau von `src` blieb unbeantwortet: dessen Karte setzt eine Minute aus der
/// Verteilung aus (ein WLAN ohne Internet hält dann nicht jede zweite Verbindung auf).
pub fn no_way(src: [u8; 4]) {
    let Some(nic) = crate::dhcp::configs().into_iter().find(|i| i.1.ip == src).map(|i| i.0) else { return };
    let until = crate::arch::uptime_ms() + NO_WAY_MS;
    crate::heap::kernel(|| {
        let mut b = NO_WAY.lock();
        b.retain(|x| x.0 != nic);
        if crate::mem::try_reserve(&mut *b, 1) {
            b.push((nic, until));
        }
    });
}

/// Der Weg eines Rundrufs mit der Absenderadresse `src`: über die Karte, der sie gehört (ein DHCP-Server
/// antwortet in sein eigenes Netz).
pub fn from_own(src: [u8; 4], dst: [u8; 4], cards: Cards) -> Option<Hop> {
    let mine = crate::dhcp::configs().into_iter().find(|i| i.1.ip == src && cards.has(i.0));
    mine.map(|(nic, cfg, _)| Hop { nic, cfg, via: dst })
}

/// Kann `ip` am Netz der Karte `nic` hängen: in ihrem Netz, ihr Router oder der eines Wegs über sie? Nur
/// von dort wird gelernt, welche MAC-Adresse zu `ip` gehört; sonst zöge ein Gerät hinter einer Karte
/// die Pakete an sich, die über eine andere gehen.
pub fn neighbour(nic: usize, ip: [u8; 4]) -> bool {
    let card = crate::dhcp::if_config(nic);
    card.is_some_and(|c| crate::net::same_net(c, ip) || c.gw == ip) || EXTRA.lock().iter().any(|r| r.nic == nic && r.gw == ip)
}

/// Gehört `ip` einer der Karten?
pub fn own(ip: [u8; 4]) -> bool {
    crate::dhcp::configs().iter().any(|i| i.1.ip == ip)
}

/// Hängt `ip` am Netz einer der Karten? Was um dieses Gerät herum steht, ist sein eigenes Netz, auch mit
/// öffentlichen Adressen (Hochschule, Büro); eine Karte ohne Netzmaske umfasst niemanden.
pub fn around(ip: [u8; 4]) -> bool {
    crate::dhcp::configs().iter().any(|(_, c, _)| c.mask != [0; 4] && crate::net::same_net(*c, ip))
}

/// Ist `ip` die Rundruf-Adresse des Netzes einer der Karten?
pub fn broadcast(ip: [u8; 4]) -> bool {
    crate::dhcp::configs().iter().any(|(_, c, _)| masked(c.ip, c.mask) == masked(ip, c.mask) && ip == [ip[0] | !c.mask[0], ip[1] | !c.mask[1], ip[2] | !c.mask[2], ip[3] | !c.mask[3]])
}

/// Einen zusätzlichen Weg setzen (ein gleicher Weg über dieselbe Karte wird ersetzt).
pub fn add(r: Route) -> Result<(), &'static str> {
    let r = Route { dst: masked(r.dst, r.mask), ..r };
    crate::heap::kernel(|| {
        let mut e = EXTRA.lock();
        e.retain(|x| !(x.dst == r.dst && x.mask == r.mask && x.nic == r.nic));
        if e.len() >= MAX_EXTRA {
            return Err("too many routes");
        }
        e.push(r);
        Ok(())
    })
}

/// Zusätzliche Wege zu `dst`/`mask` über Karte `nic` entfernen.
pub fn remove(dst: [u8; 4], mask: [u8; 4], nic: usize) {
    EXTRA.lock().retain(|x| !(x.dst == masked(dst, mask) && x.mask == mask && x.nic == nic));
}

/// Alle zusätzlichen Wege einer Karte entfernen (die Karte ist weg).
pub fn forget(nic: usize) {
    EXTRA.lock().retain(|x| x.nic != nic);
}

/// Die Tabelle als Text: `ziel/maske router karte metrik` je Zeile.
pub fn text() -> String {
    let names = crate::driver::NET.lock().iter().map(|d| d.name()).collect::<Vec<String>>();
    let ip = |a: [u8; 4]| alloc::format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]);
    let mut out = String::new();
    for r in table() {
        let name = names.get(r.nic).cloned().unwrap_or_default();
        out += &alloc::format!("{}/{} {} {} {}\n", ip(r.dst), u32::from_be_bytes(r.mask).count_ones(), ip(r.gw), name, r.metric);
    }
    out
}
