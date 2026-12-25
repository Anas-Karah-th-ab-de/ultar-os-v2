//! Breite Prompt-Blöcke (OFFEN-PLAN 5.1g d): eine Schicht für bis zu [`WIDE`] Spalten auf einmal.
//!
//! Gerechnet wird dasselbe wie in `layer.rs`, `moe.rs` und `q4.rs`, mit denselben Gewichten und f32-Aktivierungen; anders
//! ist nur, wie oft ein Gewicht gelesen wird: dichte Matrizen einmal für den ganzen Block, ein Experte einmal für alle
//! Spalten, die ihn wählen (`kernels_seq/mm.rs`). Beim Einlesen eines Prompts ist das der größte Teil der Zeit, beim
//! Erzeugen (eine bis fünf Spalten) bleibt es bei den Kernen je Spalte.
//!
//! Ein breiter Block wird in Teilen zu [`PART`] Schichten abgeschickt, damit die Grafik zwischendurch die Oberfläche
//! zeichnen kann und kein Auftrag in die Nähe der Zeitgrenze des Treibers kommt.

use super::layer::{FullW, LayerW, LinW, Mix};
use super::{patience, GpuModel, Key, Opts, D, HD, MAXN, NKV, QG, QKV, ZD};
use crate::vk::kernels_seq::{MmRows, MmSrc, MmSum, SeqKernels, MM_COLS, MM_PAIRS, MM_SPOTS};
use crate::vk::{Buffer, Ctx, EltOp, MemKind, Recorder, VkError, VkResult, WRef};

/// Spalten des breitesten Prompt-Blocks
pub const WIDE: u32 = 256;
/// Breiten, die es gibt; der Rest eines Prompts geht in Blöcken bis [`MAXN`]
const WIDTHS: [u32; 4] = [WIDE, 128, 64, 32];
/// Schichten je Befehlspuffer eines breiten Blocks
const PART: usize = 10;
/// Expertenplätze je Spalte und Zeilen eines Experten
const SLOTS: u32 = 8;
const FF: u32 = 512;

/// Blockbreiten für einen Prompt-Teil von `len` Token, höchstens `most` Spalten je Block
pub(crate) fn widths(mut len: usize, most: u32) -> Vec<u32> {
    let mut out = vec![];
    for w in WIDTHS.into_iter().filter(|&w| w <= most) {
        while len >= w as usize {
            out.push(w);
            len -= w as usize;
        }
    }
    while len > 0 {
        let n = len.min(most.clamp(1, MAXN) as usize);
        out.push(n as u32);
        len -= n;
    }
    out
}

/// Kann diese Schicht breit gerechnet werden? (Formate der Experten, Abmessungen)
fn fits(l: &LayerW) -> bool {
    let (d, f, n_exp) = (D as u64, FF as u64, l.router.ne[1]);
    let exps = [&l.gate_exps, &l.up_exps, &l.down_exps];
    let dense = [&l.sh_gate, &l.sh_up, &l.sh_down];
    exps.iter().chain(&dense).all(|w| SeqKernels::has_mm(w))
        && l.gate_exps.ne == [d, f, n_exp]
        && l.down_exps.ne == [f, d, n_exp]
        && l.sh_gate.ne[1] == f
}

/// Spalten, für die die Arbeitspuffer reichen: [`WIDE`], wenn jede Schicht breit gerechnet werden kann, sonst
/// [`MAXN`]. `ULTAR_WIDE=0` schaltet die breiten Blöcke ab.
pub(super) fn cols(layers: &[LayerW], opts: &Opts) -> u32 {
    let off = std::env::var("ULTAR_WIDE").is_ok_and(|v| v == "0");
    if off || opts.q8 || opts.q8moe || !layers.iter().all(fits) {
        return MAXN;
    }
    WIDE
}

