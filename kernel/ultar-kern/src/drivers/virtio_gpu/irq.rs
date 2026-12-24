//! The device's message interrupts: one when it answered, one when a display of the host changed. Without them (a device
//! or a machine without MSI-X) the timer's looks take the answers and [`super::poll`] asks for changes now and then.

use super::super::virtio::Transport;
use super::{CHANGED, GPU};
use crate::pci::PciDev;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// Table entries: changes, answers.
const CHANGE: u16 = 0;
const ANSWER: u16 = 1;

/// Their vectors while the device sends them.
static VECTORS: Mutex<Option<[u8; 2]>> = Mutex::new(None);
/// Interrupts since the start: answers, changes.
static SEEN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn on_answer(_vector: u8) {
    SEEN[0].fetch_add(1, Ordering::Relaxed);
    // (somebody else has the device: takes the answers itself)
    if let Some(gpu) = GPU.try_lock().as_deref_mut().and_then(Option::as_mut) {
        gpu.dev.answers();
    }
}

fn on_change(_vector: u8) {
    SEEN[1].fetch_add(1, Ordering::Relaxed);
    CHANGED.store(true, Ordering::Release);
    crate::apic::wake_waiters();
}

/// Gives the device its vectors, before its queue `queue` is set up.
pub(super) fn set_up(d: &PciDev, t: &Transport, queue: u16) {
    let mut vectors = VECTORS.lock();
    let Some(change) = crate::msi::alloc(on_change) else { return };
    let Some(answer) = crate::msi::alloc(on_answer) else { return crate::msi::free(change) };
    let entries = [(CHANGE, change), (ANSWER, answer)].map(|(index, vector)| crate::msi::MsixEntry { index, vector });
    if crate::msi::program_msix(d, &entries, crate::apic::id()).is_err() || !t.vectors(CHANGE, queue, ANSWER) {
        crate::msi::off(d);
        crate::msi::free(change);
        crate::msi::free(answer);
        return;
    }
    *vectors = Some([change, answer]);
}

/// The device was reset: it is told its table entries again.
pub(super) fn again(t: &Transport, queue: u16) {
    if on() {
        t.vectors(CHANGE, queue, ANSWER);
    }
}

/// The device leaves.
pub(super) fn off(d: &PciDev) {
    if let Some(v) = VECTORS.lock().take() {
        crate::msi::off(d);
        v.into_iter().for_each(crate::msi::free);
    }
}

pub(super) fn on() -> bool {
    VECTORS.lock().is_some()
}

/// For the state line.
pub(super) fn word() -> String {
    match on() {
        true => format!("by interrupt ({}, changes {})", SEEN[0].load(Ordering::Relaxed), SEEN[1].load(Ordering::Relaxed)),
        false => String::from("on asking"),
    }
}
