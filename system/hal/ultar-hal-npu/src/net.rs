//! Ein geladenes Netz auf der NPU: Ein-/Ausgaenge im Host-Speicher, Initialisierung einmal, Ausfuehrung als
//! vorab aufgezeichnete Befehlsliste.

use crate::ffi::{self, Handle};
use crate::{check, Npu, NpuError, NpuResult};
use std::ffi::{c_void, CStr};
use std::sync::Arc;

/// Zahlenformat eines Arguments (nur die Formate, die die Ultar-Modelle brauchen)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precision {
    F32,
    F16,
    I32,
    I64,
    U8,
}

impl Precision {
    fn from_ze(p: u32) -> NpuResult<Precision> {
        Ok(match p {
            0x01 => Precision::F32,
            0x02 => Precision::F16,
            0x05 => Precision::I32,
            0x11 => Precision::I64,
            0x04 => Precision::U8,
            _ => return Err(NpuError(format!("Format {p:#x} nicht unterstuetzt"))),
        })
    }

    /// Bytes je Wert
    pub fn bytes(self) -> usize {
        match self {
            Precision::F32 | Precision::I32 => 4,
            Precision::F16 => 2,
            Precision::I64 => 8,
            Precision::U8 => 1,
        }
    }
}

/// Ein Ein- oder Ausgang des Netzes
#[derive(Debug, Clone)]
pub struct Arg {
    pub name: String,
    pub output: bool,
    /// Form ohne angehaengte Einsen (z. B. 1×1600 statt 1×1600×1)
    pub dims: Vec<usize>,
    pub precision: Precision,
}

