//! Fertige Grafik-Operationen. Jede Funktion zeichnet Dispatches in einen [`Recorder`] auf;
//! abhaengige Schritte trennt der Aufrufer mit `rec.barrier()` (mehrstufige Operationen wie
//! Router oder Argmax setzen ihre inneren Barrieren selbst, aber keine am Ende).
//!
//! Alle Adressen sind Geraeteadressen (`Buffer::at`, `WRef::addr`), Aktivierungen f32,
//! Spalten (Token) hintereinander: Spalte c beginnt bei `x + c*x_stride*4`.
//!
//! Pipelines werden beim ersten Gebrauch gebaut und gemerkt (je Name, Spaltenzahl, Subgruppe).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use super::buffer::{Buffer, MemKind};
use super::cmd::{Push, Recorder};
use super::ctx::{Ctx, Dev, VkResult};
use super::pipeline::Kernel;
use super::verr;
use super::weights::WRef;
use crate::quant::GgmlType;

mod hc;
mod moe;
mod ops;
mod q8;

pub use hc::{HcDims, HcOp, QsaAddr, QsaDims, RowsPar};

/// Hoechste Spaltenzahl der Matvec-Kerne
pub const MAX_COLS: u32 = 16;

/// Elementweise Operationen (`eltwise`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum EltOp {
    Add = 0,
    Mul = 1,
    /// silu(a)·b
    SiluMul = 2,
    /// a·sigmoid(b)
    SigmoidGate = 3,
    Copy = 4,
    /// a·f
    Scale = 5,
    /// a + f·b
    Axpy = 6,
    Silu = 7,
    Sigmoid = 8,
}

type Key = (&'static str, u32, u32, Vec<u32>);

/// 8-Bit-quantisierte Aktivierungen (von `quantize_x`) fuer die Integer-Skalarprodukt-Kerne.
/// Ablage: q int8 [ncols][k], dann d f32 [ncols][k/32], dann s f32 [ncols][k/32] (s = d·Σq).
#[derive(Clone, Copy, Debug)]
pub struct QAct {
    pub q: u64,
    pub d: u64,
    pub s: u64,
    pub k: u32,
    pub ncols: u32,
}

impl QAct {
    /// Bytes fuer `ncols` Spalten der Laenge `k`
    pub fn bytes(k: u32, ncols: u32) -> u64 {
        k as u64 * ncols as u64 + 2 * (k as u64 / 32) * 4 * ncols as u64
    }
    /// Aufteilung eines Puffers ab Geraeteadresse `base`
    pub fn at(base: u64, k: u32, ncols: u32) -> QAct {
        let q = base;
        let d = q + k as u64 * ncols as u64;
        let s = d + (k as u64 / 32) * 4 * ncols as u64;
        QAct { q, d, s, k, ncols }
    }
    /// Spalten c0..c0+n als eigene Ansicht
    pub fn cols(&self, c0: u32, n: u32) -> QAct {
        let nb = (self.k / 32) as u64 * 4;
        QAct {
            q: self.q + c0 as u64 * self.k as u64,
            d: self.d + c0 as u64 * nb,
            s: self.s + c0 as u64 * nb,
            k: self.k,
            ncols: n,
        }
    }
}

pub struct Kernels {
    dev: Arc<Dev>,
    cache: RefCell<HashMap<Key, Rc<Kernel>>>,
    /// Subgruppengroesse der Matvec-/MoE-Kerne
    pub sg: u32,
    /// Subgruppen je Arbeitsgruppe
    pub nsg: u32,
    /// Zeilen je Subgruppe (Matvec), x wird fuer alle genutzt
    pub rows: u32,
    /// Spalten je f32-Matvec-Aufruf (0 = je Format gemessen; mehr → Aufteilung)
    pub maxc: u32,
    /// Spalten je Integer-Matvec-Aufruf
    pub maxcq: u32,
    /// Blockpaare je Schleifendurchlauf (Q8_0, bis 2 Spalten)
    pub unroll: u32,
    /// Ziel-Anzahl Subgruppen je Matvec; kleinere Matrizen teilen K auf (0 = aus)
    pub ks_target: u32,
    /// Threads je Arbeitsgruppe der Hilfskerne
    pub local: u32,
    /// Zeilen je Lane-Gruppe der Einheiten-Kerne (0 = je Spaltenzahl gemessen; `ULTAR_RX`)
    pub xrows: u32,
    /// Alten Integer-Kern (mvq, Lane je 4 Werte) statt Einheiten-Kern nehmen (`ULTAR_MVQ_OLD`, nur Vergleich)
    pub old_mvq: bool,
    /// Eintragstabellen von `matvec_multi` (muessen leben, solange Aufzeichnungen sie nutzen)
    tables: RefCell<Vec<Buffer>>,
}

/// Eintrag fuer [`Kernels::matvec_multi`]: Matrix `w` (Zeilen 0..m), Ziel y (Spalte c bei y + c·y_stride·4)
#[derive(Clone, Copy, Debug)]
pub struct MvItem {
    pub w: WRef,
    pub m: u64,
    pub y: u64,
    pub y_stride: u32,
    pub accumulate: bool,
}

impl MvItem {
    /// Ganze Matrix, y dicht (Abstand = Zeilenzahl), y = W·x
    pub fn new(w: &WRef, y: u64) -> MvItem {
        MvItem {
            w: *w,
            m: w.rows(),
            y,
            y_stride: w.rows() as u32,
            accumulate: false,
        }
    }
}

fn env_u32(k: &str) -> Option<u32> {
    std::env::var(k).ok().and_then(|s| s.parse().ok())
}

/// Kernname des Formats (Matvec-Familie)
fn ty_name(ty: GgmlType) -> Option<&'static str> {
    Some(match ty {
        GgmlType::Q8_0 => "q8_0",
        GgmlType::Q4K => "q4_k",
        GgmlType::Q5K => "q5_k",
        GgmlType::Q6K => "q6_k",
        GgmlType::F32 => "f32",
        GgmlType::BF16 => "bf16",
        _ => return None,
    })
}

