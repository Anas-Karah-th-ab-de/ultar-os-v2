//! NPU-HAL von Ultar: ein vorab uebersetztes Netz (Blob aus `tools/npu/blobs.py`, OpenVINO-Ausfuhr fuer die
//! NPU 37xx: ELF mit Anhang `OVNPU`) ueber Level Zero und die Graph-Erweiterung laden und rechnen – ohne
//! OpenVINO auf dem Geraet. Auf Linux kommen Lader und NPU-Treiber aus Intels Paketen (`libze_loader.so.1`,
//! `libze_intel_npu.so`), auf Ultar aus dem Paket der NPU-Laufzeit (`integration/intel-npu.md`).
//!
//! Gebrauch: [`Npu::open`] einmal (in einem `Arc`), je Modell [`Net::load`], dann [`Net::input`] fuellen, [`Net::run`],
//! [`Net::output`] lesen. Ein- und Ausgaenge liegen in Host-Speicher, den der Treiber der NPU einblendet;
//! Initialisierung und Ausfuehrung sind je Netz einmal aufgezeichnet (zwei Befehlslisten).
//! Alles `unsafe` steht hier; die Schnittstelle nach aussen ist sicher.

mod ffi;
pub mod handover;
mod net;

pub use net::{Arg, Net, Precision};

use ffi::{Fns, GraphDdi, Handle};
use std::ffi::c_void;
use std::fmt;

/// Fehler der NPU-HAL
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpuError(pub String);

impl fmt::Display for NpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NPU: {}", self.0)
    }
}

impl std::error::Error for NpuError {}

pub type NpuResult<T> = Result<T, NpuError>;

pub(crate) fn check(r: ffi::ZeResult, what: &str) -> NpuResult<()> {
    if r == 0 {
        Ok(())
    } else {
        Err(NpuError(format!("{what}: Level-Zero-Ergebnis {r:#x}")))
    }
}

/// Groesster Lese-Aufruf beim Laden eines Blobs
const READ_CHUNK: usize = 8 << 20;

/// Liest einen Blob in Stuecken von 8 MiB: der Ultar-Kern lehnt einen einzelnen Lese-Aufruf ueber
/// Hunderte MiB mit ENOMEM ab (Whisper-Decoder 365 MB, Fernpruefkern am Beelink 14.12.2026), wie ihn
/// `std::fs::read` mit der Dateigroesse als Wunsch stellt.
pub fn read_blob(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len() as usize;
    let mut out = vec![0u8; size];
    let mut at = 0;
    while at < size {
        let end = (at + READ_CHUNK).min(size);
        let n = f.read(&mut out[at..end])?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "Blob kuerzer als gemeldet",
            ));
        }
        at += n;
    }
    Ok(out)
}

/// Der Level-Zero-Lader des Pakets `npu-laufzeit` (`tools/ultar-paketbau/pakete/npu-laufzeit`)
pub const PKG_LOADER: &str = "/pkg/npu-laufzeit/lib/libze_loader.so.1";
/// Der NPU-Treiber desselben Pakets
pub const PKG_DRIVER: &str = "/pkg/npu-laufzeit/lib/libze_intel_npu.so.1";

/// Eine geoeffnete NPU: Lader, Treiber, Geraet, Kontext, synchrone Befehlswarteschlange, Graph-Tabelle
pub struct Npu {
    fns: Fns,
    ddi: *const GraphDdi,
    dev: Handle,
    ctx: Handle,
    queue: Handle,
    // zuletzt freigeben: die Funktionszeiger oben zeigen in diese Bibliothek
    _lib: libloading::Library,
}

impl Npu {
    /// Lader oeffnen (`ULTAR_ZE_LOADER`, sonst der des Pakets `npu-laufzeit`, sonst `libze_loader.so.1` des
    /// Systems), ersten Treiber und erstes Geraet nehmen, Kontext und Warteschlange anlegen, Graph-Erweiterung 1.2
    /// holen
    pub fn open() -> NpuResult<Npu> {
        // ein statisches Programm kann keine gemeinsame Bibliothek nachladen (dlopen im statischen Bau)
        if handover::STATIC {
            return Err(NpuError(format!(
                "statischer Bau ohne Lader; die NPU rechnet der NPU-Bau unter {}",
                handover::DIR
            )));
        }
        let path = std::env::var("ULTAR_ZE_LOADER").unwrap_or_else(|_| {
            if std::path::Path::new(PKG_LOADER).is_file() {
                PKG_LOADER.into()
            } else {
                "libze_loader.so.1".into()
            }
        });
        // Der Lader sucht Treiber nur in den Bibliotheksordnern des Systems (/lib, /usr/lib, ld.so.conf), nicht in
        // seinem eigenen Ordner: beim Lader des Pakets ihm den Treiber des Pakets nennen
        if path == PKG_LOADER && std::env::var_os("ZE_ENABLE_ALT_DRIVERS").is_none() {
            std::env::set_var("ZE_ENABLE_ALT_DRIVERS", PKG_DRIVER);
        }
        // SAFETY: Der Lader hat keine Initialisierung mit Nebenwirkungen beim Laden, die Rust-Annahmen
        // verletzt; seine Funktionen werden nur mit den Signaturen aus `ffi` aufgerufen.
        let lib = unsafe { libloading::Library::new(&path) }
            .map_err(|e| NpuError(format!("{path} nicht ladbar: {e}")))?;
        let fns = Fns::load(&lib).map_err(|e| NpuError(format!("Symbol fehlt: {e}")))?;
        let (drv, dev) = Self::first_device(&fns)?;
        let ddi = Self::graph_table(&fns, drv)?;
        let (ctx, queue) = Self::context_and_queue(&fns, drv, dev)?;
        Ok(Npu {
            fns,
            ddi,
            dev,
            ctx,
            queue,
            _lib: lib,
        })
    }

