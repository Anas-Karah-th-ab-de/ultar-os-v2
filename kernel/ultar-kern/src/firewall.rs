//! Brandmauer im Kern: von außen ist **nichts** erreichbar, solange es nicht ausdrücklich geöffnet ist.
//! Regeln und Entscheidung sind die reine Logik von `drivers/kernel/firewall` (dort auf dem Rechner geprüft).
//!
//! * Eingehende neue TCP-Verbindungen und UDP-Pakete von fremden Adressen werden still verworfen
//!   (kein RST, keine ICMP-Antwort – ein Scanner sieht nur „gefiltert“), außer
//!   – der Port ist geöffnet (`/proc/ultar/firewall`: `offen 22`, `zu 22`; beim Start aus `/etc/ultar/firewall`),
//!   mit `nutzer <uid>` nur für einen Socket dieses Benutzers (`socket::Sock::uid`),
//!   – es ist die Antwort auf eine eigene Verbindung (bestehende TCP-Verbindung, UDP-Gegenstelle, an die gesendet wurde).
//! * Ausgehend ist alles erlaubt, was nicht gesperrt ist (`sperre tcp 25`, `sperre ziel 169.254.169.254`):
//!   `connect` und `sendto` eines Programms an ein gesperrtes Ziel enden mit `EPERM`.
//! * Ping-Antworten nur, wenn `ping an`; IPv6 nur, wenn `ipv6 an` (`ip6.rs`), offene Ports dort nur für das eigene Netz.
//! * Loopback (127.0.0.0/8) ist immer erlaubt; ein Rahmen von der Netzkarte mit einer Loopback-Adresse nie, auch keiner
//!   mit der eigenen Adresse oder einer, die niemand haben kann (0.0.0.0, Gruppe, Rundruf), als Absender.

use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
pub use ultar_firewall::Ziel;
pub use ultar_firewall::{gebunden_fuer, gebunden_fuer6, ipv4, ICMP};
use ultar_firewall::{Ip, Regeln};

/// Die Regeldatei: lesen zeigt den Satz, jede geschriebene Zeile gilt sofort ([`schreiben`]).
pub const FILE: &str = "/proc/ultar/firewall";

static REGELN: Mutex<Regeln> = Mutex::new(Regeln::new());
pub static PING: AtomicBool = AtomicBool::new(false);
pub static VERWORFEN: AtomicU64 = AtomicU64::new(0);
/// Pakete von einer Netzkarte mit falscher TCP- oder UDP-Prüfsumme (oder einer UDP-Länge, die nicht passt)
static BESCHAEDIGT: AtomicU64 = AtomicU64::new(0);
/// ausgehende Verbindungen und Datagramme, die eine Sperre traf
pub static GESPERRT: AtomicU64 = AtomicU64::new(0);

/// darf ein eingehendes Paket an diesen lokalen Port? `ziel`: was es hier träfe, `nic`: über welche Karte
pub fn eingehend_erlaubt(proto: u8, src: Ip, dport: u16, ziel: Ziel, nic: Option<usize>) -> bool {
    let eigens = |src: Ip| match (ziel, src) {
        (Ziel::Dienst { nutzer }, Ip::V4(_)) => crate::karten::takes(nic, proto, dport, nutzer),
        _ => false,
    };
    let erlaubt = match src {
        // was gerade diese Karte nimmt (`karte <name> nimmt …`: Adresse und Namen fuer Gaeste)
        _ if eigens(src) => true,
        // ein fremdes Netz (`karte <name> zu`), Gaeste: nur Antworten
        _ if ziel != Ziel::Antwort && crate::karten::closed(nic) => false,
        Ip::V4(a) => REGELN.lock().eingehend(proto, a, dport, ziel),
        // über IPv6 ist ein offener Port nur aus dem eigenen Netz zu erreichen
        Ip::V6(a) => {
            let nah = crate::ip6::near(a);
            REGELN.lock().eingehend6(proto, a, nah, dport, ziel)
        }
    };
    if !erlaubt {
        VERWORFEN.fetch_add(1, Ordering::Relaxed);
    }
    erlaubt
}

/// öffnet eine Regel diesen Port? Dort wartet ein Dienst oder kommt noch einer: ein solcher Port wird
/// keinem Programm als freier gegeben (`socket::give_port`)
pub fn vergeben(port: u16) -> bool {
    let r = REGELN.lock();
    r.offene().iter().any(|o| o.port == port) || r.karten().nimmt().iter().any(|n| n.port == port)
}

/// darf ein Rahmen, der über eine Netzkarte kam, angesehen werden? (nie mit Loopback-Absender oder
/// -Empfänger, nie mit einem Absender, den es nicht gibt oder der dieses Gerät selbst ist)
pub fn von_karte(src: [u8; 4], dst: [u8; 4]) -> bool {
    if ultar_firewall::von_karte_gueltig(src, dst) && !crate::route::own(src) {
        return true;
    }
    VERWORFEN.fetch_add(1, Ordering::Relaxed);
    false
}

