//! Modellgewichte fuer die Grafik – moeglichst ohne Kopie.
//!
//! Die Datei ist eingeblendet (mmap). Mit `VK_EXT_external_memory_host` wird der Speicher der
//! Einblendung direkt als Vulkan-Speicher eingebunden. Host-Zeiger muessen 4-KiB-ausgerichtet sein,
//! Tensoren liegen aber nur 32-Byte-ausgerichtet → es werden seitenausgerichtete Fenster importiert
//! (je hoechstens `maxBufferSize` = 4 GiB) und jeder Tensor bekommt seine Geraeteadresse
//! (Fensteradresse + Byte-Versatz). Kerne arbeiten nur mit Adressen, daher gibt es keine
//! Binding-Grenzen.
//!
//! Arten ([`LoadMode`]):
//! - `Import`: die mmap aus [`Gguf`] (nur lesbar, MAP_SHARED) direkt importieren.
//! - `ImportPrivate`: eigene Einblendung MAP_PRIVATE lesen+schreiben importieren (der Treiber
//!   verlangt beschreibbare Seiten; der Kern legt dabei private Kopien der Seiten an).
//! - `Copy`: Gerätepuffer anlegen und kopieren (Ersatzweg).

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ultar_hal_vk::import::PAGE;
use ultar_hal_vk::{HostWindow, Mapping};

use super::buffer::{Buffer, MemKind};
use super::ctx::{Ctx, VkError, VkResult};
use super::verr;
use crate::gguf::{Gguf, TensorInfo};
use crate::quant::GgmlType;

/// Verweis auf einen Gewichtstensor auf der Grafik
#[derive(Clone, Copy, Debug)]
pub struct WRef {
    /// Geraeteadresse des ersten Bytes
    pub addr: u64,
    pub ty: GgmlType,
    /// [Eingang, Ausgang, Experten] (fehlende = 1)
    pub ne: [u64; 3],
    pub row_bytes: u64,
    pub n_bytes: u64,
}

