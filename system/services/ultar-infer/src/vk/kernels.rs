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
    if k % m != 0 {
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
        // K-Aufteilung brachte gemessen keinen Gewinn (siehe `docs/integration/ultar-infer.md` (Prüfung, Teil B)) → standardmaessig aus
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
        if ty == GgmlType::Q6K && k % 512 == 0 && std::env::var("ULTAR_Q6_OLD").is_err() {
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
        // K-Aufteilung fuer kleine Matrizen: Ziel ≥ ks_target Subgruppen
        let groups = m.div_ceil(r as u64);
        let ks = if self.ks_target == 0 {
            1
        } else {
            (self.ks_target as u64 / groups.max(1))
                .clamp(1, 16)
                .next_power_of_two()
                .min(16) as u32
        };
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
        k % 64 == 0 && k > 0 && !(ty == GgmlType::Q6K && k % 512 != 0)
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

    /// Zeilen je Lane-Gruppe im Einheiten-Kern (gemessen, siehe `docs/integration/ultar-infer.md` (Prüfung, Teil D)); `ULTAR_RX` erzwingt
    pub fn x_rows(&self, ty: GgmlType, ncols: u32) -> u32 {
        if self.xrows > 0 {
            return self.xrows;
        }
        // gemessen (`docs/integration/ultar-infer.md` (Prüfung, Teil D)): R ≥ 2 kostet Register (Q5_K N=4: 52 % statt 79 %), R = 4 laeuft ueber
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

    /// Aktivierungen x (f32 [ncols][k], Abstand x_stride) → 8 Bit je 32er-Block nach `base` (`QAct::bytes` Bytes).
    #[allow(clippy::too_many_arguments)]
    pub fn quantize_x(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        k: u32,
        ncols: u32,
        base: u64,
    ) -> VkResult<QAct> {
        if k % 64 != 0 {
            return verr(format!("quantize_x: K={k} kein Vielfaches von 64"));
        }
        self.quant_x_impl(rec, x, x_stride, 0, 0, 0, k, ncols, base)
    }

    /// Wie `quantize_x`, aber vorher elementweise mit b (b[c][i] bei b + (c·b_stride + i)·4):
    /// `EltOp::Mul` x·b, `EltOp::SiluMul` silu(x)·b, `EltOp::SigmoidGate` x·sigmoid(b). Spart den
    /// eltwise-Dispatch und eine Barriere (z. B. DeltaNet-Ausgang · SiLU(z) vor ssm_out).
    #[allow(clippy::too_many_arguments)]
    pub fn quantize_x_op(
        &self,
        rec: &mut Recorder,
        op: EltOp,
        x: u64,
        x_stride: u32,
        b: u64,
        b_stride: u32,
        k: u32,
        ncols: u32,
        base: u64,
    ) -> VkResult<QAct> {
        let o = match op {
            EltOp::Mul => 1,
            EltOp::SiluMul => 2,
            EltOp::SigmoidGate => 3,
            _ => return verr(format!("quantize_x_op: {op:?} nicht unterstuetzt")),
        };
        self.quant_x_impl(rec, x, x_stride, b, b_stride, o, k, ncols, base)
    }

    #[allow(clippy::too_many_arguments)]
    fn quant_x_impl(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        b: u64,
        b_stride: u32,
        op: u32,
        k: u32,
        ncols: u32,
        base: u64,
    ) -> VkResult<QAct> {
        if k % 64 != 0 {
            return verr(format!("quantize_x: K={k} kein Vielfaches von 64"));
        }
        let qa = QAct::at(base, k, ncols);
        let kern = self.get("quant_x", self.local, 0, &[], 60)?;
        let p = Push::new()
            .u64(x)
            .u64(qa.q)
            .u64(qa.d)
            .u64(qa.s)
            .u64(b)
            .u32(k)
            .u32(ncols)
            .u32(x_stride)
            .u32(b_stride)
            .u32(op);
        let n = (k / 32) as u64 * ncols as u64;
        rec.dispatch(&kern, self.grid(n.div_ceil(self.local as u64)), &p);
        Ok(qa)
    }

    /// RMSNorm je Zeile (rows = Spalten à n Werten, n % 64 == 0) und gleich 8-Bit-Quantisierung nach `base`
    /// (QAct mit K = n) in einem Dispatch. `y` = f32-Ausgabe (None: nur QAct). Gewicht wie `rmsnorm`.
    #[allow(clippy::too_many_arguments)]
    pub fn rmsnorm_q(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        w: Option<(u64, u32)>,
        y: Option<(u64, u32)>,
        n: u32,
        rows: u32,
        eps: f32,
        base: u64,
    ) -> VkResult<QAct> {
        if n % 64 != 0 {
            return verr(format!("rmsnorm_q: n={n} kein Vielfaches von 64"));
        }
        let qa = QAct::at(base, n, rows);
        let kern = self.get("rmsnorm_q", 256, self.sg, &[], 76)?;
        let (wa, wn) = w.unwrap_or((0, 1));
        let (ya, ys) = y.unwrap_or((0, 0));
        let flags = (w.is_some() as u32) | ((y.is_some() as u32) << 2);
        let p = Push::new()
            .u64(x)
            .u64(wa)
            .u64(ya)
            .u64(qa.q)
            .u64(qa.d)
            .u64(qa.s)
            .u32(n)
            .u32(x_stride)
            .u32(ys)
            .u32(wn)
            .u32(flags)
            .f32(eps);
        rec.dispatch(&kern, self.grid(rows as u64), &p);
        Ok(qa)
    }

    /// y[c] += sigmoid(gate[c]) · (W · x[c]) mit 8-Bit-x (z. B. geteilter Experte down + Gate + Residuum
    /// in einem Dispatch). `gate` = f32 [ncols] im Geraetespeicher.
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_q_gated(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        qa: &QAct,
        y: u64,
        y_stride: u32,
        gate: u64,
    ) -> VkResult<()> {
        if !self.has_q(w.ty) || !self.x_fits(w.ty, w.ne[0]) || qa.k as u64 != w.ne[0] {
            return verr(format!(
                "matvec_q_gated: {:?} K={} nicht unterstuetzt",
                w.ty, w.ne[0]
            ));
        }
        let mut c0 = 0;
        while c0 < qa.ncols {
            let n = self.maxcq.min(qa.ncols - c0);
            self.matvec_x(
                rec,
                w,
                m,
                &qa.cols(c0, n),
                y + c0 as u64 * y_stride as u64 * 4,
                y_stride,
                true,
                Some(gate + c0 as u64 * 4),
            )?;
            c0 += n;
        }
        Ok(())
    }

    /// Matvec mit 8-Bit-Aktivierungen (Integer-Skalarprodukt): y[c] (+)= W · x[c] fuer c < qa.ncols.
    /// Genauigkeit: Aktivierungen auf 8 Bit gerundet (siehe `docs/integration/ultar-infer.md` (Prüfung, Teil B)), schneller bei vielen Spalten.
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_q(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        qa: &QAct,
        y: u64,
        y_stride: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        if !self.has_q(w.ty) {
            return verr(format!("matvec_q: {:?} nicht unterstuetzt", w.ty));
        }
        if qa.k as u64 != w.ne[0] {
            return verr("matvec_q: K passt nicht");
        }
        check_k(w.ty, w.ne[0])?;
        let mc = self.maxcq;
        let use_x = !self.old_mvq && self.x_fits(w.ty, w.ne[0]);
        if !use_x && w.ty == GgmlType::Q6K {
            return verr(format!(
                "matvec_q: Q6_K mit K={} nicht unterstuetzt",
                w.ne[0]
            ));
        }
        let mut c0 = 0;
        while c0 < qa.ncols {
            let n = mc.min(qa.ncols - c0);
            let part = qa.cols(c0, n);
            if use_x {
                self.matvec_x(
                    rec,
                    w,
                    m,
                    &part,
                    y + c0 as u64 * y_stride as u64 * 4,
                    y_stride,
                    accumulate,
                    None,
                )?;
                c0 += n;
                continue;
            }
            let r = if n >= 8 { 1 } else { self.rows };
            let k = self.get(
                Self::name("mvq", w.ty)?,
                self.sg * self.nsg,
                self.sg,
                &[n, r],
                64,
            )?;
            let p = Push::new()
                .u64(w.addr)
                .u64(part.q)
                .u64(part.d)
                .u64(part.s)
                .u64(y + c0 as u64 * y_stride as u64 * 4)
                .u32(w.ne[0] as u32)
                .u32(m as u32)
                .u32(w.row_bytes as u32)
                .u32(y_stride)
                .u32(accumulate as u32);
            rec.dispatch(&k, self.grid(m.div_ceil((self.nsg * r) as u64)), &p);
            c0 += n;
        }
        Ok(())
    }

    /// Mehrere Matrizen mit demselben 8-Bit-x in EINEM Dispatch: y_i[c] (+)= W_i · x[c] fuer alle Eintraege.
    /// Formate Q8_0, Q4_K, Q5_K, Q6_K und F32 (F32-Gewichte × 8-Bit-x, fuer kleine Matrizen wie ssm_alpha/beta),
    /// gemischt erlaubt; alle mit K = qa.k; hoechstens 8 Eintraege und 8 Spalten je Aufruf (mehr → aufgeteilt).
    /// Die Eintragstabelle liegt in einem kleinen Geraetepuffer, den `Kernels` haelt (Aufzeichnung bleibt gueltig,
    /// solange `Kernels` lebt). Spart je weiterer Matrix einen Dispatch (Anlauf/Auslauf, siehe `docs/integration/ultar-infer.md` (Prüfung, Teil D)).
    pub fn matvec_multi(&self, rec: &mut Recorder, items: &[MvItem], qa: &QAct) -> VkResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        if items.len() > 8 {
            for ch in items.chunks(8) {
                self.matvec_multi(rec, ch, qa)?;
            }
            return Ok(());
        }
        if qa.ncols > 8 {
            let mut c0 = 0;
            while c0 < qa.ncols {
                let n = 8.min(qa.ncols - c0);
                let part: Vec<MvItem> = items
                    .iter()
                    .map(|it| MvItem {
                        y: it.y + c0 as u64 * it.y_stride as u64 * 4,
                        ..*it
                    })
                    .collect();
                self.matvec_multi(rec, &part, &qa.cols(c0, n))?;
                c0 += n;
            }
            return Ok(());
        }
        let k = qa.k as u64;
        let lpr = self.lanes_per_row(k);
        let rows_per_wg = self.nsg as u64 * (self.sg as u64 / lpr);
        let mut tab: Vec<u32> = Vec::with_capacity(items.len() * 12);
        let mut wg0 = 0u64;
        for it in items {
            let ty = match it.w.ty {
                GgmlType::Q8_0 => 0u32,
                GgmlType::Q4K => 1,
                GgmlType::Q5K => 2,
                GgmlType::Q6K => 3,
                GgmlType::F32 => 4,
                t => return verr(format!("matvec_multi: Format {t:?} nicht unterstuetzt")),
            };
            if it.w.ne[0] != k || !self.x_fits(it.w.ty, k) || (ty < 4 && !self.has_q(it.w.ty)) {
                return verr(format!(
                    "matvec_multi: K={} passt nicht (x: {k})",
                    it.w.ne[0]
                ));
            }
            tab.extend([
                it.w.addr as u32,
                (it.w.addr >> 32) as u32,
                it.y as u32,
                (it.y >> 32) as u32,
            ]);
            tab.extend([
                it.m as u32,
                it.w.row_bytes as u32,
                ty,
                it.y_stride,
                it.accumulate as u32,
                wg0 as u32,
                0,
                0,
            ]);
            wg0 += it.m.div_ceil(rows_per_wg);
        }
        let tb = Buffer::new(&self.dev, (tab.len() * 4) as u64, MemKind::Device)?;
        tb.write(0, &tab)?;
        let kern = self.get(
            "mvm",
            self.sg * self.nsg,
            self.sg,
            &[qa.ncols, 1, 1, 1, qa.k],
            36,
        )?;
        let p = Push::new()
            .u64(tb.addr)
            .u64(qa.q)
            .u64(qa.d)
            .u64(qa.s)
            .u32(items.len() as u32);
        rec.dispatch(&kern, self.grid(wg0), &p);
        self.tables.borrow_mut().push(tb);
        Ok(())
    }

    /// Zeilen je Subgruppe (gemessen: Q8_0 profitiert bis N=4 von R=2, K-Quants nur bei N=1;
    /// bei vielen Spalten R=1 wegen Registern). `ULTAR_R` setzt den Wert fuer die guenstigen Faelle.
    pub fn rows_for(&self, ty: GgmlType, ncols: u32) -> u32 {
        let kq = matches!(ty, GgmlType::Q4K | GgmlType::Q5K | GgmlType::Q6K);
        if ncols >= 8 || (kq && ncols > 1) {
            1
        } else {
            self.rows
        }
    }

    /// MoE gate+up mit SiLU·Mul: h[c][s][0..M] fuer die Experten `ids[c][s]` (u32, n_used je Spalte).
    #[allow(clippy::too_many_arguments)]
    pub fn moe_gate_up(
        &self,
        rec: &mut Recorder,
        gate: &WRef,
        up: &WRef,
        x: u64,
        x_stride: u32,
        ids: u64,
        n_used: u32,
        h: u64,
        ncols: u32,
    ) -> VkResult<()> {
        if gate.ty != up.ty || gate.ne != up.ne {
            return verr("gate/up unterschiedlich");
        }
        check_k(gate.ty, gate.ne[0])?;
        let k = self.get(
            Self::name_k("moe_gate_up", gate.ty, gate.ne[0])?,
            self.sg * self.nsg,
            self.sg,
            &[1, 2],
            72,
        )?;
        let m = gate.ne[1];
        let p = Push::new()
            .u64(gate.addr)
            .u64(up.addr)
            .u64(x)
            .u64(ids)
            .u64(h)
            .u64(gate.expert_stride())
            .u32(gate.ne[0] as u32)
            .u32(m as u32)
            .u32(gate.row_bytes as u32)
            .u32(n_used)
            .u32(x_stride);
        rec.dispatch(&k, [m.div_ceil(self.nsg as u64) as u32, n_used, ncols], &p);
        Ok(())
    }

    /// MoE down mit gewichteter Summe: y[c] (+)= Σ_s wts[c][s] · down_{ids[c][s]} · h[c][s]
    #[allow(clippy::too_many_arguments)]
    pub fn moe_down(
        &self,
        rec: &mut Recorder,
        down: &WRef,
        h: u64,
        ids: u64,
        wts: u64,
        n_used: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        check_k(down.ty, down.ne[0])?;
        let k = self.get(
            Self::name_k("moe_down", down.ty, down.ne[0])?,
            self.sg * self.nsg,
            self.sg,
            &[1, 1],
            72,
        )?;
        let m = down.ne[1];
        let p = Push::new()
            .u64(down.addr)
            .u64(h)
            .u64(ids)
            .u64(wts)
            .u64(y)
            .u64(down.expert_stride())
            .u32(down.ne[0] as u32)
            .u32(m as u32)
            .u32(down.row_bytes as u32)
            .u32(n_used)
            .u32(y_stride)
            .u32(accumulate as u32);
        rec.dispatch(&k, [m.div_ceil(self.nsg as u64) as u32, 1, ncols], &p);
        Ok(())
    }

    /// Hoechste Spaltenzahl je MoE-Aufruf mit 8-Bit-x (Paare c·n_used ≤ 64 fuer die Ballot-Masken)
    fn moe_cols(n_used: u32) -> u32 {
        (64 / n_used.max(1)).clamp(1, 8)
    }

    /// MoE gate+up mit 8-Bit-x (`qa` von `quantize_x` auf x, K = gate.ne[0]), SiLU·Mul verschmolzen:
    /// h[c][s][0..M] fuer die Experten `ids[c][s]`. Waehlen mehrere Spalten denselben Experten, wird er
    /// nur einmal gelesen. Ergebnis h (f32) wie `moe_gate_up`; fuer `moe_down_q` danach `quantize_x(h, M, M, ncols·n_used)`.
    #[allow(clippy::too_many_arguments)]
    pub fn moe_gate_up_q(
        &self,
        rec: &mut Recorder,
        gate: &WRef,
        up: &WRef,
        qa: &QAct,
        ids: u64,
        n_used: u32,
        h: u64,
    ) -> VkResult<()> {
        if gate.ty != up.ty || gate.ne != up.ne {
            return verr("gate/up unterschiedlich");
        }
        if !self.has_q(gate.ty) || !self.x_fits(gate.ty, gate.ne[0]) || qa.k as u64 != gate.ne[0] {
            return verr(format!(
                "moe_gate_up_q: {:?} K={} nicht unterstuetzt",
                gate.ty, gate.ne[0]
            ));
        }
        if n_used == 0 || n_used > 32 {
            return verr("moe_gate_up_q: n_used 1..32");
        }
        let m = gate.ne[1];
        let lpr = self.lanes_per_row(gate.ne[0]);
        let rows_per_wg = self.nsg as u64 * (self.sg as u64 / lpr);
        let step = Self::moe_cols(n_used);
        let mut c0 = 0;
        while c0 < qa.ncols {
            let n = step.min(qa.ncols - c0);
            let part = qa.cols(c0, n);
            let k = self.get(
                Self::name("moex_gate_up", gate.ty)?,
                self.sg * self.nsg,
                self.sg,
                &[n, 2, 1, 1, gate.ne[0] as u32],
                84,
            )?;
            let p = Push::new()
                .u64(gate.addr)
                .u64(up.addr)
                .u64(part.q)
                .u64(part.d)
                .u64(part.s)
                .u64(ids + c0 as u64 * n_used as u64 * 4)
                .u64(h + c0 as u64 * n_used as u64 * m * 4)
                .u64(gate.expert_stride())
                .u32(gate.ne[0] as u32)
                .u32(m as u32)
                .u32(gate.row_bytes as u32)
                .u32(n_used)
                .u32(n);
            rec.dispatch(&k, [m.div_ceil(rows_per_wg) as u32, n * n_used, 1], &p);
            c0 += n;
        }
        Ok(())
    }

    /// MoE down mit 8-Bit-h und gewichteter Summe: y[c] (+)= Σ_s wts[c][s] · down_{ids[c][s]} · h[c][s].
    /// `qh` = quantize_x von h (K = down.ne[0], Spalten = ncols·n_used); `ncols` = Token-Spalten.
    /// Jeder gewaehlte Experte wird je Aufruf einmal gelesen (auch bei mehreren Spalten).
    #[allow(clippy::too_many_arguments)]
    pub fn moe_down_q(
        &self,
        rec: &mut Recorder,
        down: &WRef,
        qh: &QAct,
        ids: u64,
        wts: u64,
        n_used: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        if !self.has_q(down.ty) || !self.x_fits(down.ty, down.ne[0]) || qh.k as u64 != down.ne[0] {
            return verr(format!(
                "moe_down_q: {:?} K={} nicht unterstuetzt",
                down.ty, down.ne[0]
            ));
        }
        if n_used == 0 || n_used > 32 || qh.ncols != ncols * n_used {
            return verr("moe_down_q: n_used 1..32, qh.ncols = ncols·n_used");
        }
        let m = down.ne[1];
        let r = self.moe_down_rows();
        let lpr = self.lanes_per_row(down.ne[0]);
        let rows_per_wg = self.nsg as u64 * (self.sg as u64 / lpr) * r as u64;
        let step = Self::moe_cols(n_used);
        let mut c0 = 0;
        while c0 < ncols {
            let n = step.min(ncols - c0);
            let part = qh.cols(c0 * n_used, n * n_used);
            let k = self.get(
                Self::name("moex_down", down.ty)?,
                self.sg * self.nsg,
                self.sg,
                &[n, r, 1, 1, down.ne[0] as u32],
                92,
            )?;
            let p = Push::new()
                .u64(down.addr)
                .u64(part.q)
                .u64(part.d)
                .u64(part.s)
                .u64(ids + c0 as u64 * n_used as u64 * 4)
                .u64(wts + c0 as u64 * n_used as u64 * 4)
                .u64(y + c0 as u64 * y_stride as u64 * 4)
                .u64(down.expert_stride())
                .u32(down.ne[0] as u32)
                .u32(m as u32)
                .u32(down.row_bytes as u32)
                .u32(n_used)
                .u32(n)
                .u32(y_stride)
                .u32(accumulate as u32);
            rec.dispatch(&k, [m.div_ceil(rows_per_wg) as u32, 1, 1], &p);
            c0 += n;
        }
        Ok(())
    }

    /// Zeilen je Lane-Gruppe in `moe_down_q` (`ULTAR_RXD`, Standard 1)
    fn moe_down_rows(&self) -> u32 {
        env_u32("ULTAR_RXD").unwrap_or(1).clamp(1, 4)
    }

    /// Router: Logits = W·x (F32/BF16, n_exp Zeilen), dann Softmax, Top-k, optional normiert.
    /// Schreibt `ids` (u32 [c][k]) und `wts` (f32 [c][k]); `logits` braucht n_exp·ncols Floats.
    #[allow(clippy::too_many_arguments)]
    pub fn router(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        x: u64,
        x_stride: u32,
        logits: u64,
        ids: u64,
        wts: u64,
        k: u32,
        ncols: u32,
        norm: bool,
    ) -> VkResult<()> {
        let n_exp = w.ne[1] as u32;
        if n_exp > 256 || k > 16 || k > n_exp {
            return verr(format!("Router: n_exp {n_exp} / k {k} nicht unterstuetzt"));
        }
        self.matvec_ex(
            rec,
            w,
            n_exp as u64,
            x,
            x_stride,
            logits,
            n_exp,
            ncols,
            false,
        )?;
        rec.barrier();
        self.topk(rec, logits, n_exp, n_exp, ids, wts, k, ncols, norm)
    }

    /// Softmax + Top-k ueber vorhandene Logits (f32 [c][stride])
    #[allow(clippy::too_many_arguments)]
    pub fn topk(
        &self,
        rec: &mut Recorder,
        logits: u64,
        n_exp: u32,
        stride: u32,
        ids: u64,
        wts: u64,
        k: u32,
        ncols: u32,
        norm: bool,
    ) -> VkResult<()> {
        let kern = self.get("topk", 256, 0, &[], 40)?;
        let p = Push::new()
            .u64(logits)
            .u64(ids)
            .u64(wts)
            .u32(n_exp)
            .u32(k)
            .u32(stride)
            .u32(norm as u32);
        rec.dispatch(&kern, [ncols, 1, 1], &p);
        Ok(())
    }

    /// RMSNorm je Zeile (rows Zeilen à n Werte); `w` = f32-Gewicht der Laenge `wn` (Index i % wn).
    /// Fuer Normen je Kopf: rows = Spalten·Koepfe, n = wn = Kopfgroesse.
    #[allow(clippy::too_many_arguments)]
    pub fn rmsnorm(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        w: Option<(u64, u32)>,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        eps: f32,
    ) -> VkResult<()> {
        self.norm(rec, x, x_stride, w, y, y_stride, n, rows, eps, false)
    }

    /// L2-Norm je Zeile: y = x / max(‖x‖, eps) [· w]
    #[allow(clippy::too_many_arguments)]
    pub fn l2norm(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        eps: f32,
    ) -> VkResult<()> {
        self.norm(rec, x, x_stride, None, y, y_stride, n, rows, eps, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn norm(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        w: Option<(u64, u32)>,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        eps: f32,
        l2: bool,
    ) -> VkResult<()> {
        let local = if n >= 1024 { 256 } else { 64 };
        let kern = self.get("rmsnorm", local, 0, &[], 52)?;
        let (wa, wn) = w.unwrap_or((0, 1));
        let flags = (w.is_some() as u32) | ((l2 as u32) << 1);
        let p = Push::new()
            .u64(x)
            .u64(wa)
            .u64(y)
            .u32(n)
            .u32(rows)
            .u32(x_stride)
            .u32(y_stride)
            .u32(wn)
            .u32(flags)
            .f32(eps);
        rec.dispatch(&kern, self.grid(rows as u64), &p);
        Ok(())
    }

    /// Elementweise Operation auf rows × n; b[r][i] bei r*b_stride + i*b_inc
    #[allow(clippy::too_many_arguments)]
    pub fn eltwise(
        &self,
        rec: &mut Recorder,
        op: EltOp,
        a: u64,
        a_stride: u32,
        b: u64,
        b_stride: u32,
        b_inc: u32,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        f: f32,
    ) -> VkResult<()> {
        let kern = self.get("eltwise", self.local, 0, &[], 56)?;
        let p = Push::new()
            .u64(a)
            .u64(b)
            .u64(y)
            .u32(n)
            .u32(rows)
            .u32(a_stride)
            .u32(b_stride)
            .u32(y_stride)
            .u32(b_inc)
            .u32(op as u32)
            .f32(f);
        let total = n as u64 * rows as u64;
        rec.dispatch(&kern, self.grid(total.div_ceil(self.local as u64)), &p);
        Ok(())
    }

    /// Dichte Kurzform: y = op(a, b) auf `n` Werten
    pub fn elt(
        &self,
        rec: &mut Recorder,
        op: EltOp,
        a: u64,
        b: u64,
        y: u64,
        n: u32,
    ) -> VkResult<()> {
        self.eltwise(rec, op, a, 0, b, 0, 1, y, 0, n, 1, 0.0)
    }

    /// Embedding-Zeilen (Q8_0): y[c] = emb[ids[c]] fuer c < ncols, ids im Geraetespeicher
    pub fn embed(
        &self,
        rec: &mut Recorder,
        emb: &WRef,
        ids: u64,
        y: u64,
        y_stride: u32,
        ncols: u32,
    ) -> VkResult<()> {
        if emb.ty != GgmlType::Q8_0 {
            return verr(format!("Embedding {:?} nicht unterstuetzt", emb.ty));
        }
        let kern = self.get("embed_q8_0", self.local, 0, &[], 40)?;
        let n = emb.ne[0] as u32;
        let p = Push::new()
            .u64(emb.addr)
            .u64(ids)
            .u64(y)
            .u32(n)
            .u32(emb.row_bytes as u32)
            .u32(y_stride);
        rec.dispatch(&kern, [n.div_ceil(self.local), ncols, 1], &p);
        Ok(())
    }

    /// Werte je Abschnitt der Argmax-Stufe 1
    pub const ARGMAX_CHUNK: u32 = 4096;

    /// Bytes fuer den Zwischenpuffer von `argmax`
    pub fn argmax_scratch_bytes(n: u32, ncols: u32) -> u64 {
        n.div_ceil(Self::ARGMAX_CHUNK) as u64 * ncols as u64 * 8
    }

    /// Argmax je Spalte (n Werte, Abstand `stride`) → `out` (u32 [c]); zwei Stufen, Barriere dazwischen
    #[allow(clippy::too_many_arguments)]
    pub fn argmax(
        &self,
        rec: &mut Recorder,
        x: u64,
        stride: u32,
        n: u32,
        ncols: u32,
        scratch: u64,
        out: u64,
    ) -> VkResult<()> {
        let nch = n.div_ceil(Self::ARGMAX_CHUNK);
        let k1 = self.get("argmax1", self.local, 0, &[], 32)?;
        let p1 = Push::new()
            .u64(x)
            .u64(scratch)
            .u32(n)
            .u32(stride)
            .u32(Self::ARGMAX_CHUNK)
            .u32(nch);
        rec.dispatch(&k1, [nch, ncols, 1], &p1);
        rec.barrier();
        let k2 = self.get("argmax2", 64, 0, &[], 24)?;
        let p2 = Push::new().u64(scratch).u64(out).u32(nch);
        rec.dispatch(&k2, [ncols, 1, 1], &p2);
        Ok(())
    }

    /// Lesekern des Bandbreitentests (`n16` × 16 Byte ab `a`); `chunk16` = 0: Raster-Schritt,
    /// sonst zusammenhaengende Abschnitte je Arbeitsgruppe; `local` Threads (Subgruppe 16)
    #[allow(clippy::too_many_arguments)]
    pub fn bw_read(
        &self,
        rec: &mut Recorder,
        a: u64,
        n16: u64,
        flag: u64,
        groups: u32,
        chunk16: u32,
        local: u32,
    ) -> VkResult<()> {
        let kern = self.get("bw", local, 16, &[], 32)?;
        rec.dispatch(
            &kern,
            [groups, 1, 1],
            &Push::new().u64(a).u64(flag).u64(n16).u32(chunk16),
        );
        Ok(())
    }
}