/// Zwischenwerte eines breiten Blocks: Adressen in einem gemeinsamen Puffer. Stelle = Platz eines Paars (Spalte,
/// Expertenplatz) in der Tabelle der Experten.
pub struct WideBufs {
    _buf: Buffer,
    /// x der dichten Matrizen, gepackt [WIDE][längste Zeile]
    xp: u64,
    /// x je Stelle, gepackt [Stelle][2048]
    xq: u64,
    /// gate und up: der Experten [Stelle][512], davor des geteilten Experten [WIDE][512]
    g: u64,
    u: u64,
    /// silu(gate)·up der Experten, gepackt [Stelle][512]
    h: u64,
    /// down der Experten [Stelle][2048]
    d: u64,
    tab: u64,
    /// Router: Logits [WIDE][256], Auswahl und Gewichte [WIDE][8]
    rl: u64,
    ids: u64,
    wts: u64,
    /// geteilter Experte: sein Gate, dessen Sigmoid [WIDE] und sein down [WIDE][2048]
    gs: u64,
    gw: u64,
    sy: u64,
}

impl WideBufs {
    /// `long`: Zeilenlänge der breitesten dichten Matrix
    pub(super) fn new(ctx: &Ctx, long: u32) -> VkResult<WideBufs> {
        let (w, p) = (WIDE as u64 * 4, MM_SPOTS as u64 * 4);
        let (d, f) = (D as u64, FF as u64);
        let mut end = 0u64;
        let mut take = |bytes: u64| {
            let at = end;
            end += bytes.next_multiple_of(256);
            at
        };
        let mut b = WideBufs {
            xp: take(w * long as u64),
            xq: take(p * d),
            g: take(p * f),
            u: take(p * f),
            h: take(p * f),
            d: take(p * d),
            tab: take(SeqKernels::mm_tab_bytes()),
            rl: take(w * 256),
            ids: take(MM_PAIRS as u64 * 4),
            wts: take(MM_PAIRS as u64 * 4),
            gs: take(w),
            gw: take(w),
            sy: take(w * d),
            _buf: ctx.buffer(end, MemKind::Device)?,
        };
        let base = b._buf.addr;
        for a in [
            &mut b.xp, &mut b.xq, &mut b.g, &mut b.u, &mut b.h, &mut b.d, &mut b.tab, &mut b.rl,
            &mut b.ids, &mut b.wts, &mut b.gs, &mut b.gw, &mut b.sy,
        ] {
            *a += base;
        }
        Ok(b)
    }
}

fn no_bufs() -> VkError {
    VkError("breiter Block ohne Puffer".into())
}