impl WRef {
    /// Bytes je Experte (ne1 Zeilen)
    pub fn expert_stride(&self) -> u64 {
        self.ne[1] * self.row_bytes
    }
    /// Alle Zeilen (ne1·ne2)
    pub fn rows(&self) -> u64 {
        self.ne[1] * self.ne[2]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadMode {
    Import,
    ImportPrivate,
    Copy,
}

impl LoadMode {
    pub fn parse(s: &str) -> Option<LoadMode> {
        Some(match s {
            "import" => LoadMode::Import,
            "private" => LoadMode::ImportPrivate,
            "copy" => LoadMode::Copy,
            _ => return None,
        })
    }
}

struct Window {
    /// Byte-Bereich in der Datei
    start: usize,
    end: usize,
    addr: u64,
    /// bei `Import`/`ImportPrivate`: importiertes Fenster (haelt die Einblendung fest)
    _import: Option<HostWindow>,
    /// bei `Copy`: eigener Puffer
    _owned: Option<Buffer>,
}

pub struct Weights {
    ctx: Ctx,
    windows: Vec<Window>,
    pub mode: LoadMode,
    /// Sekunden fuer Import/Kopie
    pub load_secs: f64,
    pub bytes: u64,
}

/// Fenster planen: Tensoren nach Offset, Fenster seitenausgerichtet, je hoechstens `max` Bytes.
fn plan_windows(
    tensors: &[TensorInfo],
    map_len: usize,
    align: usize,
    max: usize,
) -> Vec<(usize, usize)> {
    // Tensoren ueber ein Fenster hinaus (N-Gramm-Tabelle von Qwen4) bekommen keine Adresse; wer sie braucht,
    // legt eigene Puffer an
    let mut t: Vec<(usize, usize)> = tensors
        .iter()
        .filter(|t| t.n_bytes + align <= max)
        .map(|t| (t.offset, t.offset + t.n_bytes))
        .collect();
    t.sort();
    let lim = map_len.div_ceil(align) * align;
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (s, e) in t {
        let s = s / align * align;
        let e = (e.div_ceil(align) * align).min(lim);
        match out.last_mut() {
            Some(w) if e - w.0 <= max => w.1 = w.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

impl Weights {
    /// Laedt nach `ULTAR_WEIGHTS` (import|private|copy); Standard: `copy` (gemessen: gleiche Ladezeit wie
    /// `private`, aber die Grafik liest kopierte Gewichte ~12 % schneller, siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil B)), bei Fehler `copy`.
    pub fn load(ctx: &Ctx, g: &Gguf, path: &Path) -> VkResult<Weights> {
        let mode = std::env::var("ULTAR_WEIGHTS")
            .ok()
            .and_then(|s| LoadMode::parse(&s))
            .unwrap_or(LoadMode::Copy);
        match Self::load_mode(ctx, g, path, mode) {
            Ok(w) => Ok(w),
            Err(e) if mode != LoadMode::Copy => {
                eprintln!("Gewichte: {mode:?} fehlgeschlagen ({e}) – Ersatzweg Kopie");
                Self::load_mode(ctx, g, path, LoadMode::Copy)
            }
            Err(e) => Err(e),
        }
    }

    pub fn load_mode(ctx: &Ctx, g: &Gguf, path: &Path, mode: LoadMode) -> VkResult<Weights> {
        let t0 = Instant::now();
        let mut w = match mode {
            LoadMode::Import => Self::import(ctx, &g.map, &g.tensors)?,
            LoadMode::ImportPrivate => {
                // private Einblendung lesen+schreiben: der Treiber verlangt beschreibbare Seiten
                let m = Mapping::open_private(path)
                    .map_err(|e| VkError(format!("{}: {e}", path.display())))?;
                if m.len() != g.map.len() {
                    return verr("Datei hat sich geaendert");
                }
                Self::import(ctx, &Arc::new(m), &g.tensors)?
            }
            LoadMode::Copy => Self::copy(ctx, g)?,
        };
        w.mode = mode;
        w.load_secs = t0.elapsed().as_secs_f64();
        Ok(w)
    }

    /// Fenster der Einblendung `map` ohne Kopie importieren (jedes Fenster haelt `map` fest)
    fn import(ctx: &Ctx, map: &Arc<Mapping>, tensors: &[TensorInfo]) -> VkResult<Weights> {
        let Some(align) = ctx.host_import_align() else {
            return verr("VK_EXT_external_memory_host fehlt");
        };
        let info = ctx.info();
        let plan = plan_windows(
            tensors,
            map.len(),
            align,
            info.max_buffer.min(info.max_alloc) as usize,
        );
        let mut w = Weights {
            ctx: ctx.clone(),
            windows: vec![],
            mode: LoadMode::Import,
            load_secs: 0.0,
            bytes: 0,
        };
        for (s, e) in plan {
            let hw = ctx.import_host(map, s, e)?;
            w.bytes += hw.size;
            w.windows.push(Window {
                start: s,
                end: e,
                addr: hw.addr,
                _import: Some(hw),
                _owned: None,
            });
        }
        Ok(w)
    }

    fn copy(ctx: &Ctx, g: &Gguf) -> VkResult<Weights> {
        let plan = plan_windows(
            &g.tensors,
            g.map.len(),
            PAGE,
            ctx.info().max_buffer as usize,
        );
        let mut w = Weights {
            ctx: ctx.clone(),
            windows: vec![],
            mode: LoadMode::Copy,
            load_secs: 0.0,
            bytes: 0,
        };
        for (s, e) in plan {
            let e2 = e.min(g.map.len());
            let b = ctx.buffer((e - s) as u64, MemKind::Device)?;
            b.write(0, &g.map[s..e2])?;
            w.bytes += (e - s) as u64;
            w.windows.push(Window {
                start: s,
                end: e,
                addr: b.addr,
                _import: None,
                _owned: Some(b),
            });
        }
        Ok(w)
    }

    /// (Geraeteadresse, Bytes) aller Fenster (Bytes auf 16 abgerundet)
    pub fn ranges(&self) -> Vec<(u64, u64)> {
        self.windows
            .iter()
            .map(|w| (w.addr, (w.end - w.start) as u64 / 16 * 16))
            .collect()
    }

    /// Anzahl der Fenster
    pub fn n_windows(&self) -> usize {
        self.windows.len()
    }

    /// Geraeteadresse fuer einen Datei-Bereich (muss in einem Fenster liegen)
    pub fn addr_of(&self, offset: usize, n: usize) -> Option<u64> {
        self.windows
            .iter()
            .find(|w| w.start <= offset && offset + n <= w.end)
            .map(|w| w.addr + (offset - w.start) as u64)
    }

    pub fn wref(&self, t: &TensorInfo) -> VkResult<WRef> {
        let addr = self
            .addr_of(t.offset, t.n_bytes)
            .ok_or_else(|| VkError(format!("Tensor {} ausserhalb der Fenster", t.name)))?;
        let ne = [
            t.dims[0],
            t.dims.get(1).copied().unwrap_or(1),
            t.dims.get(2).copied().unwrap_or(1),
        ];
        Ok(WRef {
            addr,
            ty: t.ty,
            ne,
            row_bytes: t.row_bytes() as u64,
            n_bytes: t.n_bytes as u64,
        })
    }

    pub fn get(&self, g: &Gguf, name: &str) -> Option<WRef> {
        // ein Tensor ausserhalb der Fenster ist fuer den Aufrufer nicht da
        g.tensor(name).and_then(|t| self.wref(t).ok())
    }
}

impl Drop for Weights {
    fn drop(&mut self) {
        // wie bisher: einmal auf das Geraet warten, dann alle Fenster freigeben
        self.ctx.wait_idle();
        self.windows.clear();
    }
}
