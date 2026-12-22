//! The shipped kernel's side of the DisplayLink dock (`dl3.rs`, cargo feature `displaylink`): nothing.
//! The real driver links `drivers/kernel/dl3`, which is GPL-2.0-only (protocol and codec after the Vino
//! driver), so a kernel that is given to others is built without it: the screens of such a dock stay
//! dark, its keyboard, hub and network functions work as before. The callers (attach, hot-plug, the
//! kernel's loops) stay the same in both builds.

use super::Desc;
use alloc::string::String;

/// The mark of a kernel without GPL code, read from the kernel file by
/// `tools/release/check-kern-gpl.sh` (build-kern.sh, the system tree, the release and the CI's kernel gate
/// refuse a kernel without it or with the mark of `dl3.rs`).
pub static KENNUNG: [u8; 29] = *b"ULTAR-KENNUNG:DISPLAYLINK=AUS";

/// Vendor id of DisplayLink.
pub(super) const VENDOR: u16 = 0x17e9;

/// No display function is ever taken.
pub(super) fn is_display(_: &Desc) -> bool {
    false
}

/// For the kernel log: why the screens stay dark. Keeps [`KENNUNG`] in the kernel file (the linker drops
/// what no code uses).
pub(super) fn describe(_: &[u8], _: &[Desc]) -> String {
    core::hint::black_box(&KENNUNG);
    String::from(" (this kernel is built without the DisplayLink driver)")
}

pub(super) fn attach(_: &super::Hc, _: u32, _: u8, _: (u32, u32)) {}

pub(super) fn remove(_: &super::Hc, _: u32) {}

pub(super) fn poll(_: &mut super::Hc) {}

/// Never a picture on its way to a dock.
pub fn pictures_move() -> bool {
    false
}

pub fn mirror(_idle: bool) {}
