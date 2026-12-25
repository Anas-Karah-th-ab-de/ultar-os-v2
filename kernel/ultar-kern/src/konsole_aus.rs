//! The shipped kernel's side of the kernel console (`shell.rs`, cargo feature `konsole`): there is none. No command is
//! read from the serial line or a keyboard; after the session only the two keys restart and power off remain
//! (`startseite::ende`, docs/archiv/architecture/kern-altlast-3.7.md, S7).

/// The mark of a kernel without the console, read from the kernel file by `tools/release/check-kern-konsole.sh`
/// (build-kern.sh, the system tree, the release and the CI's kernel gate refuse a kernel without it).
pub static KENNUNG: [u8; 25] = *b"ULTAR-KENNUNG:KONSOLE=AUS";

/// After the start: no console, the two keys. After a self test its text stays on the screen.
pub fn nach_dem_start(_rt: *mut crate::efi::RuntimeServices, _installiert: bool) -> ! {
    core::hint::black_box(&KENNUNG);
    crate::startseite::ende(!crate::selftest::wanted())
}
