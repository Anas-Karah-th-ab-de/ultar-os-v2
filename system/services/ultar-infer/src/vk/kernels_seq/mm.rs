//! Kerne für breite Prompt-Blöcke (OFFEN-PLAN 5.1g d): Matrix × viele Spalten (`mm_*`), Experten nach Gruppen.
//!
//! Alle Kerne rechnen wie die Kerne je Spalte mit f32-Aktivierungen und den Gewichten der Datei; anders ist nur,
//! wie oft ein Gewicht gelesen und gewandelt wird: einmal für acht Spalten (dicht) bzw. einmal für alle Spalten,
//! die denselben Experten wählen. Barrieren setzt der Aufrufer.

use super::super::cmd::{Push, Recorder};
use super::super::ctx::VkResult;
use super::super::verr;
use super::SeqKernels;
use crate::quant::GgmlType;
use crate::vk::WRef;

/// Spalten je Einheit der dichten Matrizen; breite Blöcke haben ein Vielfaches davon
pub const MM_COLS: u32 = 8;
/// Höchstens so viele Paare (Spalte, Expertenplatz) je Block (`shaders/mm_tab.glsl`)
pub const MM_PAIRS: u32 = 2048;
/// So viele Stellen brauchen die Puffer je Paar höchstens: je Experte bleiben bis zu drei leer
pub const MM_SPOTS: u32 = MM_PAIRS + 3 * 256;
/// Subgruppen je Arbeitsgruppe
const NSG: u32 = 4;

/// Quelle von [`SeqKernels::mm_pack`]: `a`, oder silu(a)·b mit `b`; Abstand der Zeilen in Floats
#[derive(Clone, Copy)]
pub struct MmSrc {
    pub a: u64,
    pub b: Option<u64>,
    pub stride: u32,
}

/// Worauf sich die Zeilen von [`SeqKernels::mm_pack`] beziehen
#[derive(Clone, Copy)]
pub enum MmRows {
    /// Spalten des Blocks, Einheiten zu [`MM_COLS`]
    Cols(u32),
    /// Paare der Tabelle (Adresse, Paare, Paare je Spalte), Quelle je Spalte
    PairsOfCols(u64, u32, u32),
    /// Paare der Tabelle (Adresse, Paare), Quelle schon nach Stellen geordnet
    Pairs(u64, u32),
}

/// Adressen von [`SeqKernels::mm_combine`]
#[derive(Clone, Copy)]
pub struct MmSum {
    /// down der Experten je Stelle
    pub d: u64,
    pub tab: u64,
    pub wts: u64,
    /// down des geteilten Experten und sein Gewicht je Spalte
    pub sy: u64,
    pub sw: u64,
    pub x: u64,
}

impl SeqKernels {
    /// Bytes der Tabelle von [`Self::mm_group`]
    pub fn mm_tab_bytes() -> u64 {
        (1 + 2 * (MM_PAIRS / MM_COLS + 256) + 2 * MM_PAIRS) as u64 * 4
    }

