//! xHCI: Ereignis-TRBs vom Ereignisring.
//!
//! Steuerwort (Dword 3): Zyklus (0), Typ (15:10), Endpunkt-DCI (20:16), Slot (31:24). Ein Ereignis,
//! dessen Slot oder Endpunkt nicht sein kann, wird verworfen, bevor ein Klassentreiber es sieht.
//! Außerdem begrenzt: wie viele Ereignisse ein Durchlauf abholt (ein Gerät, das den Ring endlos
//! füllt, darf den Kern nicht festhalten) und wie viele unbeanspruchte Ereignisse zurückgelegt werden
//! (sonst wächst die Liste unbegrenzt).

/// Übertragungsereignis.
pub const EV_TRANSFER: u32 = 32;
/// Befehlsabschluss.
pub const EV_CMD: u32 = 33;
/// Höchstens so viele zurückgelegte, noch nicht abgeholte Ereignisse; das älteste fällt heraus.
pub const ZURUECK_MAX: usize = 256;

/// Typ eines Ereignisses.
pub fn typ(control: u32) -> u32 {
    (control >> 10) & 0x3f
}

/// Darf das Ereignis weitergereicht werden? `max_slots` = im Controller eingeschaltete Slots.
pub fn gueltig(control: u32, max_slots: u32) -> bool {
    let slot = control >> 24;
    let ep = (control >> 16) & 0x1f;
    match typ(control) {
        // Übertragung: ein eingeschalteter Slot und ein Endpunkt 1..=31 (DCI 0 gibt es nicht)
        EV_TRANSFER => (1..=max_slots).contains(&slot) && ep >= 1,
        // Befehl: Slot 0 (z. B. No-Op, Enable Slot ohne freien Slot) oder ein eingeschalteter Slot
        EV_CMD => slot <= max_slots,
        _ => true,
    }
}
