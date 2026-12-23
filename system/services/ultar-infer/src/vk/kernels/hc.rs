//! Kerne von Qwen4: Hyper-Connections (`hc`), Zeilen aus IQ4_NL-Tabellen (`q4rows`), N-Gramm-Einbettung
//! (`ple`) und die RMSNorm je Strom (Gewicht je Gruppe).

use super::*;

/// Modus von `hc.comp`
#[derive(Clone, Copy)]
pub enum HcOp {
    /// r[c][s] = x[c]
    Init = 0,
    /// lo = silu(f·lo) (Rang), f·lo (Einspeisung)
    Act = 1,
    /// m = f·Σ_s xn·sigmoid(g)
    Pre = 2,
    /// r[c][s] += x[c]·2·sigmoid(lo[lr+s])
    Post = 3,
}

/// Abmessungen einer HC-Operation
#[derive(Clone, Copy)]
pub struct HcDims {
    pub n: u32,
    pub d: u32,
    pub hc: u32,
    pub lr: u32,
    /// Abstand der lo-Spalten (Floats)
    pub ls: u32,
}

/// Parameter von `q4rows.comp` (op 1: N-Gramm-Einbettung)
#[derive(Clone, Copy, Default)]
pub struct RowsPar {
    pub heads: u32,
    pub ngram: u32,
    pub per: u32,
    pub eos: u32,
    pub rpw: u32,
    pub par: u64,
}

impl Kernels {
    /// RMSNorm je Zeile mit Gewicht je Gruppe: Zeile r nutzt w[(r % groups)·n ..] (Normen je HC-Strom)
    #[allow(clippy::too_many_arguments)]
    pub fn rmsnorm_grouped(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        w: u64,
        groups: u32,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        eps: f32,
    ) -> VkResult<()> {
        let local = if n >= 1024 { 256 } else { 64 };
        let kern = self.get("rmsnorm", local, 0, &[], 52)?;
        let p = Push::new()
            .u64(x)
            .u64(w)
            .u64(y)
            .u32(n)
            .u32(rows)
            .u32(x_stride)
            .u32(y_stride)
            .u32(groups)
            .u32(1 | 4)
            .f32(eps);
        rec.dispatch(&kern, self.grid(rows as u64), &p);
        Ok(())
    }

    /// Hyper-Connection-Schritt `op` (siehe `HcOp`)
    #[allow(clippy::too_many_arguments)]
    pub fn hc(
        &self,
        rec: &mut Recorder,
        op: HcOp,
        a: u64,
        b: u64,
        y: u64,
        dm: HcDims,
        f: f32,
    ) -> VkResult<()> {
        let kern = self.get("hc", 256, 0, &[], 52)?;
        let items = match op {
            HcOp::Act => dm.n * (dm.lr + dm.hc),
            HcOp::Pre => dm.n * dm.d,
            HcOp::Init | HcOp::Post => dm.n * dm.hc * dm.d,
        };
        let p = Push::new()
            .u64(a)
            .u64(b)
            .u64(y)
            .u32(dm.n)
            .u32(dm.d)
            .u32(dm.hc)
            .u32(dm.lr)
            .u32(dm.ls)
            .u32(op as u32)
            .f32(f);
        rec.dispatch(&kern, self.grid((items as u64).div_ceil(256)), &p);
        Ok(())
    }

    /// Einspeisen und Normieren je Strom in einem Kern: r += x·2·sigmoid(lo[lr+s]), y = RMSNorm(r)·w[s]
    #[allow(clippy::too_many_arguments)]
    pub fn hc_post_norm(
        &self,
        rec: &mut Recorder,
        r: u64,
        x: u64,
        lo: u64,
        w: u64,
        y: u64,
        dm: HcDims,
        eps: f32,
    ) -> VkResult<()> {
        let kern = self.get("hc_pn", 256, 0, &[], 64)?;
        let rows = dm.n * dm.hc;
        let p = Push::new()
            .u64(r)
            .u64(x)
            .u64(lo)
            .u64(w)
            .u64(y)
            .u32(rows)
            .u32(dm.d)
            .u32(dm.hc)
            .u32(dm.lr)
            .u32(dm.ls)
            .f32(eps);
        rec.dispatch(&kern, self.grid(rows as u64), &p);
        Ok(())
    }

