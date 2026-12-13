//! Sitzungsweiche des Installationsmediums.
//!
//! Der Kern enthält keinen Installer (docs/architecture/kern-altlast-3.7.md, S4): installiert wird mit
//! `ultar-installer-ui` in der Sitzung `installer`, die `ultar-init` startet, wenn die Marke `ultar-installer` auf
//! der Startpartition des Mediums die Zeile `session=init` hat (docs/integration/installer-boot.md). Hier steht nur,
//! ob von einem Installationsmedium gestartet wurde und ob dessen Sitzung läuft (`/proc/cmdline`, `rawpart.rs`).

use alloc::string::String;

/// Startmedium mit Installationspartition `ULTAR-INSTALL`?
pub fn startmedium_ist_installer() -> bool {
    crate::efi::VOM_INSTALLER.load(core::sync::atomic::Ordering::Relaxed)
}

/// The graphical installer session runs (ultar-init with the profile `installer`, `/proc/cmdline`).
static SITZUNG: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Whether the graphical installer session was started.
pub fn sitzung_aktiv() -> bool {
    SITZUNG.load(core::sync::atomic::Ordering::Relaxed)
}

/// Installation medium whose marker file `ultar-installer` (on its start partition) has the line
/// `session=init`: the service manager starts the installer session (profile `installer`:
/// compositor and `ultar-installer-ui`, no desktop).
/// With the line `session=console` the kernel's console follows instead (the kernel tests; the
/// disk nodes still need the installer's identity).
/// Returns `false` when the medium asks for neither or the session cannot start: the kernel has
/// no installer of its own, `main.rs` says so and the console follows.
pub fn sitzung_starten() -> bool {
    if !startmedium_ist_installer() {
        return false;
    }
    let marke = ["/boot/efi/ultar-installer", "/ultar-installer"]
        .iter()
        .find_map(|p| crate::fs::read_all(p));
    let zeile = |w: &str| {
        marke
            .as_ref()
            .is_some_and(|m| String::from_utf8_lossy(m).lines().any(|l| l.trim() == w))
    };
    if zeile("session=console") {
        crate::kprintln!("[installer] installation medium: console (session=console)");
        return true;
    }
    if !zeile("session=init") {
        return false;
    }
    SITZUNG.store(true, core::sync::atomic::Ordering::Relaxed);
    crate::kprintln!("[installer] graphical installer session (ultar-init, profile installer)");
    let ok = crate::shell::init_starten();
    if !ok {
        SITZUNG.store(false, core::sync::atomic::Ordering::Relaxed);
    }
    ok
}