    fn mm_name(w: &WRef) -> Option<&'static str> {
        let k = w.ne[0];
        Some(match w.ty {
            GgmlType::Q8_0 if k.is_multiple_of(64) => "mm_q8_0",
            GgmlType::Q4K if k.is_multiple_of(256) => "mm_q4_k",
            GgmlType::Q5K if k.is_multiple_of(256) => "mm_q5_k",
            GgmlType::Q6K if k.is_multiple_of(512) => "mm_q6_k",
            _ => return None,
        })
    }

    /// Gibt es für diese Matrix einen Kern `mm_*`?
    pub fn has_mm(w: &WRef) -> bool {
        Self::mm_name(w).is_some()
    }

    /// `units`: (Adresse der Einheiten, höchstens so viele), Adresse 0 = dicht
    fn mm_dispatch(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        units: (u64, u32),
        xp: u64,
        (y, y_stride): (u64, u32),
        accumulate: bool,
    ) -> VkResult<()> {
        let Some(name) = Self::mm_name(w) else {
            return verr(format!(
                "mm: {:?} K={} nicht unterstützt",
                w.ty, w.ne[0]
            ));
        };
        let spec = [(units.0 == 0) as u32, w.ne[0] as u32];
        let k = self.get(name, 16 * NSG, 16, &spec, 56)?;
        let m = w.ne[1] as u32;
        let p = Push::new()
            .u64(w.addr)
            .u64(w.expert_stride())
            .u64(xp)
            .u64(units.0)
            .u64(y)
            .u32(m)
            .u32(w.row_bytes as u32)
            .u32(y_stride)
            .u32(accumulate as u32);
        rec.dispatch(&k, [units.1, m.div_ceil(16 * NSG), 1], &p);
        Ok(())
    }

    /// y[c] (+)= W·x[c] für `ncols` Spalten; `xp` = x aus [`Self::mm_pack`]. Gerechnet werden Einheiten zu
    /// [`MM_COLS`]: ist `ncols` kein Vielfaches davon, muss y Platz für die übrigen Spalten der letzten haben, und
    /// was dort steht, ist danach ohne Bedeutung.
    pub fn mm_dense(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        xp: u64,
        y: (u64, u32),
        ncols: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        let units = ncols.div_ceil(MM_COLS);
        self.mm_dispatch(rec, w, (0, units), xp, y, accumulate)
    }

    /// d[p] = W_e·x[p] für alle Stellen p der Tabelle, e = Experte der Stelle; `xp` nach Stellen gepackt
    pub fn mm_experts(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        (tab, pairs): (u64, u32),
        xp: u64,
        d: u64,
    ) -> VkResult<()> {
        // je Experte höchstens eine Einheit, die nicht voll ist
        let most = pairs.min(w.ne[2] as u32 + pairs / MM_COLS);
        self.mm_dispatch(rec, w, (tab, most), xp, (d, w.ne[1] as u32), false)
    }

    /// Paare (Spalte, Platz) nach Experten ordnen: ids u32 [Paar] → Tabelle
    pub fn mm_group(
        &self,
        rec: &mut Recorder,
        ids: u64,
        tab: u64,
        ncols: u32,
        slots: u32,
    ) -> VkResult<()> {
        if ncols * slots > MM_PAIRS {
            return verr(format!(
                "mm_group: {ncols}·{slots} Paare, höchstens {MM_PAIRS}"
            ));
        }
        let k = self.get("mm_group", 256, 0, &[], 20)?;
        let p = Push::new().u64(ids).u64(tab).u32(ncols * slots);
        rec.dispatch(&k, [1, 1, 1], &p);
        Ok(())
    }

    /// Zeilen der Länge `k` so ablegen, wie `mm_dense` und `mm_experts` sie lesen
    pub fn mm_pack(
        &self,
        rec: &mut Recorder,
        src: MmSrc,
        rows: MmRows,
        k: u32,
        dst: u64,
    ) -> VkResult<()> {
        let (tab, n, slots, sorted) = match rows {
            MmRows::Cols(n) => (0, n, 1, 0),
            MmRows::PairsOfCols(t, n, slots) => (t, n, slots, 0),
            MmRows::Pairs(t, n) => (t, n, 1, 2),
        };
        let kern = self.get("mm_pack", 256, 0, &[], 48)?;
        let p = Push::new()
            .u64(src.a)
            .u64(src.b.unwrap_or(0))
            .u64(dst)
            .u64(tab)
            .u32(k)
            .u32(src.stride)
            .u32(slots)
            .u32(src.b.is_some() as u32 | sorted);
        rec.dispatch(&kern, [k.div_ceil(256), n, 1], &p);
        Ok(())
    }

    /// x[c] += Σ_s wts[c][s]·d[Stelle(c, s)] + sw[c]·sy[c] über `m` Zeilen
    pub fn mm_combine(
        &self,
        rec: &mut Recorder,
        a: &MmSum,
        m: u32,
        ncols: u32,
        slots: u32,
    ) -> VkResult<()> {
        let k = self.get("mm_combine", 256, 0, &[], 56)?;
        let p = Push::new()
            .u64(a.d)
            .u64(a.tab)
            .u64(a.wts)
            .u64(a.sy)
            .u64(a.sw)
            .u64(a.x)
            .u32(m)
            .u32(slots);
        rec.dispatch(&k, [m.div_ceil(256), ncols, 1], &p);
        Ok(())
    }
}
