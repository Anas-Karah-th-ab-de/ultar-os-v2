//! # ultar-ringe – was ein Gerät über seine Ringe meldet, wird geprüft, bevor der Kern es glaubt
//!
//! **Bereich:** Treiber, Kernteil (reine Logik). Ein Gerät schreibt per DMA in Ringe, die der Kern liest:
//! Indizes, Längen, Kennungen. Ein fehlerhaftes oder bösartiges Gerät (Thunderbolt, präparierte
//! Firmware, eine kompromittierte VM-Gegenseite) kann dort beliebige Werte ablegen. Jeder Wert, der als
//! Index, Länge oder Zuordnung dient, läuft deshalb durch eine Prüfung aus diesem Crate
//! (PRE-PRODUCTION-REMEDIATION-PLAN 4.4, SECURITY-AUDIT K-03):
//!
//! * [`virtq`]: virtio split virtqueue – Abstand des `used.idx`, Kopf-Index, gemeldete Länge;
//!   Warten mit begrenzter Zahl veralteter Abschlüsse;
//! * [`nvme`]: Abschlusseintrag – Befehlskennung (CID), SQ-Kopf, SQ-Kennung;
//! * [`xhci`]: Ereignis-TRB – Typ, Slot, Endpunkt; Obergrenzen für zurückgelegte Ereignisse und
//!   Ereignisse je Durchlauf;
//! * [`e1000`]: Empfangsdeskriptor – DD, EOP, Fehlerbits, Länge;
//! * [`rtl8169`]: Realtek RTL8169/8168/8111/8101, Empfangsdeskriptor – OWN, FS/LS, Fehlersumme, Länge;
//! * [`rtl8139`]: Realtek RTL8139, Kopf im Empfangs-Ringpuffer – Status, Länge, Schritt zum nächsten Kopf;
//! * [`vmxnet3`]: Abschlüsse der VMware-Netzkarte – Ringplatz, Länge, nur Unterwegs-Befindliches;
//! * [`neustart`]: wie oft ein Gerät, das sich selbst aufgab, zurückgesetzt und neu eingerichtet wird;
//! * [`pflege`]: die wenigen Befehle für Gesundheit und Selbstlöschung eines Laufwerks (NVMe, ATA), als reine Bitfelder;
//! * [`prozess`]: welche Geräte der Schalter einem Treiberprozess gibt, und wann der Kern eines zurücknimmt;
//! * [`richtung`]: Wiedergabe und Aufnahme einer Tonkarte laufen und gehören jemandem je für sich;
//! * [`wache`]: wann eine Netzkarte oder ein Tonstrom im Kern als stehengeblieben gilt;
//! * [`uhr`]: Echtzeituhr – sechs Register, die nur zusammen gelten, werden nie über eine Umstellung hinweg gemischt.
//!
//! Die Tests in `tests.rs` füttern jede Prüfung zusätzlich mit Zufallswerten (eigener xorshift-Generator,
//! Durchläufe über `FUZZ_ITERS`, Startwert über `FUZZ_SEED`). Das ist **zufallsbasiertes, nicht
//! abdeckungsgeführtes** Fuzzing; abdeckungsgeführtes Fuzzing (cargo-fuzz) ist Plan 6.1.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod e1000;
pub mod lage;
pub mod neustart;
pub mod nvme;
pub mod pflege;
pub mod prozess;
pub mod richtung;
pub mod rtl8139;
pub mod rtl8169;
pub mod uhr;
pub mod virtq;
pub mod vmxnet3;
pub mod wache;
pub mod xhci;

#[cfg(test)]
mod tests;