impl GpuModel<'_> {
    /// `ids` in den Blöcken, in denen sie gerechnet werden: höchstens `most` Spalten und höchstens, was dieses
    /// Modell kann
    pub(crate) fn blocks<'t>(&self, mut ids: &'t [u32], most: u32) -> Vec<&'t [u32]> {
        let widths = widths(ids.len(), most.min(self.shape.cols));
        let take = |n: u32| {
            let (block, rest) = ids.split_at(n as usize);
            ids = rest;
            block
        };
        widths.into_iter().map(take).collect()
    }

    /// So viele Prompt-Token am Stück rechnen höchstens rund eine Sekunde: ein breiter Block oder vier zu [`MAXN`]
    pub(crate) fn ask_every(&self) -> usize {
        self.shape.cols.max(4 * MAXN) as usize
    }

    /// Höchste Blockbreite, wenn der Prompt auch durch die Schicht `extra` (MTP-Block) geht
    pub(crate) fn cols_with(&self, extra: &LayerW) -> u32 {
        match fits(extra) {
            true => self.shape.cols,
            false => MAXN,
        }
    }

    /// Führt einen breiten Block aus: je [`PART`] Schichten ein (einmal aufgezeichneter) Befehlspuffer
    pub(super) fn run_wide(&mut self, key: Key) -> VkResult<()> {
        let (mut ms, mut profile) = (0.0, vec![]);
        for part in 0..self.layers.len().div_ceil(PART) {
            let mut rec = match self.cache.wide.remove(&(key, part)) {
                Some(r) => r,
                None => self.record_wide(key, part)?,
            };
            rec.submit()?;
            let res = rec.wait(patience(self.ctx));
            if res.is_ok() {
                let t = rec.times_ns()?;
                ms += (t[t.len() - 1] - t[0]) / 1e6;
                if rec.profiling {
                    profile.extend(rec.profile()?);
                }
            }
            self.cache.wide.insert((key, part), rec);
            res?;
        }
        self.last_gpu_ms = ms;
        self.last_profile = profile;
        Ok(())
    }

    fn record_wide(&self, key: Key, part: usize) -> VkResult<Recorder> {
        let mut r = self.ctx.recorder()?;
        r.profiling = self.opts.profile;
        r.begin()?;
        r.timestamp();
        let all = self.layers.len();
        let (from, to) = (part * PART, ((part + 1) * PART).min(all));
        match &self.io.q4 {
            Some(q) => {
                if part == 0 {
                    self.rec_q4_rows(&mut r, q, key.n)?;
                }
                self.rec_q4_layers(&mut r, q, from..to, key.n, false)?;
                if to == all {
                    self.rec_q4_end(&mut r, q, key)?;
                }
            }
            None => {
                if part == 0 {
                    self.rec_embedding(&mut r, key.n)?;
                }
                for l in &self.layers[from..to] {
                    self.rec_layer_wide(&mut r, l, key.n, self.b.io.st.addr)?;
                }
                if to == all {
                    self.rec_block_end(&mut r, key)?;
                }
            }
        }
        r.mark("Ende");
        r.timestamp();
        r.end()?;
        Ok(r)
    }

    /// Spalten von x (Adresse, Abstand) mit `k` Werten für die dichten Kerne packen, mit Barriere; nichts zu tun,
    /// wenn der Block nicht breit ist
    pub(super) fn wide_ready(
        &self,
        rec: &mut Recorder,
        (x, stride): (u64, u32),
        k: u32,
        n: u32,
    ) -> VkResult<()> {
        if n <= MAXN {
            return Ok(());
        }
        let w = self.b.wide.as_ref().ok_or_else(no_bufs)?;
        let src = MmSrc {
            a: x,
            b: None,
            stride,
        };
        self.s.mm_pack(rec, src, MmRows::Cols(n), k, w.xp)?;
        rec.barrier();
        Ok(())
    }

    /// y[c] = W·x[c] für jede Blockbreite; bei einem breiten Block hat [`Self::wide_ready`] x schon gepackt
    pub(super) fn mv_cols(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        x: u64,
        y: (u64, u32),
        n: u32,
    ) -> VkResult<()> {
        if n > MAXN {
            return self.wide_mv(rec, w, x, y, n, false);
        }
        self.mv(rec, w, x, w.ne[0] as u32, None, y.0, y.1, n, false)
    }

    /// Packen und y[c] = W·x[c] in einem breiten Block (mit Barriere am Ende)
    pub(super) fn wide_mul(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        x: (u64, u32),
        y: (u64, u32),
        n: u32,
    ) -> VkResult<()> {
        self.wide_ready(rec, x, w.ne[0] as u32, n)?;
        self.wide_mv(rec, w, x.0, y, n, false)?;
        rec.barrier();
        Ok(())
    }

    /// y[c] (+)= W·x[c]: breiter Kern über das gepackte x, für F32 und BF16 (klein) der Kern je Spalte über `x`
    fn wide_mv(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        x: u64,
        (y, ys): (u64, u32),
        n: u32,
        acc: bool,
    ) -> VkResult<()> {
        let b = self.b.wide.as_ref().ok_or_else(no_bufs)?;
        if SeqKernels::has_mm(w) {
            return self.s.mm_dense(rec, w, b.xp, (y, ys), n, acc);
        }
        let k = w.ne[0] as u32;
        self.k.matvec_ex(rec, w, w.rows(), x, k, y, ys, n, acc)
    }

    /// Eine Schicht (Qwen4: `rec_q4_layer`) für `n` Spalten (Vielfaches von [`MM_COLS`]); `pos` = Geräteadresse der
    /// Position
    pub(super) fn rec_layer_wide(
        &self,
        rec: &mut Recorder,
        l: &LayerW,
        n: u32,
        pos: u64,
    ) -> VkResult<()> {
        if !n.is_multiple_of(MM_COLS) || n > self.shape.cols {
            return Err(VkError(format!("{n} Spalten sind kein breiter Block")));
        }
        rec.mark("Normen/Elementweise");
        let x = self.b.act.x.addr;
        self.norm_q(rec, x, l.attn_norm.addr, n, false)?;
        self.wide_mix(rec, l, n, pos)?;
        rec.barrier();
        rec.mark("Normen/Elementweise");
        self.norm_q(rec, x, l.post_norm.addr, n, false)?;
        self.wide_moe(rec, l, n)
    }

    /// Mischer einer Schicht: x += Ausgang von DeltaNet bzw. Attention über xn (ohne Barriere am Ende)
    pub(super) fn wide_mix(
        &self,
        rec: &mut Recorder,
        l: &LayerW,
        n: u32,
        pos: u64,
    ) -> VkResult<()> {
        let a = &self.b.act;
        self.wide_ready(rec, (a.xn.addr, D), D, n)?;
        let out = match &l.mix {
            Mix::Lin(m) => {
                self.wide_lin(rec, m, n)?;
                &m.out
            }
            Mix::Full(m) => {
                self.wide_full(rec, m, n, pos)?;
                &m.o
            }
        };
        rec.barrier();
        rec.mark("Matvec ssm_out/attn_output");
        self.wide_ready(rec, (a.o.addr, ZD), ZD, n)?;
        self.wide_mv(rec, out, a.o.addr, (a.x.addr, D), n, true)
    }

    /// MoE mit geteiltem Experten: x += Ausgang über xn (mit Barriere am Ende)
    pub(super) fn wide_moe(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        self.wide_router(rec, l, n)?;
        self.wide_experts(rec, l, n)
    }

    /// Gated DeltaNet ohne Ausgang: Projektionen, dann Conv, Schritt und Norm Token für Token → o
    fn wide_lin(&self, rec: &mut Recorder, m: &LinW, n: u32) -> VkResult<()> {
        let a = &self.b.act;
        let xn = a.xn.addr;
        rec.mark("Matvec qkv/gate/alpha/beta");
        self.wide_mv(rec, &m.qkv, xn, (a.big.addr, QKV), n, false)?;
        self.wide_mv(rec, &m.gate, xn, (a.z.addr, ZD), n, false)?;
        self.wide_mv(rec, &m.alpha, xn, (a.ab.addr, 64), n, false)?;
        self.wide_mv(rec, &m.beta, xn, (a.ab.addr + 128, 64), n, false)?;
        rec.barrier();
        rec.mark("DeltaNet (Conv, Schritt, Norm)");
        self.rec_lin_step(rec, m, n, false)
    }

    /// Volle Attention ohne Ausgang → o; die Softmax in Gruppen zu [`MAXN`] Spalten (so weit reicht `part`)
    fn wide_full(&self, rec: &mut Recorder, m: &FullW, n: u32, pos: u64) -> VkResult<()> {
        let a = &self.b.act;
        let (xn, kv) = (a.xn.addr, NKV * HD);
        let (mask, words) = self.rec_mask(rec, m, n, pos)?;
        rec.mark("Matvec q/k/v");
        self.wide_mv(rec, &m.q, xn, (a.big.addr, QG), n, false)?;
        self.wide_mv(rec, &m.k, xn, (a.kk.addr, kv), n, false)?;
        self.wide_mv(rec, &m.v, xn, (a.vv.addr, kv), n, false)?;
        rec.barrier();
        rec.mark("Attention (Norm, RoPE, KV, Softmax)");
        self.rec_attn_prep(rec, m, n, pos)?;
        rec.barrier();
        for c0 in (0..n).step_by(MAXN as usize) {
            let mine = match mask {
                0 => 0,
                all => all + (c0 * words) as u64 * 4,
            };
            self.rec_attn_cols(rec, m, (c0, MAXN.min(n - c0)), pos, (mine, words))?;
            rec.barrier();
        }
        Ok(())
    }

    /// Router und geteilter Experte bis zu seinem down → ids, wts, gw, sy (mit Barriere)
    fn wide_router(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let w = self.b.wide.as_ref().ok_or_else(no_bufs)?;
        let (k, xn) = (&self.k, self.b.act.xn.addr);
        rec.mark("Router + geteilter Experte");
        let n_exp = l.router.ne[1] as u32;
        self.wide_ready(rec, (xn, D), D, n)?;
        k.matvec_ex(rec, &l.router, n_exp as u64, xn, D, w.rl, n_exp, n, false)?;
        k.matvec_ex(rec, &l.sh_inp, 1, xn, D, w.gs, 1, n, false)?;
        rec.barrier();
        self.wide_mv(rec, &l.sh_gate, xn, (w.g, FF), n, false)?;
        self.wide_mv(rec, &l.sh_up, xn, (w.u, FF), n, false)?;
        k.topk(rec, w.rl, n_exp, n_exp, w.ids, w.wts, SLOTS, n, true)?;
        k.eltwise(rec, EltOp::Sigmoid, w.gs, 1, 0, 0, 0, w.gw, 1, 1, n, 0.0)?;
        rec.barrier();
        self.s.mm_group(rec, w.ids, w.tab, n, SLOTS)?;
        let src = MmSrc {
            a: w.g,
            b: Some(w.u),
            stride: FF,
        };
        self.s.mm_pack(rec, src, MmRows::Cols(n), FF, w.xp)?;
        rec.barrier();
        Ok(())
    }

    /// down des geteilten Experten und die Experten, jeder einmal für alle Spalten, die ihn wählen; Summe in x
    /// (mit Barriere am Ende)
    fn wide_experts(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let w = self.b.wide.as_ref().ok_or_else(no_bufs)?;
        let pairs = (w.tab, n * SLOTS);
        self.s.mm_dense(rec, &l.sh_down, w.xp, (w.sy, D), n, false)?;
        let src = MmSrc {
            a: self.b.act.xn.addr,
            b: None,
            stride: D,
        };
        let of_cols = MmRows::PairsOfCols(pairs.0, pairs.1, SLOTS);
        self.s.mm_pack(rec, src, of_cols, D, w.xq)?;
        rec.barrier();
        rec.mark("MoE gate+up");
        self.s.mm_experts(rec, &l.gate_exps, pairs, w.xq, w.g)?;
        self.s.mm_experts(rec, &l.up_exps, pairs, w.xq, w.u)?;
        rec.barrier();
        rec.mark("MoE down");
        let src = MmSrc {
            a: w.g,
            b: Some(w.u),
            stride: FF,
        };
        let sorted = MmRows::Pairs(pairs.0, pairs.1);
        self.s.mm_pack(rec, src, sorted, FF, w.h)?;
        rec.barrier();
        self.s.mm_experts(rec, &l.down_exps, pairs, w.h, w.d)?;
        rec.barrier();
        let sum = MmSum {
            d: w.d,
            tab: w.tab,
            wts: w.wts,
            sy: w.sy,
            sw: w.gw,
            x: self.b.act.x.addr,
        };
        self.s.mm_combine(rec, &sum, D, n, SLOTS)?;
        rec.barrier();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jeder Prompt geht ganz durch, breite Blöcke zuerst; mit höchstens 16 Spalten wie vor den breiten Blöcken
    #[test]
    fn ein_prompt_zerfaellt_in_breite_bloecke_und_einen_rest() {
        assert_eq!(widths(1000, WIDE), [256, 256, 256, 128, 64, 32, 8]);
        assert_eq!(widths(47, WIDE), [32, 15]);
        assert_eq!(widths(31, WIDE), [16, 15]);
        assert_eq!(widths(40, MAXN), [16, 16, 8]);
        assert_eq!(widths(3, 1), [1, 1, 1]);
        assert!(widths(0, WIDE).is_empty());
        for len in 1..700 {
            let all = widths(len, WIDE);
            assert_eq!(all.iter().sum::<u32>() as usize, len);
            assert!(all.iter().all(|&w| w <= MAXN || w.is_multiple_of(MM_COLS)));
        }
    }
}