/// [`von_karte`] für IPv6
pub fn von_karte6(src: [u8; 16], dst: [u8; 16]) -> bool {
    if ultar_firewall::von_karte_gueltig6(src, dst) && !crate::ip6::own(src) {
        return true;
    }
    VERWORFEN.fetch_add(1, Ordering::Relaxed);
    false
}

/// darf ein Programm an `dst`:`dport` senden bzw. sich dorthin verbinden?
pub fn ausgehend_erlaubt(proto: u8, dst: Ip, dport: u16) -> bool {
    if REGELN.lock().ausgehend(proto, dst, dport) {
        return true;
    }
    GESPERRT.fetch_add(1, Ordering::Relaxed);
    false
}

/// Antwort auf eine Echo-Anfrage, die über Karte `nic` kam?
pub fn ping_erlaubt(nic: Option<usize>) -> bool {
    PING.load(Ordering::Relaxed) && !crate::karten::closed(nic)
}

/// Die Regeln je Karte und je Benutzer gelten für die Karten, die gerade da sind: nach jeder Änderung der
/// Regeln und wenn eine Karte kommt.
pub fn karten_neu() {
    let namen: alloc::vec::Vec<String> = crate::driver::NET.lock().iter().map(|d| d.name()).collect();
    crate::heap::kernel(|| crate::karten::refresh(&namen, REGELN.lock().karten()));
    crate::socket::rules_changed();
}

#[allow(dead_code)] // nothing uses it yet; kept, see docs/archiv/OFFEN-WARNUNGEN.md
pub fn verworfen() {
    VERWORFEN.fetch_add(1, Ordering::Relaxed);
}

/// ein eingegangenes Paket war beschädigt und wurde verworfen
pub fn beschaedigt() {
    BESCHAEDIGT.fetch_add(1, Ordering::Relaxed);
}

/// Befehl ausführen: „offen 22“, „offen udp 53“, „offen 47810 nutzer 833“, „zu 22“, „sperre tcp 25“,
/// „sperre ziel 10.0.0.0/8“, „entsperre …“, „ping an|aus“; leer: den Satz zeigen
pub fn befehl(z: &str) -> Result<String, String> {
    if z.split_whitespace().next().is_none() {
        return Ok(text());
    }
    let mut r = REGELN.lock();
    // (der Satz überlebt, wer ihn ändert: er gehört dem Kern)
    let antwort = crate::heap::kernel(|| r.befehl(z)).map_err(|e| String::from(e.text()))?;
    PING.store(r.ping(), Ordering::Relaxed);
    let ipv6 = r.ipv6();
    drop(r);
    crate::ip6::switch(ipv6);
    karten_neu();
    crate::kprintln!("[firewall] {antwort}");
    Ok(antwort)
}

/// Was ein Programm nach [`FILE`] schreibt: jede Zeile gilt für sich, `#` leitet einen Kommentar ein. `false`: eine war
/// keine Regel oder hatte keinen Platz mehr (der Schreiber erfährt es, `EINVAL`); die übrigen gelten.
pub fn schreiben(text: &str) -> bool {
    let zeilen = text.lines().map(|z| z.split('#').next().unwrap_or("").trim());
    let mut gut = true;
    for z in zeilen.filter(|z| !z.is_empty()) {
        gut &= befehl(z).is_ok(); // (jede Zeile, auch nach einer falschen)
    }
    gut
}

pub fn text() -> String {
    let mut s = REGELN.lock().text();
    s += &alloc::format!("verworfen {}\ngesperrt {}\nbeschaedigt {}\n", VERWORFEN.load(Ordering::Relaxed), GESPERRT.load(Ordering::Relaxed), BESCHAEDIGT.load(Ordering::Relaxed));
    s
}

/// /etc/ultar/firewall beim Start lesen (eine Regel je Zeile, # Kommentar); eine fehlerhafte Zeile gilt nicht
pub fn laden() {
    if let Some(crate::fs::Node::File(d)) = crate::fs::open("/etc/ultar/firewall") {
        let mut r = REGELN.lock();
        let fehler = r.laden(core::str::from_utf8(&d).unwrap_or(""));
        PING.store(r.ping(), Ordering::Relaxed);
        let ipv6 = r.ipv6();
        drop(r);
        crate::ip6::switch(ipv6);
        karten_neu();
        for (zeile, f) in fehler {
            crate::kprintln!("[firewall] /etc/ultar/firewall Zeile {zeile}: {} - uebergangen", f.text());
        }
    } else {
        // said, so a missing file is seen at once (HW-3 G5: the image lacked it, no outgoing block was set)
        crate::kprintln!("[firewall] /etc/ultar/firewall missing - only the built-in default (everything closed from outside)");
    }
}
