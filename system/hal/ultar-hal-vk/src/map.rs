//! Einblendung einer Datei (mmap) – die Modelldatei liegt so ohne Kopie im Speicher.

use std::fs::File;
use std::path::Path;

/// Eingeblendete Datei; deref zu `[u8]`
pub struct Mapping {
    inner: Inner,
}

enum Inner {
    Shared(memmap2::Mmap),
    Private(memmap2::MmapMut),
}

impl Mapping {
    /// Blendet `path` nur lesbar ein (MAP_SHARED).
    ///
    /// Vertrag: die Datei wird waehrend des Laufs von niemandem veraendert oder gekuerzt (Modelldateien
    /// liegen schreibgeschuetzt unter /pkg bzw. /opt). Ein Kuerzen von aussen fuehrt zu SIGBUS, nicht zu
    /// falschen Daten im Rust-Sinn; geaenderte Bytes waeren nur geaenderte Gewichte.
    pub fn open(path: &Path) -> std::io::Result<Mapping> {
        let f = File::open(path)?;
        // SAFETY: nur lesende Einblendung einer Datei, die nach dem Vertrag oben waehrend des Laufs
        // unveraendert bleibt; die Einblendung lebt so lange wie `Mapping`.
        let m = unsafe { memmap2::Mmap::map(&f)? };
        Ok(Mapping {
            inner: Inner::Shared(m),
        })
    }

    /// Blendet `path` privat lesbar und beschreibbar ein (MAP_PRIVATE): Aenderungen bleiben im Prozess
    /// und werden nie geschrieben (manche Treiber verlangen beschreibbare Seiten fuer den Import).
    pub fn open_private(path: &Path) -> std::io::Result<Mapping> {
        let f = File::open(path)?;
        // SAFETY: private Einblendung (Copy-on-Write); Schreiben von aussen gilt derselbe Vertrag wie bei
        // `open`. Rust-seitig wird nur lesend darauf zugegriffen (`Deref<Target = [u8]>`).
        let m = unsafe { memmap2::MmapOptions::new().map_copy(&f)? };
        Ok(Mapping {
            inner: Inner::Private(m),
        })
    }

    /// Ob die Einblendung beschreibbar (privat) ist
    pub fn is_private(&self) -> bool {
        matches!(self.inner, Inner::Private(_))
    }
}

impl std::ops::Deref for Mapping {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match &self.inner {
            Inner::Shared(m) => m,
            Inner::Private(m) => m,
        }
    }
}