    /// Zeilen aus einer IQ4_NL-Tabelle: op 0 Token-Einbettung (schreibt den Tokenverlauf), op 1 N-Gramm,
    /// op 2 Token-Einbettung ohne Tokenverlauf (MTP-Block)
    #[allow(clippy::too_many_arguments)]
    pub fn q4_rows(
        &self,
        rec: &mut Recorder,
        op: u32,
        tab: u64,
        tok: u64,
        th: u64,
        pos: u64,
        y: u64,
        ys: u32,
        n: u32,
        k: u32,
        rowb: u32,
        rp: RowsPar,
    ) -> VkResult<()> {
        let kern = self.get("q4rows", 64, 0, &[], 88)?;
        let heads = if op == 1 { rp.heads } else { 1 };
        let p = Push::new()
            .u64(tab)
            .u64(tok)
            .u64(th)
            .u64(pos)
            .u64(rp.par)
            .u64(y)
            .u32(n)
            .u32(k)
            .u32(rp.heads)
            .u32(rp.ngram)
            .u32(rp.per)
            .u32(rp.eos)
            .u32(rp.rpw)
            .u32(rowb)
            .u32(ys)
            .u32(op);
        rec.dispatch(&kern, self.grid((n * heads) as u64), &p);
        Ok(())
    }

    /// N-Gramm-Einbettung: op 0 Gate je (Spalte, Strom), op 1 Conv mit Verlauf und Residuum
    #[allow(clippy::too_many_arguments)]
    pub fn ple(
        &self,
        rec: &mut Recorder,
        op: u32,
        addrs: [u64; 6],
        n: u32,
        d: u32,
        hc: u32,
        kern_len: u32,
        dil: u32,
    ) -> VkResult<()> {
        let local = if op == 0 { 256 } else { 64 };
        let kern = self.get("ple", local, 0, &[], 72)?;
        let p = Push::new()
            .u64(addrs[0])
            .u64(addrs[1])
            .u64(addrs[2])
            .u64(addrs[3])
            .u64(addrs[4])
            .u64(addrs[5])
            .u32(n)
            .u32(d)
            .u32(hc)
            .u32(kern_len)
            .u32(dil)
            .u32(op);
        let groups = if op == 0 {
            (n * hc) as u64
        } else {
            ((hc * d) as u64).div_ceil(64)
        };
        rec.dispatch(&kern, self.grid(groups), &p);
        Ok(())
    }
}

/// Puffer des Indexers der Sparse-Attention (QSA) einer vollen Schicht (`qsa.comp`)
#[derive(Clone, Copy)]
pub struct QsaAddr {
    pub kr: u64,
    pub qi: u64,
    pub ik: u64,
    pub pk: u64,
    pub kn: u64,
    pub qn: u64,
    pub rope: u64,
    pub pos: u64,
    pub sel: u64,
    pub sc: u64,
}

/// Abmessungen des Indexers: Spalten, Kopfdimension, Koepfe, Blockgroesse, Budget (Bloecke), gedrehte Paare,
/// Woerter der Auswahlliste je Spalte, Wertungen je Spalte, Positionen im Ring der rohen Schluessel
#[derive(Clone, Copy)]
pub struct QsaDims {
    pub n: u32,
    pub dim: u32,
    pub heads: u32,
    pub kp: u32,
    pub top: u32,
    pub nr: u32,
    pub mw: u32,
    pub spc: u32,
    pub eps: f32,
    pub ring: u32,
}

impl Kernels {
    /// Indexer: op 0 rohe Schluessel ablegen, op 1 Bloecke poolen + Query normieren/drehen, op 2 Wertung,
    /// op 3 Auswahl
    pub fn qsa(&self, rec: &mut Recorder, op: u32, a: &QsaAddr, d: &QsaDims) -> VkResult<()> {
        let local = if op == 1 { d.dim } else { 256 };
        let sub = if op == 2 { 16 } else { 0 };
        let kern = self.get("qsa", local, sub, &[], 124)?;
        let p = Push::new()
            .u64(a.kr)
            .u64(a.qi)
            .u64(a.ik)
            .u64(a.pk)
            .u64(a.kn)
            .u64(a.qn)
            .u64(a.rope)
            .u64(a.pos)
            .u64(a.sel)
            .u64(a.sc)
            .u32(d.n)
            .u32(d.dim)
            .u32(d.heads)
            .u32(d.kp)
            .u32(d.top)
            .u32(d.nr)
            .u32(d.mw)
            .u32(d.spc)
            .u32(op)
            .f32(d.eps)
            .u32(d.ring);
        let groups = match op {
            0 => ((d.n * d.dim) as u64).div_ceil(256),
            2 => (d.spc as u64).div_ceil(256),
            _ => d.n as u64,
        };
        rec.dispatch(&kern, self.grid(groups), &p);
        Ok(())
    }
}
