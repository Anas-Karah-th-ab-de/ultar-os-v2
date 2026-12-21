//! # ultar-zeiger – kein Klick geht zwischen zwei Abfragen verloren
//!
//! **Bereich:** Treiber, Kernteil (reine Logik). Die PS/2-Maus und die absolute Maus von VMware
//! (vmmouse) laufen im Abfragebetrieb: der Kern holt ihre Pakete erst ab, wenn ein Programm die
//! Eingabe liest oder das Netz abgefragt wird (`eingabe::pumpen`). Bisher blieb davon nur der
//! **letzte** Stand (Position, Tasten): kamen Drücken und Loslassen zwischen zwei Abfragen – auf
//! einer beschäftigten Maschine reichen dafür gut 100 ms –, sahen die Programme weder das eine noch
//! das andere, der Klick war still verloren (die Leiste startete keine App, das Tor sah kein Fenster).
//!
//! * [`Folge`]: die Stände, an denen sich die Tasten änderten, in ihrer Reihenfolge (begrenzt);
//! * [`melden`]: was sich von einem gemeldeten Stand zum nächsten änderte, als Ereignisse;
//! * [`unterbrechung`]: ob die Unterbrechung eines xHCI-Controllers liefert (4.7b; der Handler
//!   quittiert nur, abgeholt wird im Takt).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod unterbrechung;

/// Ein Stand der Maus: Position in Bildpunkten und gedrückte Tasten (Bit 0 links, 1 rechts,
/// 2 Mitte).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stand {
    /// Spalte
    pub x: i32,
    /// Zeile
    pub y: i32,
    /// gedrückte Tasten
    pub tasten: u8,
}

/// Plätze der [`Folge`]: so viele Tastenwechsel warten höchstens auf die nächste Abfrage.
pub const PLAETZE: usize = 32;

/// Die Stände, an denen sich die Tasten änderten, bis die nächste Abfrage sie abholt. Bewegungen
/// ohne Tastenwechsel fasst sie nicht (der letzte Stand genügt dafür). Ist sie voll, ersetzt der
/// neue Wechsel den letzten wartenden: der Stand, auf dem die Tasten am Ende stehen, stimmt immer.
#[derive(Clone, Debug)]
pub struct Folge {
    staende: [Stand; PLAETZE],
    anfang: usize,
    laenge: usize,
    /// Tasten des letzten Pakets
    zuletzt: u8,
}

impl Default for Folge {
    fn default() -> Self {
        Self::new()
    }
}

impl Folge {
    /// Eine leere Folge (keine Taste gedrückt).
    pub const fn new() -> Self {
        Self {
            staende: [Stand {
                x: 0,
                y: 0,
                tasten: 0,
            }; PLAETZE],
            anfang: 0,
            laenge: 0,
            zuletzt: 0,
        }
    }

    /// Ein Paket des Geräts: sein Stand wird gemerkt, wenn sich die Tasten gegenüber dem vorigen
    /// Paket änderten.
    pub fn paket(&mut self, stand: Stand) {
        if stand.tasten == self.zuletzt {
            return;
        }
        self.zuletzt = stand.tasten;
        if self.laenge == PLAETZE {
            self.staende[(self.anfang + PLAETZE - 1) % PLAETZE] = stand;
            return;
        }
        self.staende[(self.anfang + self.laenge) % PLAETZE] = stand;
        self.laenge += 1;
    }

    /// Der älteste wartende Wechsel.
    pub fn naechster(&mut self) -> Option<Stand> {
        if self.laenge == 0 {
            return None;
        }
        let stand = self.staende[self.anfang];
        self.anfang = (self.anfang + 1) % PLAETZE;
        self.laenge -= 1;
        Some(stand)
    }

    /// Verwirft die wartenden Wechsel (ein Programm übernimmt die Eingabe: was vorher geklickt
    /// wurde, gilt ihm nicht); die Tasten des letzten Pakets bleiben die Grundlage.
    pub fn leeren(&mut self) {
        self.anfang = 0;
        self.laenge = 0;
    }
}

/// Ein Eingabe-Ereignis wie bei Linux' evdev.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ereignis {
    /// `EV_ABS`: Achse (0 x, 1 y) und Wert
    Achse(u16, i32),
    /// `EV_KEY`: Tastencode (`BTN_LEFT` 0x110, `BTN_RIGHT` 0x111, `BTN_MIDDLE` 0x112), gedrückt
    Taste(u16, bool),
}

/// Die Tastencodes der Bits 0, 1 und 2.
const TASTEN: [(u8, u16); 3] = [(1, 0x110), (2, 0x111), (4, 0x112)];

/// Meldet, was sich von `alt` nach `neu` änderte (erst die Position, dann die Tasten: ein Klick
/// gilt dort, wo er geschah), und macht `neu` zu `alt`; `true`, wenn etwas gemeldet wurde (dann
/// folgt beim Aufrufer `SYN_REPORT`).
pub fn melden(alt: &mut Stand, neu: Stand, mut aus: impl FnMut(Ereignis)) -> bool {
    let mut etwas = false;
    if neu.x != alt.x {
        aus(Ereignis::Achse(0, neu.x));
        etwas = true;
    }
    if neu.y != alt.y {
        aus(Ereignis::Achse(1, neu.y));
        etwas = true;
    }
    for (bit, code) in TASTEN {
        if (neu.tasten ^ alt.tasten) & bit != 0 {
            aus(Ereignis::Taste(code, neu.tasten & bit != 0));
            etwas = true;
        }
    }
    *alt = neu;
    etwas
}

#[cfg(test)]
mod tests;