    fn first_device(fns: &Fns) -> NpuResult<(Handle, Handle)> {
        let (mut n, mut drv, mut dev) = (1u32, std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: Aufrufe nach ze_api.h mit gueltigen Ausgabezeigern auf lokale Variablen (Platz fuer 1).
        unsafe {
            check((fns.init)(0), "zeInit")?;
            check((fns.driver_get)(&mut n, &mut drv), "zeDriverGet")?;
            if n == 0 || drv.is_null() {
                return Err(NpuError("kein Level-Zero-Treiber".into()));
            }
            n = 1;
            check((fns.device_get)(drv, &mut n, &mut dev), "zeDeviceGet")?;
        }
        if n == 0 || dev.is_null() {
            return Err(NpuError("kein Geraet am Treiber".into()));
        }
        Ok((drv, dev))
    }

    fn graph_table(fns: &Fns, drv: Handle) -> NpuResult<*const GraphDdi> {
        let mut t: *mut c_void = std::ptr::null_mut();
        // SAFETY: Name ist nullterminiert; der Treiber liefert einen Zeiger auf seine statische Tabelle.
        let r = unsafe { (fns.ext_fn)(drv, ffi::GRAPH_EXT_1_2.as_ptr().cast(), &mut t) };
        check(r, "Graph-Erweiterung 1.2")?;
        if t.is_null() {
            return Err(NpuError("Graph-Erweiterung ohne Tabelle".into()));
        }
        Ok(t as *const GraphDdi)
    }

    fn context_and_queue(fns: &Fns, drv: Handle, dev: Handle) -> NpuResult<(Handle, Handle)> {
        let cd = ffi::Desc {
            stype: ffi::ST_CONTEXT_DESC,
            next: std::ptr::null(),
            flags: 0,
        };
        let qd = ffi::QueueDesc {
            stype: ffi::ST_COMMAND_QUEUE_DESC,
            next: std::ptr::null(),
            ordinal: 0,
            index: 0,
            flags: 0,
            mode: ffi::QUEUE_MODE_SYNCHRONOUS,
            priority: 0,
        };
        let (mut ctx, mut q) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: Beschreibungen leben bis zum Ende der Aufrufe; Ausgaben gehen in lokale Variablen.
        unsafe {
            check((fns.context_create)(drv, &cd, &mut ctx), "zeContextCreate")?;
            if let Err(e) = check(
                (fns.queue_create)(ctx, dev, &qd, &mut q),
                "zeCommandQueueCreate",
            ) {
                (fns.context_destroy)(ctx);
                return Err(e);
            }
        }
        Ok((ctx, q))
    }

    pub(crate) fn ddi(&self) -> &GraphDdi {
        // SAFETY: Die Tabelle gehoert dem Treiber und lebt so lange wie die geladene Bibliothek (`_lib`).
        unsafe { &*self.ddi }
    }

    /// Host-Speicher, den die NPU lesen und schreiben kann (Ausrichtung 4096)
    pub(crate) fn alloc_host(&self, bytes: usize) -> NpuResult<*mut c_void> {
        let d = ffi::Desc {
            stype: ffi::ST_HOST_MEM_ALLOC_DESC,
            next: std::ptr::null(),
            flags: 0,
        };
        let mut p = std::ptr::null_mut();
        // SAFETY: gueltiger Kontext, Beschreibung lebt bis zum Ende des Aufrufs.
        let r = unsafe { (self.fns.mem_alloc_host)(self.ctx, &d, bytes.max(1), 4096, &mut p) };
        check(r, "zeMemAllocHost")?;
        Ok(p)
    }

    pub(crate) fn free_host(&self, p: *mut c_void) {
        // SAFETY: `p` stammt aus `alloc_host` desselben Kontexts und wird genau einmal freigegeben.
        unsafe { (self.fns.mem_free)(self.ctx, p) };
    }
}

// SAFETY: Treiber, Kontext und Warteschlange von Level Zero sind fuer gleichzeitige Aufrufe aus mehreren Faeden
// gedacht; `Npu` aendert nach `open` keinen eigenen Zustand mehr (nur Aufrufe mit Handles).
unsafe impl Send for Npu {}
// SAFETY: siehe `Send`; geteilte Aufrufe (Speicher, Warteschlange) sind im Level-Zero-Treiber abgesichert.
unsafe impl Sync for Npu {}

impl Drop for Npu {
    fn drop(&mut self) {
        // SAFETY: Alle `Net` leihen `Npu` und sind vorher beendet; Warteschlange und Kontext gehoeren uns.
        unsafe {
            (self.fns.queue_destroy)(self.queue);
            (self.fns.context_destroy)(self.ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_blob_is_read_whole_in_pieces() {
        let p = std::env::temp_dir().join(format!("npu-blob-{}", std::process::id()));
        let data: Vec<u8> = (0..(super::READ_CHUNK * 2 + 123))
            .map(|i| (i % 251) as u8)
            .collect();
        std::fs::write(&p, &data).unwrap();
        assert_eq!(super::read_blob(&p).unwrap(), data);
        std::fs::remove_file(&p).unwrap();
    }
}
