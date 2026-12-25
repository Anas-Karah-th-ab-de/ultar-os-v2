//! `/proc/ultar/pci-griffe`: what the device handles hold.

use super::{block, leitung, netz, ton, FIRED, HELD};
use core::fmt::Write;
use core::sync::atomic::Ordering;

/// One line per bound device, the interrupts taken for handles, and the lines of the bridges.
pub fn text() -> alloc::string::String {
    let mut s = alloc::string::String::new();
    let held = HELD.lock().clone();
    if held.is_empty() {
        s.push_str("keine\n");
    }
    for (bus, dev, func) in held {
        let _ = writeln!(s, "{bus:02x}:{dev:02x}.{func} gebunden");
    }
    let _ = writeln!(s, "unterbrechungen:{}", FIRED.iter().map(|f| f.load(Ordering::Relaxed)).sum::<u64>());
    let _ = writeln!(s, "leitungsmeldungen:{}", leitung::reports());
    let _ = writeln!(s, "zufall-von-programmen:{}", crate::zufall::VON_PROGRAMM.load(Ordering::Relaxed));
    let _ = writeln!(s, "haenger-beendet:{}", super::haenger::ended());
    let _ = writeln!(s, "dma-fehler-beendet:{}", super::sturm::ended());
    crate::devices::rueckfall::text(&mut s);
    netz::text(&mut s);
    ton::text(&mut s);
    super::kamera::text(&mut s);
    super::hci::text(&mut s);
    super::wlan::text(&mut s);
    super::npu::text(&mut s);
    block::text(&mut s);
    if let Some(l) = super::anzeige::line() {
        let _ = writeln!(s, "{l}");
    }
    s
}
