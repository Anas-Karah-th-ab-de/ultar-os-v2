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

use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ash::vk;

use super::buffer::{Buffer, MemKind, BUF_USAGE};
use super::ctx::{verr, Ctx, Dev, VkError, VkResult};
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
    buf: vk::Buffer,
    mem: vk::DeviceMemory,
    /// bei `Copy`: eigener Puffer (sonst None)
    owned: Option<Buffer>,
}

pub struct Weights {
    dev: Arc<Dev>,
    windows: Vec<Window>,
    pub mode: LoadMode,
    /// Sekunden fuer Import/Kopie
    pub load_secs: f64,
    pub bytes: u64,
    _private_map: Option<memmap2::MmapMut>,
}

const PAGE: usize = 4096;

/// Fenster planen: Tensoren nach Offset, Fenster seitenausgerichtet, je hoechstens `max` Bytes.
fn plan_windows(
    tensors: &[TensorInfo],
    map_len: usize,
    align: usize,
    max: usize,
) -> Vec<(usize, usize)> {
    let mut t: Vec<(usize, usize)> = tensors
        .iter()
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
    /// `private`, aber die Grafik liest kopierte Gewichte ~12 % schneller, siehe `docs/integration/ultar-infer.md` (Prüfung, Teil B)), bei Fehler `copy`.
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
            LoadMode::Import => {
                Self::import_ptr(&ctx.dev, g.map.as_ptr(), g.map.len(), &g.tensors, None)?
            }
            LoadMode::ImportPrivate => {
                let f =
                    File::open(path).map_err(|e| VkError(format!("{}: {e}", path.display())))?;
                // SAFETY: private Einblendung; Aenderungen bleiben im Prozess und werden nie geschrieben.
                let m = unsafe { memmap2::MmapOptions::new().map_copy(&f) }
                    .map_err(|e| VkError(format!("mmap: {e}")))?;
                if m.len() != g.map.len() {
                    return verr("Datei hat sich geaendert");
                }
                let (p, n) = (m.as_ptr(), m.len());
                Self::import_ptr(&ctx.dev, p, n, &g.tensors, Some(m))?
            }
            LoadMode::Copy => Self::copy(&ctx.dev, g)?,
        };
        w.mode = mode;
        w.load_secs = t0.elapsed().as_secs_f64();
        Ok(w)
    }

    fn import_ptr(
        dev: &Arc<Dev>,
        base: *const u8,
        len: usize,
        tensors: &[TensorInfo],
        keep: Option<memmap2::MmapMut>,
    ) -> VkResult<Weights> {
        let Some(ext) = dev.host_mem.as_ref() else {
            return verr("VK_EXT_external_memory_host fehlt");
        };
        let align = (dev.info.host_ptr_align as usize).max(PAGE);
        if base as usize % align != 0 {
            return verr("Einblendung nicht ausgerichtet");
        }
        let plan = plan_windows(
            tensors,
            len,
            align,
            dev.info.max_buffer.min(dev.info.max_alloc) as usize,
        );
        let d = &dev.device;
        let ht = vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT;
        let mut w = Weights {
            dev: dev.clone(),
            windows: vec![],
            mode: LoadMode::Import,
            load_secs: 0.0,
            bytes: 0,
            _private_map: None,
        };
        for (s, e) in plan {
            let ptr = unsafe { base.add(s) } as *mut std::ffi::c_void;
            let size = (e - s) as u64;
            let mut hp = vk::MemoryHostPointerPropertiesEXT::default();
            unsafe {
                (ext.fp().get_memory_host_pointer_properties_ext)(d.handle(), ht, ptr, &mut hp)
            }
            .result()?;
            use vk::MemoryPropertyFlags as F;
            let ti = dev
                .mem_type(hp.memory_type_bits, F::DEVICE_LOCAL, F::empty())
                .or_else(|| dev.mem_type(hp.memory_type_bits, F::empty(), F::empty()))
                .ok_or_else(|| VkError("kein Speichertyp fuer Import".into()))?;
            let mut ebi = vk::ExternalMemoryBufferCreateInfo::default().handle_types(ht);
            let buf = unsafe {
                d.create_buffer(
                    &vk::BufferCreateInfo::default()
                        .size(size)
                        .usage(BUF_USAGE)
                        .push_next(&mut ebi),
                    None,
                )?
            };
            let req = unsafe { d.get_buffer_memory_requirements(buf) };
            if req.size > size || req.memory_type_bits & (1 << ti) == 0 {
                unsafe { d.destroy_buffer(buf, None) };
                return verr(format!(
                    "Puffer verlangt {} B / Typen {:#x}",
                    req.size, req.memory_type_bits
                ));
            }
            let mut imp = vk::ImportMemoryHostPointerInfoEXT::default()
                .handle_type(ht)
                .host_pointer(ptr);
            let mut fl = vk::MemoryAllocateFlagsInfo::default()
                .flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
            let ai = vk::MemoryAllocateInfo::default()
                .allocation_size(size)
                .memory_type_index(ti)
                .push_next(&mut imp)
                .push_next(&mut fl);
            let mem = match unsafe { d.allocate_memory(&ai, None) } {
                Ok(m) => m,
                Err(e) => {
                    unsafe { d.destroy_buffer(buf, None) };
                    return verr(format!("Import {size} B bei {s:#x}: {e:?}"));
                }
            };
            unsafe { d.bind_buffer_memory(buf, mem, 0)? };
            let addr = unsafe {
                d.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(buf))
            };
            w.bytes += size;
            w.windows.push(Window {
                start: s,
                end: e,
                addr,
                buf,
                mem,
                owned: None,
            });
        }
        w._private_map = keep;
        Ok(w)
    }

    fn copy(dev: &Arc<Dev>, g: &Gguf) -> VkResult<Weights> {
        let plan = plan_windows(&g.tensors, g.map.len(), PAGE, dev.info.max_buffer as usize);
        let mut w = Weights {
            dev: dev.clone(),
            windows: vec![],
            mode: LoadMode::Copy,
            load_secs: 0.0,
            bytes: 0,
            _private_map: None,
        };
        for (s, e) in plan {
            let e2 = e.min(g.map.len());
            let b = Buffer::new(dev, (e - s) as u64, MemKind::Device)?;
            b.write(0, &g.map[s..e2]);
            w.bytes += (e - s) as u64;
            w.windows.push(Window {
                start: s,
                end: e,
                addr: b.addr,
                buf: vk::Buffer::null(),
                mem: vk::DeviceMemory::null(),
                owned: Some(b),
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
        let d = &self.dev.device;
        unsafe {
            let _ = d.device_wait_idle();
        }
        for w in self.windows.drain(..) {
            if w.owned.is_none() {
                unsafe {
                    d.destroy_buffer(w.buf, None);
                    d.free_memory(w.mem, None);
                }
            }
        }
    }
}