impl Arg {
    /// Anzahl der Werte
    pub fn len(&self) -> usize {
        self.dims.iter().product()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

struct Slot {
    arg: Arg,
    mem: *mut c_void,
    bytes: usize,
}

/// Ein Netz auf der NPU
pub struct Net {
    npu: Arc<Npu>,
    graph: Handle,
    exec: Handle,
    slots: Vec<Slot>,
}

impl Net {
    /// Blob laden (ELF der NPU-Uebersetzung, Anhang darf bleiben), Argumente anlegen, initialisieren
    pub fn load(npu: &Arc<Npu>, blob: &[u8]) -> NpuResult<Net> {
        if blob.len() < 4 || &blob[..4] != b"\x7fELF" {
            return Err(NpuError("Blob ist kein NPU-ELF".into()));
        }
        let graph = Self::create(npu, blob)?;
        let mut net = Net {
            npu: npu.clone(),
            graph,
            exec: std::ptr::null_mut(),
            slots: Vec::new(),
        };
        net.bind_args()?;
        net.initialize()?;
        net.exec = net.record(|n, l| {
            // SAFETY: Liste offen, Graph gueltig, Argumente gebunden; keine Ereignisse.
            let r = unsafe {
                (n.npu.ddi().append_exec)(
                    l,
                    n.graph,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            check(r, "AppendGraphExecute")
        })?;
        Ok(net)
    }

    fn create(npu: &Npu, blob: &[u8]) -> NpuResult<Handle> {
        let d = ffi::GraphDesc {
            stype: ffi::ST_GRAPH_DESC,
            next: std::ptr::null(),
            format: ffi::GRAPH_FORMAT_NATIVE,
            size: blob.len(),
            input: blob.as_ptr(),
            flags: c"".as_ptr(),
        };
        let mut g = std::ptr::null_mut();
        // SAFETY: `blob` lebt bis zum Ende des Aufrufs (der Treiber kopiert ihn), Ausgabe in lokale Variable.
        let r = unsafe { (npu.ddi().create)(npu.ctx, npu.dev, &d, &mut g) };
        check(r, "GraphCreate")?;
        Ok(g)
    }

    fn bind_args(&mut self) -> NpuResult<()> {
        let mut gp = ffi::GraphProps {
            stype: ffi::ST_GRAPH_PROPERTIES,
            next: std::ptr::null_mut(),
            nargs: 0,
        };
        // SAFETY: Graph gueltig, Ausgabe in lokale Struktur.
        check(
            unsafe { (self.npu.ddi().props)(self.graph, &mut gp) },
            "GraphGetProperties",
        )?;
        for i in 0..gp.nargs {
            let arg = self.arg_props(i)?;
            let bytes = arg.len() * arg.precision.bytes();
            let mem = self.npu.alloc_host(bytes)?;
            self.slots.push(Slot { arg, mem, bytes });
            // SAFETY: `mem` ist Host-Speicher dieses Kontexts mit `bytes` Platz, lebt bis `Drop`.
            check(
                unsafe { (self.npu.ddi().set_arg)(self.graph, i, mem) },
                "SetArgumentValue",
            )?;
        }
        Ok(())
    }

    fn arg_props(&self, i: u32) -> NpuResult<Arg> {
        // SAFETY: Struktur nur aus Zahlen und Zeigern, alles null ist ein gueltiger Anfangswert.
        let mut ap: ffi::ArgProps = unsafe { std::mem::zeroed() };
        ap.stype = ffi::ST_GRAPH_ARGUMENT_PROPERTIES;
        // SAFETY: Graph gueltig, Ausgabe in lokale Struktur.
        check(
            unsafe { (self.npu.ddi().arg_props)(self.graph, i, &mut ap) },
            "GetArgumentProperties",
        )?;
        // SAFETY: Der Treiber schreibt einen nullterminierten Namen in das 256-Byte-Feld.
        let name = unsafe { CStr::from_ptr(ap.name.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        // Der Treiber fuellt auf 5 Dimensionen mit 1 auf (der Rang steht nicht in den Eigenschaften 1.0):
        // angehaengte Einsen weglassen, mindestens eine Dimension bleibt
        let mut dims: Vec<usize> = ap
            .dims
            .iter()
            .filter(|&&d| d > 0)
            .map(|&d| d as usize)
            .collect();
        while dims.len() > 1 && dims.last() == Some(&1) {
            dims.pop();
        }
        Ok(Arg {
            name,
            output: ap.kind == 1,
            dims,
            precision: Precision::from_ze(ap.net_prec)?,
        })
    }

    /// Befehlsliste anlegen, mit `f` fuellen, schliessen
    fn record(&self, f: impl FnOnce(&Self, Handle) -> NpuResult<()>) -> NpuResult<Handle> {
        let ld = ffi::ListDesc {
            stype: ffi::ST_COMMAND_LIST_DESC,
            next: std::ptr::null(),
            ordinal: 0,
            flags: 0,
        };
        let fns = &self.npu.fns;
        let mut l = std::ptr::null_mut();
        // SAFETY: gueltiger Kontext und Geraet, Ausgabe in lokale Variable.
        check(
            unsafe { (fns.list_create)(self.npu.ctx, self.npu.dev, &ld, &mut l) },
            "zeCommandListCreate",
        )?;
        // SAFETY: `l` ist eine eben angelegte, offene Liste.
        let res =
            f(self, l).and_then(|_| check(unsafe { (fns.list_close)(l) }, "zeCommandListClose"));
        if let Err(e) = res {
            // SAFETY: Liste gehoert uns und wird nirgends mehr genutzt.
            unsafe { (fns.list_destroy)(l) };
            return Err(e);
        }
        Ok(l)
    }

    fn submit(&self, l: Handle) -> NpuResult<()> {
        let fns = &self.npu.fns;
        let mut lists = [l];
        // SAFETY: geschlossene Liste dieses Kontexts; synchrone Warteschlange, warten ohne Grenze.
        unsafe {
            check(
                (fns.queue_exec)(self.npu.queue, 1, lists.as_mut_ptr(), std::ptr::null_mut()),
                "Execute",
            )?;
            check((fns.queue_sync)(self.npu.queue, u64::MAX), "Synchronize")
        }
    }

    fn initialize(&self) -> NpuResult<()> {
        let init = self.record(|n, l| {
            // SAFETY: Liste offen, Graph gueltig; keine Ereignisse.
            let r = unsafe {
                (n.npu.ddi().append_init)(l, n.graph, std::ptr::null_mut(), 0, std::ptr::null_mut())
            };
            check(r, "AppendGraphInitialize")
        })?;
        let res = self.submit(init);
        // SAFETY: Liste fertig ausgefuehrt (synchron), danach nicht mehr genutzt.
        unsafe { (self.npu.fns.list_destroy)(init) };
        res
    }

    /// Alle Argumente (Reihenfolge des Netzes)
    pub fn args(&self) -> impl Iterator<Item = &Arg> {
        self.slots.iter().map(|s| &s.arg)
    }

    /// Index des Ein- (`output == false`) oder Ausgangs (`true`) namens `name`, gezaehlt wie bei
    /// [`Net::input`] bzw. [`Net::output`]
    pub fn index(&self, output: bool, name: &str) -> Option<usize> {
        self.slots
            .iter()
            .filter(|s| s.arg.output == output)
            .position(|s| s.arg.name == name)
    }

    fn slot(&self, output: bool, i: usize) -> NpuResult<&Slot> {
        self.slots
            .iter()
            .filter(|s| s.arg.output == output)
            .nth(i)
            .ok_or_else(|| {
                NpuError(format!(
                    "{} {i} fehlt",
                    if output { "Ausgang" } else { "Eingang" }
                ))
            })
    }

    /// Eingang `i` (nur Eingaenge gezaehlt) als Bytes beschreiben
    pub fn input_bytes(&mut self, i: usize) -> NpuResult<&mut [u8]> {
        let s = self.slot(false, i)?;
        // SAFETY: Host-Speicher mit `bytes` Platz, gehoert diesem Netz; `&mut self` schliesst andere Zugriffe aus.
        Ok(unsafe { std::slice::from_raw_parts_mut(s.mem.cast::<u8>(), s.bytes) })
    }

    /// Eingang `i` aus f32-Werten fuellen (Format F32 verlangt, Laenge muss passen)
    pub fn input(&mut self, i: usize, data: &[f32]) -> NpuResult<()> {
        let s = self.slot(false, i)?;
        if s.arg.precision != Precision::F32 || s.arg.len() != data.len() {
            return Err(NpuError(format!(
                "Eingang {} erwartet {} × {:?}, bekommen {} × F32",
                s.arg.name,
                s.arg.len(),
                s.arg.precision,
                data.len()
            )));
        }
        let dst = self.input_bytes(i)?;
        for (d, v) in dst.chunks_exact_mut(4).zip(data) {
            d.copy_from_slice(&v.to_ne_bytes());
        }
        Ok(())
    }

    /// Einmal rechnen (blockiert bis zum Ende)
    pub fn run(&self) -> NpuResult<()> {
        self.submit(self.exec)
    }

    /// Ausgang `i` (nur Ausgaenge gezaehlt) als Bytes
    pub fn output_bytes(&self, i: usize) -> NpuResult<&[u8]> {
        let s = self.slot(true, i)?;
        // SAFETY: Host-Speicher mit `bytes` Platz; nach `run` (synchron) schreibt die NPU nicht mehr.
        Ok(unsafe { std::slice::from_raw_parts(s.mem.cast::<u8>(), s.bytes) })
    }

    /// Ausgang `i` als f32-Werte (Format F32 verlangt)
    pub fn output(&self, i: usize) -> NpuResult<Vec<f32>> {
        let s = self.slot(true, i)?;
        if s.arg.precision != Precision::F32 {
            return Err(NpuError(format!(
                "Ausgang {} ist {:?}",
                s.arg.name, s.arg.precision
            )));
        }
        let b = self.output_bytes(i)?;
        Ok(b.chunks_exact(4)
            .map(|c| f32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
            .collect())
    }
}

// SAFETY: Level-Zero-Objekte duerfen zwischen Faeden wechseln; ein `Net` wird ueber `&mut self` bzw. nach
// beendetem `run` (synchron) nur von einem Faden zugleich benutzt.
unsafe impl Send for Net {}

impl Drop for Net {
    fn drop(&mut self) {
        // SAFETY: Nach `run` ist nichts mehr in Arbeit (synchron); Liste, Graph und Speicher gehoeren uns.
        unsafe {
            if !self.exec.is_null() {
                (self.npu.fns.list_destroy)(self.exec);
            }
            (self.npu.ddi().destroy)(self.graph);
        }
        for s in &self.slots {
            self.npu.free_host(s.mem);
        }
    }
}
