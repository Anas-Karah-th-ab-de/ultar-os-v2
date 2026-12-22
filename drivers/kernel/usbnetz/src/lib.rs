//! # ultar-usbnetz – USB-Netzkarten als reine Logik
//!
//! **Bereich:** Treiber, Kernteil (reine Logik). Der Kern bindet USB-Netzkarten im xHCI-Treiber
//! (`kernel/ultar-kern/src/drivers/gen_xhci/cdc_ecm.rs`, `rndis.rs`). Was davon keine Hardware
//! braucht und was ein Gerät **liefert** (also geprüft werden muss, bevor ihm geglaubt wird), liegt
//! hier:
//!
//! * [`ncm`]: CDC-NCM (USB-IF „Network Control Model“ 1.0) – das Rahmenbündel NTB16 lesen
//!   (jede Länge und jeder Versatz gegen das Bündel geprüft) und bauen, die NTB-Parameter des
//!   Geräts lesen;
//! * [`ax88179`]: ASIX AX88179/AX88178A (USB 3 auf Gigabit-Ethernet, herstellereigenes Protokoll):
//!   Empfangsbündel mit Kopfliste am Ende, Sendekopf, die Registerfolge zum Einrichten;
//! * [`ntb32`]: CDC-NCM mit 32-Bit-Bündeln (NTB32) lesen;
//! * [`buendler`]: CDC-NCM senden mit mehreren Rahmen je Bündel (Teiler, Rest, Ausrichtung,
//!   Höchstzahl des Geräts);
//! * [`rtl8153`]: Realtek RTL8153 (Register mit Byte-Freigaben, Empfangs-/Sendebeschreibungen,
//!   PHY-Zustand);
//! * [`start`]: beide Bausteine in Betrieb nehmen, Verbindung lesen, Rahmen ein- und auspacken
//!   (Kern und USB-Treiberprozess nutzen dasselbe);
//! * [`hersteller`]: welcher Baustein hinter einer Kennung steckt, wo seine Endpunkte liegen.
//!
//! `no_std` mit `alloc`, ohne `unsafe`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod ax88179;
pub mod buendler;
pub mod hersteller;
pub mod ncm;
pub mod ntb32;
pub mod rtl8153;
pub mod start;

/// Längster Ethernet-Rahmen ohne Prüfsumme, den die Treiber annehmen (1500 + 14 + VLAN-Marke).
pub const RAHMEN_MAX: usize = 1518;
/// Kürzester Ethernet-Rahmen (Kopf), alles darunter ist kein Rahmen.
pub const RAHMEN_MIN: usize = 14;