/// Pruefung der Eingangslaenge je Format
fn check_k(ty: GgmlType, k: u64) -> VkResult<()> {
    let m = match ty {
        GgmlType::Q8_0 => 64,
        GgmlType::Q4K | GgmlType::Q5K | GgmlType::Q6K => 256,
        _ => 4,
    };
    if !k.is_multiple_of(m) {
        return verr(format!("{ty:?}: K={k} kein Vielfaches von {m}"));
    }
    Ok(())
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

impl Kernels {
    /// Einstellungen ueber Umgebung: `ULTAR_SG` (Subgruppe 16 oder 32, Standard 16),
    /// `ULTAR_NSG` (Subgruppen je Gruppe, 4), `ULTAR_R` (Zeilen je Subgruppe, 2)
    pub fn new(ctx: &Ctx) -> VkResult<Kernels> {
        let i = ctx.info();
        let sg = env_u32("ULTAR_SG")
            .unwrap_or(16)
            .clamp(i.subgroup_min.max(16), i.subgroup_max.min(32));
        let nsg = env_u32("ULTAR_NSG").unwrap_or(4).clamp(1, 32);
        let rows = env_u32("ULTAR_R").unwrap_or(2).clamp(1, 8);
        let maxc = env_u32("ULTAR_MAXC").unwrap_or(0).min(MAX_COLS);
        let maxcq = env_u32("ULTAR_MAXCQ").unwrap_or(8).clamp(1, MAX_COLS);
        let unroll = env_u32("ULTAR_U").unwrap_or(1).clamp(1, 8);
        // K-Aufteilung brachte gemessen keinen Gewinn (siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil B)) → standardmaessig aus
        let ks_target = env_u32("ULTAR_KST").unwrap_or(0);
        let xrows = env_u32("ULTAR_RX").unwrap_or(0).min(8);
        let old_mvq = std::env::var("ULTAR_MVQ_OLD").is_ok();
        Ok(Kernels {
            dev: ctx.dev.clone(),
            cache: RefCell::new(HashMap::new()),
            sg,
            nsg,
            rows,
            maxc,
            maxcq,
            unroll,
            ks_target,
            local: 256,
            xrows,
            old_mvq,
            tables: RefCell::new(Vec::new()),
        })
    }

    fn get(
        &self,
        name: &'static str,
        local: u32,
        sg: u32,
        spec: &[u32],
        push: u32,
    ) -> VkResult<Rc<Kernel>> {
        let key: Key = (name, local, sg, spec.to_vec());
        if let Some(k) = self.cache.borrow().get(&key) {
            return Ok(k.clone());
        }
        let k = Rc::new(super::kernel(&self.dev, name, local, sg, spec, push)?);
        self.cache.borrow_mut().insert(key, k.clone());
        Ok(k)
    }

    fn name(prefix: &str, ty: GgmlType) -> VkResult<&'static str> {
        let Some(t) = ty_name(ty) else {
            return verr(format!("{prefix}: Format {ty:?} fehlt"));
        };
        // kleine feste Menge an Namen → einmalig ablegen
        thread_local!(static NAMES: RefCell<HashMap<String, &'static str>> = RefCell::new(HashMap::new()));
        let full = format!("{prefix}_{t}");
        Ok(NAMES.with(|n| {
            *n.borrow_mut()
                .entry(full.clone())
                .or_insert_with(|| leak(full))
        }))
    }

    /// Wie `name`, aber Q6_K mit K % 512 == 0 nimmt die Fassung mit 32-Bit-Vektorladezugriffen (`*_q6_kx`)
    fn name_k(prefix: &str, ty: GgmlType, k: u64) -> VkResult<&'static str> {
        if ty == GgmlType::Q6K && k.is_multiple_of(512) && std::env::var("ULTAR_Q6_OLD").is_err() {
            thread_local!(static NAMES: RefCell<HashMap<String, &'static str>> = RefCell::new(HashMap::new()));
            let full = format!("{prefix}_q6_kx");
            return Ok(NAMES.with(|n| {
                *n.borrow_mut()
                    .entry(full.clone())
                    .or_insert_with(|| leak(full))
            }));
        }
        Self::name(prefix, ty)
    }

    /// Raster fuer `groups` Arbeitsgruppen (x ≤ 65535, Rest in y); Kerne pruefen die Grenze selbst
    pub fn grid(&self, groups: u64) -> [u32; 3] {
        let mx = self.dev.info.max_wg_count[0].min(65535) as u64;
        if groups <= mx {
            [groups.max(1) as u32, 1, 1]
        } else {
            [mx as u32, groups.div_ceil(mx) as u32, 1]
        }
    }

    /// y[c] = W · x[c] fuer alle Zeilen von `w` (ne1·ne2), x/y dicht (Abstand K bzw. Zeilenzahl).
    pub fn matvec(&self, rec: &mut Recorder, w: &WRef, x: u64, y: u64, ncols: u32) -> VkResult<()> {
        self.matvec_ex(
            rec,
            w,
            w.rows(),
            x,
            w.ne[0] as u32,
            y,
            w.rows() as u32,
            ncols,
            false,
        )
    }

    /// Matvec mit Zeilenzahl `m`, Spaltenabstaenden und optional `y +=` (`accumulate`).
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_ex(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        x: u64,
        x_stride: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        if ncols == 0 {
            return verr("ncols = 0");
        }
        check_k(w.ty, w.ne[0])?;
        // Viele Spalten: in Gruppen zu hoechstens `max_cols` aufteilen (gemessen schneller als ein
        // Kern mit 16 Spalten, der an Registern scheitert)
        let mc = self.max_cols(w.ty);
        if ncols > mc {
            let mut c0 = 0;
            while c0 < ncols {
                let n = mc.min(ncols - c0);
                let xo = x + c0 as u64 * x_stride as u64 * 4;
                let yo = y + c0 as u64 * y_stride as u64 * 4;
                self.matvec_ex(rec, w, m, xo, x_stride, yo, y_stride, n, accumulate)?;
                c0 += n;
            }
            return Ok(());
        }
        let r = self.rows_for(w.ty, ncols);
        let u = if ncols <= 2 { self.unroll } else { 1 };
        let ks = self.k_split(m, r);
        let nsg = self.nsg.max(ks);
        let k = self.get(
            Self::name_k("mv", w.ty, w.ne[0])?,
            self.sg * nsg,
            self.sg,
            &[ncols, r, u, ks],
            48,
        )?;
        let rows_per_wg = (nsg / ks * r) as u64;
        let p = Push::new()
            .u64(w.addr)
            .u64(x)
            .u64(y)
            .u32(w.ne[0] as u32)
            .u32(m as u32)
            .u32(w.row_bytes as u32)
            .u32(x_stride)
            .u32(y_stride)
            .u32(accumulate as u32);
        rec.dispatch(&k, self.grid(m.div_ceil(rows_per_wg)), &p);
        Ok(())
    }

    /// K-Aufteilung fuer kleine Matrizen (m Zeilen, r je Subgruppe): Ziel ≥ ks_target Subgruppen
    fn k_split(&self, m: u64, r: u32) -> u32 {
        let groups = m.div_ceil(r as u64);
        if self.ks_target == 0 {
            1
        } else {
            (self.ks_target as u64 / groups.max(1))
                .clamp(1, 16)
                .next_power_of_two()
                .min(16) as u32
        }
    }

    /// Hoechste Spaltenzahl je f32-Kernaufruf (gemessen: Q8_0 8, sonst 4; `ULTAR_MAXC` erzwingt einen Wert)
    pub fn max_cols(&self, ty: GgmlType) -> u32 {
        match (self.maxc, ty) {
            (0, GgmlType::Q8_0) => 8,
            (0, _) => 4,
            (m, _) => m,
        }
    }

    /// Ist der Integer-Skalarprodukt-Weg fuer dieses Format vorhanden?
    pub fn has_q(&self, ty: GgmlType) -> bool {
        self.dev.info.dot8
            && matches!(
                ty,
                GgmlType::Q8_0 | GgmlType::Q4K | GgmlType::Q5K | GgmlType::Q6K
            )
    }

    /// Passt K zum Einheiten-Kern (64 Werte je Lane und Schritt)? K % 64 == 0; Q6_K braucht eine gerade
    /// Blockzahl je Zeile (K % 512 == 0, wegen der 2-Byte-Ausrichtung der Bloecke).
    pub fn x_fits(&self, ty: GgmlType, k: u64) -> bool {
        k.is_multiple_of(64) && k > 0 && !(ty == GgmlType::Q6K && !k.is_multiple_of(512))
    }

    /// Lanes je Zeile in den Einheiten-Kernen: Subgruppe, oder fuer kleines K die naechste Zweierpotenz ≥ K/64
    fn lanes_per_row(&self, k: u64) -> u64 {
        let u = k / 64;
        let sg = self.sg as u64;
        if u >= sg {
            sg
        } else {
            u.next_power_of_two()
        }
    }

    /// Zeilen je Lane-Gruppe im Einheiten-Kern (gemessen, siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil D)); `ULTAR_RX` erzwingt
    pub fn x_rows(&self, ty: GgmlType, ncols: u32) -> u32 {
        if self.xrows > 0 {
            return self.xrows;
        }
        // gemessen (`docs/archiv/integration/ultar-infer.md` (Prüfung, Teil D)): R ≥ 2 kostet Register (Q5_K N=4: 52 % statt 79 %), R = 4 laeuft ueber
        let _ = (ty, ncols);
        1
    }

    /// Einheiten-Kern: alle `qa.ncols` (≤ MAX_COLS) Spalten mit einmaligem Gewichtslesen
    #[allow(clippy::too_many_arguments)]
    fn matvec_x(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        qa: &QAct,
        y: u64,
        y_stride: u32,
        accumulate: bool,
        gate: Option<u64>,
    ) -> VkResult<()> {
        let n = qa.ncols;
        let r = self.x_rows(w.ty, n);
        let k = self.get(
            Self::name("mvx", w.ty)?,
            self.sg * self.nsg,
            self.sg,
            &[n, r, 1, 1, w.ne[0] as u32],
            68,
        )?;
        let lpr = self.lanes_per_row(w.ne[0]);
        let rows_per_wg = self.nsg as u64 * (self.sg as u64 / lpr) * r as u64;
        let p = Push::new()
            .u64(w.addr)
            .u64(qa.q)
            .u64(qa.d)
            .u64(qa.s)
            .u64(y)
            .u64(gate.unwrap_or(0))
            .u32(w.ne[0] as u32)
            .u32(m as u32)
            .u32(w.row_bytes as u32)
            .u32(y_stride)
            .u32(accumulate as u32 | (gate.is_some() as u32) << 1);
        rec.dispatch(&k, self.grid(m.div_ceil(rows_per_wg)), &p);
        Ok(())
    }
}
