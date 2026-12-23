//! Kerne des zweistufigen Ausgabekopfs (`gpu::model::kopf`)

use super::super::cmd::{Push, Recorder};
use super::super::ctx::VkResult;
use super::SeqKernels;

/// Geräteadressen der Vorstufe und der Arbeitspuffer
pub struct KopfAddr {
    pub w4: u64,
    pub rn: u64,
    pub nx: u64,
    pub t: u64,
    pub cnt: u64,
    pub bezug: u64,
    pub list: u64,
    pub keys: u64,
    pub cap: u32,
}

/// Subgruppen je Arbeitsgruppe
const NSG: u32 = 4;

impl SeqKernels {
    /// Stufe 1: Näherung `y[c][m]` für alle Zeilen, dazu |x| je Spalte und Listenzähler auf 0
    pub fn kopf_vor(
        &self,
        rec: &mut Recorder,
        a: &KopfAddr,
        x: u64,
        y: u64,
        m: u32,
        nc: u32,
    ) -> VkResult<()> {
        let k = self.get("kopf_norm", 128, 16, &[], 24)?;
        rec.dispatch(&k, [nc, 1, 1], &Push::new().u64(x).u64(a.nx).u64(a.cnt));
        let groups = m.div_ceil(NSG);
        let mx = 65535;
        let grid = [groups.min(mx), groups.div_ceil(mx), 1];
        let mut c0 = 0;
        while c0 < nc {
            let n = (nc - c0).min(self.mvf_maxc);
            let k = self.get("kopf_vor", 16 * NSG, 16, &[n], 28)?;
            let (xo, yo) = (c0 as u64 * 2048 * 4, c0 as u64 * m as u64 * 4);
            let p = Push::new().u64(a.w4).u64(x + xo).u64(y + yo).u32(m);
            rec.dispatch(&k, grid, &p);
            c0 += n;
        }
        Ok(())
    }

    /// Exakte Zeilen einer Liste (`cap` Plätze je Spalte)
    #[allow(clippy::too_many_arguments)]
    fn kopf_zeilen(
        &self,
        rec: &mut Recorder,
        (w, x): (u64, u64),
        (list, cnt, cap): (u64, u64, u32),
        (keys, val): (u64, u64),
        nc: u32,
    ) -> VkResult<()> {
        let k = self.get("kopf_exakt", 16 * NSG, 16, &[], 52)?;
        let p = Push::new()
            .u64(w)
            .u64(x)
            .u64(list)
            .u64(cnt)
            .u64(keys)
            .u64(val)
            .u32(cap);
        rec.dispatch(&k, [cap.div_ceil(NSG), nc, 1], &p);
        Ok(())
    }

    /// Exakter Wert der Bezugszeile je Spalte → T
    pub fn kopf_bezug(
        &self,
        rec: &mut Recorder,
        a: &KopfAddr,
        w: u64,
        x: u64,
        nc: u32,
    ) -> VkResult<()> {
        self.kopf_zeilen(rec, (w, x), (a.bezug, 0, 1), (a.keys, a.t), nc)
    }

    /// Stufe 2: Liste der Zeilen, die T noch erreichen können
    pub fn kopf_wahl(
        &self,
        rec: &mut Recorder,
        a: &KopfAddr,
        y: u64,
        m: u32,
        nc: u32,
    ) -> VkResult<()> {
        let k = self.get("kopf_wahl", 128, 16, &[], 56)?;
        let p = Push::new()
            .u64(y)
            .u64(a.rn)
            .u64(a.nx)
            .u64(a.t)
            .u64(a.cnt)
            .u64(a.list)
            .u32(m)
            .u32(a.cap);
        rec.dispatch(&k, [m.div_ceil(4096), nc, 1], &p);
        Ok(())
    }

    /// Stufe 3: Zeilen der Liste exakt → Argmax-Schlüssel
    pub fn kopf_exakt(
        &self,
        rec: &mut Recorder,
        a: &KopfAddr,
        w: u64,
        x: u64,
        nc: u32,
    ) -> VkResult<()> {
        self.kopf_zeilen(rec, (w, x), (a.list, a.cnt, a.cap), (a.keys, 0), nc)
    }
}
