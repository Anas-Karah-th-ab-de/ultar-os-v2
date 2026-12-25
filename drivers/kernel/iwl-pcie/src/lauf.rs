//! Wiederanlauf nach einem Absturz der Firmware und Abgang der Karte (abgemeldet oder abgezogen).

use crate::dev::{Event, WLAN};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

const MAX_RESTARTS: u32 = 5;
static NEXT_RESTART: AtomicU64 = AtomicU64::new(0);
static RESTARTS: AtomicU32 = AtomicU32::new(0);

/// Wiederanlauf nach einem Firmware-Absturz: frühestens alle 3 s, höchstens `MAX_RESTARTS` Mal in
/// Folge ohne eine gelungene Verbindung dazwischen (dann bleibt die Karte aus).
pub(crate) fn restart() {
    let now = crate::platform().now_ms();
    if now < NEXT_RESTART.load(Ordering::Relaxed) || RESTARTS.load(Ordering::Relaxed) >= MAX_RESTARTS {
        return;
    }
    NEXT_RESTART.store(now + 3000, Ordering::Relaxed);
    RESTARTS.fetch_add(1, Ordering::Relaxed);
    crate::platform().restart();
}

/// Eine Verbindung steht: die Zählung der Wiederanläufe beginnt neu.
pub fn healthy() {
    RESTARTS.store(0, Ordering::Relaxed);
}

/// Die Karte wird abgemeldet (oder ist abgezogen): Zustand weg, nichts darf sie mehr benutzen. Danach legt
/// `halt::halt` sie still, dann geht ihr Speicher zurück. Eine offene Verbindung (oder das eigene
/// Netz) endet für ihren Nutzer als getrennt.
pub fn retire() {
    let mut g = WLAN.lock();
    if g.take().is_some_and(|w| w.ap.is_some() || w.hosting.on()) {
        LEFT.store(true, Ordering::Release);
    }
    RESTARTS.store(0, Ordering::Relaxed);
    NEXT_RESTART.store(0, Ordering::Relaxed);
}

/// Eine Verbindung endete, weil die Karte ging ([`retire`]).
static LEFT: AtomicBool = AtomicBool::new(false);

/// Ob das Trennen einer abgemeldeten Karte noch auf seinen Nutzer wartet, und dieses Ereignis.
pub fn left() -> bool {
    LEFT.load(Ordering::Acquire)
}
pub fn left_event() -> Option<Event> {
    LEFT.swap(false, Ordering::AcqRel).then_some(Event::Disconnected { reason: 3, by_ap: false })
}
