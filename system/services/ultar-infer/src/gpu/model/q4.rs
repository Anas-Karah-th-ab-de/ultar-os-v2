//! Grafik-Rechnung von Qwen4 (`qwen4exp`): Hyper-Connections (hc Residualstroeme je Spalte), N-Gramm-Einbettung
//! (`ple.rs`), Sparse-Attention (`qsa.rs`); Mischer (DeltaNet mit sigmoid-Gate, volle Attention) und MoE sind die
//! von Qwen3.5 (`layer.rs`, `moe.rs`). Jeder Mischer und das MoE schreiben ihren Ausgang in das (vorher
//! geleerte) x; die HC-Einspeisung verteilt ihn auf die Stroeme. Rechnung wie die CPU-Referenz
//! (`cpu/forward/hc.rs`), f32-Aktivierungen.

mod mtp;
mod ple;
mod qsa;

pub(crate) use mtp::Q4Mtp;

use super::layer::{FullW, IdxW, LayerW, LinW, Mix};
use super::{GpuModel, Key, Opts, Out, ADV_HM, ADV_SKIP, ADV_SNAP, ADV_VOUT, D, MAXN, SNAPN};
use crate::gguf::Gguf;
use crate::model::{FullAttn, HcMix, LayerDesc, LayerKind, Mixer, ModelDesc, TensorRef};
use crate::quant::GgmlType;
use crate::vk::kernels::{HcDims, HcOp};
use crate::vk::kernels_seq::SeqKernels;
use crate::vk::{Buffer, CopyRegion, Ctx, MemKind, Recorder, VkError, VkResult, WRef, Weights};
use ple::{PleGpu, PleW};
use qsa::QsaBufs;
use std::ops::Range;

/// Abstand der Spalten im Puffer lo (Rang 256 + Einspeisung, aufgerundet)
const LS: u32 = 264;
/// Laenge der N-Gramm-Einbettung je Spalte (Koepfe · Kopfdimension)
const PD: u32 = 2048;

/// Tensor der Beschreibung als Grafik-Verweis (auch Zeilenausschnitte zusammengelegter Gewichte)
pub(crate) fn wr(w: &Weights, t: &TensorRef) -> VkResult<WRef> {
    let addr = w
        .addr_of(t.offset, t.n_bytes)
        .ok_or_else(|| VkError(format!("Tensor {} ausserhalb der Fenster", t.name)))?;
    let d = |i: usize| t.dims.get(i).copied().unwrap_or(1);
    Ok(WRef {
        addr,
        ty: t.ty,
        ne: [d(0), d(1), d(2)],
        row_bytes: t.row_bytes() as u64,
        n_bytes: t.n_bytes as u64,
    })
}

/// Geraetepuffer fuer `floats` f32 je Spalte
fn dev(ctx: &Ctx, floats: u64, cols: u32) -> VkResult<Buffer> {
    ctx.buffer(floats * 4 * cols as u64, MemKind::Device)
}

/// Gewichte eines HC-Mischers; `di` = down und (falls vorhanden) die Einspeisung direkt dahinter
pub(crate) struct HcW {
    norm: WRef,
    di: WRef,
    up: WRef,
    lr: u32,
}

impl HcW {
    fn new(w: &Weights, m: &HcMix) -> VkResult<HcW> {
        let mut di = m.down.clone();
        if let Some(inj) = &m.inject {
            if inj.offset != di.offset + di.n_bytes || inj.ty != di.ty {
                return Err(VkError(format!(
                    "{}: Einspeisung liegt nicht hinter down",
                    inj.name
                )));
            }
            di.dims[1] += inj.dims[1];
            di.n_bytes += inj.n_bytes;
        }
        Ok(HcW {
            norm: wr(w, &m.norm)?,
            di: wr(w, &di)?,
            up: wr(w, &m.up)?,
            lr: m.down.n_out() as u32,
        })
    }
}

/// Arbeitspuffer der Hyper-Connections: Residualstroeme, normierte Stroeme, Rang, Gate
struct HcBufs {
    res: Buffer,
    hxn: Buffer,
    lo: Buffer,
    gate: Buffer,
}

impl HcBufs {
    fn new(ctx: &Ctx, wd: u64, cols: u32) -> VkResult<HcBufs> {
        Ok(HcBufs {
            res: dev(ctx, wd, cols)?,
            hxn: dev(ctx, wd, cols)?,
            lo: dev(ctx, LS as u64, cols)?,
            gate: dev(ctx, wd, cols)?,
        })
    }
}

/// Gewichte einer Schicht: HC vor dem Mischer, HC vor dem MoE, N-Gramm-Einbettung
pub(crate) type LayerHc = (HcW, HcW, Option<PleW>);

/// Teile von Qwen4 auf der Grafik: Gewichte, Arbeitspuffer, Zustaende
pub(crate) struct Q4Gpu {
    hc: u32,
    layers: Vec<LayerHc>,
    head: HcW,
    bufs: HcBufs,
    pub(crate) ple: PleGpu,
    /// Sparse-Attention, nur wenn der Kontext ueber das Budget reicht
    qsa: Option<QsaBufs>,
}

impl Q4Gpu {
    /// Teile von Qwen4, falls die Beschreibung sie hat; Arbeitspuffer fuer `cols` Spalten
    pub(crate) fn for_model(
        ctx: &Ctx,
        g: &Gguf,
        w: &Weights,
        desc: &ModelDesc,
        opts: &Opts,
        cols: u32,
    ) -> VkResult<Option<Q4Gpu>> {
        let Some(q) = &desc.q4 else {
            return Ok(None);
        };
        if opts.q8 || opts.q8moe {
            return Err(VkError(
                "Qwen4: 8-Bit-Aktivierungen noch nicht umgesetzt".into(),
            ));
        }
        let layers = desc
            .layers
            .iter()
            .map(|l| Self::layer_w(w, l))
            .collect::<VkResult<Vec<_>>>()?;
        let hc = q.hc as u32;
        Ok(Some(Q4Gpu {
            hc,
            layers,
            head: HcW::new(w, &q.head)?,
            bufs: HcBufs::new(ctx, hc as u64 * D as u64, cols)?,
            ple: PleGpu::new(ctx, g, q, opts, cols)?,
            qsa: QsaBufs::for_model(ctx, desc, q, opts, cols)?,
        }))
    }

    pub(super) fn layer_w(w: &Weights, l: &LayerDesc) -> VkResult<LayerHc> {
        let h =
            l.hc.as_ref()
                .ok_or_else(|| VkError(format!("Schicht {} ohne HC", l.index)))?;
        let ple = match &l.ple {
            Some(p) => Some(PleW::new(w, p)?),
            None => None,
        };
        Ok((HcW::new(w, &h.attn)?, HcW::new(w, &h.ffn)?, ple))
    }
}

/// Mischer- und MoE-Gewichte aller Hauptschichten aus der Beschreibung (zusammengelegte Gewichte als
/// Zeilenausschnitte)
pub(super) fn load_layers(w: &Weights, desc: &ModelDesc) -> VkResult<(Vec<LayerW>, u64, u64)> {
    let mut layers = Vec::new();
    let mut n = (0u64, 0u64);
    for l in &desc.layers {
        let mix = mix_w(w, l, &mut n)?;
        layers.push(layer_w(w, l, mix)?);
    }
    Ok((layers, n.0, n.1))
}

/// Mischer einer Schicht; zaehlt lineare (`n.0`) und volle (`n.1`) Schichten fuer die Zustandsplaetze
pub(super) fn mix_w(w: &Weights, l: &LayerDesc, n: &mut (u64, u64)) -> VkResult<Mix> {
    Ok(match (&l.mixer, l.kind) {
        (Mixer::Linear(a), LayerKind::LinearAttention) => {
            n.0 += 1;
            Mix::Lin(LinW {
                qkv: wr(w, &a.wqkv)?,
                gate: wr(w, &a.wgate)?,
                alpha: wr(w, &a.alpha)?,
                beta: wr(w, &a.beta)?,
                out: wr(w, &a.out)?,
                conv: wr(w, &a.conv1d)?,
                dt: wr(w, &a.dt_bias)?,
                a: wr(w, &a.a)?,
                norm: wr(w, &a.norm)?,
                slot: n.0 - 1,
                zsig: a.z_sigmoid,
            })
        }
        (Mixer::Full(a), _) => {
            n.1 += 1;
            Mix::Full(FullW {
                q: wr(w, &a.wq)?,
                k: wr(w, &a.wk)?,
                v: wr(w, &a.wv)?,
                o: wr(w, &a.wo)?,
                qn: wr(w, &a.q_norm)?,
                kn: wr(w, &a.k_norm)?,
                slot: n.1 - 1,
                idx: idx_w(w, a)?,
            })
        }
        _ => return Err(VkError(format!("Schicht {}: Typ passt nicht", l.index))),
    })
}

fn idx_w(w: &Weights, a: &FullAttn) -> VkResult<Option<IdxW>> {
    Ok(match &a.indexer {
        Some(i) => Some(IdxW {
            qp: wr(w, &i.q_proj)?,
            kp: wr(w, &i.k_proj)?,
            qn: wr(w, &i.q_norm)?,
            kn: wr(w, &i.k_norm)?,
        }),
        None => None,
    })
}

/// Normen und MoE einer Schicht
pub(super) fn layer_w(w: &Weights, l: &LayerDesc, mix: Mix) -> VkResult<LayerW> {
    let f = &l.ffn;
    let need = |t: &Option<TensorRef>| -> VkResult<WRef> {
        match t {
            Some(t) => wr(w, t),
            None => Err(VkError("geteilter Experte fehlt".into())),
        }
    };
    Ok(LayerW {
        attn_norm: wr(w, &l.attn_norm)?,
        post_norm: wr(w, &l.post_attn_norm)?,
        mix,
        router: wr(w, &f.router)?,
        gate_exps: wr(w, &f.gate_exps)?,
        up_exps: wr(w, &f.up_exps)?,
        down_exps: wr(w, &f.down_exps)?,
        sh_gate: need(&f.shared_gate)?,
        sh_up: need(&f.shared_up)?,
        sh_down: need(&f.shared_down)?,
        sh_inp: need(&f.shared_gate_inp)?,
    })
}

impl GpuModel<'_> {
    /// HC-Mischer: Norm je Strom, Rang (SiLU, 1/hc), Gate, Mittel → `out` (nc Spalten); Einspeisung in lo.
    /// `post`: zuvor noch den Blockausgang x mit der Einspeisung dieses Mischers verteilen (ein Kern mit der Norm)
    #[allow(clippy::too_many_arguments)]
    fn rec_hc_mix(
        &self,
        rec: &mut Recorder,
        q: &Q4Gpu,
        h: &HcW,
        res: u64,
        nc: u32,
        out: u64,
        post: Option<&HcW>,
    ) -> VkResult<()> {
        let hb = &q.bufs;
        let rows = nc * q.hc;
        match post {
            Some(p) => {
                let dm = Self::hc_dims(q, p, nc);
                let x = self.b.act.x.addr;
                let (lo, y) = (hb.lo.addr, hb.hxn.addr);
                self.k
                    .hc_post_norm(rec, res, x, lo, h.norm.addr, y, dm, self.eps)?
            }
            None => self.k.rmsnorm_grouped(
                rec,
                res,
                D,
                h.norm.addr,
                q.hc,
                hb.hxn.addr,
                D,
                D,
                rows,
                self.eps,
            )?,
        }
        rec.barrier();
        self.rec_hc_rank(rec, q, h, nc)?;
        rec.barrier();
        self.rec_hc_gate(rec, q, h, nc, out)?;
        rec.barrier();
        Ok(())
    }

    /// Rang des HC-Mischers: lo = di·hxn, dann SiLU(f·lo) bzw. f·lo (im Matvec, sonst eigener Auftrag)
    fn rec_hc_rank(&self, rec: &mut Recorder, q: &Q4Gpu, h: &HcW, nc: u32) -> VkResult<()> {
        let (wd, hb) = (q.hc * D, &q.bufs);
        let dm = Self::hc_dims(q, h, nc);
        let f = 1.0 / q.hc as f32;
        if nc > MAXN && SeqKernels::has_mm(&h.di) {
            self.wide_mul(rec, &h.di, (hb.hxn.addr, wd), (hb.lo.addr, LS), nc)?;
            return self.k.hc(rec, HcOp::Act, hb.lo.addr, 0, 0, dm, f);
        }
        if SeqKernels::has_f(&h.di) && h.di.ty == GgmlType::Q8_0 && q.hc < 256 && h.lr < 65536 {
            // Rang-Aktivierung im Matvec (ein Auftrag und eine Barriere weniger je Mischer)
            let fl = 2 | (q.hc << 8) | (h.lr << 16);
            let rows = h.di.rows();
            self.s
                .matvec_f_flags(rec, &h.di, rows, hb.hxn.addr, wd, hb.lo.addr, LS, nc, fl)?;
        } else {
            self.mv(rec, &h.di, hb.hxn.addr, wd, None, hb.lo.addr, LS, nc, false)?;
            rec.barrier();
            self.k.hc(rec, HcOp::Act, hb.lo.addr, 0, 0, dm, f)?;
        }
        Ok(())
    }

    /// Gate des HC-Mischers und Mittel: out = f·Σ_s hxn·sigmoid(up·lo) (im Matvec, sonst eigener Auftrag)
    fn rec_hc_gate(
        &self,
        rec: &mut Recorder,
        q: &Q4Gpu,
        h: &HcW,
        nc: u32,
        out: u64,
    ) -> VkResult<()> {
        let (wd, hb) = (q.hc * D, &q.bufs);
        let dm = Self::hc_dims(q, h, nc);
        let f = 1.0 / q.hc as f32;
        let (lo, xn, g) = (hb.lo.addr, hb.hxn.addr, hb.gate.addr);
        if nc > MAXN && SeqKernels::has_mm(&h.up) {
            self.wide_mul(rec, &h.up, (lo, LS), (g, wd), nc)?;
            return self.k.hc(rec, HcOp::Pre, xn, g, out, dm, f);
        }
        if self.s.hc_mix_fits(&h.up, q.hc) {
            // Mischen im Matvec: die hc Zeilen eines i rechnet eine Subgruppe (kein Puffer g, eine Barriere weniger)
            let fl = 4 | (q.hc << 8);
            let rows = h.up.rows();
            self.s
                .matvec_f_aux(rec, &h.up, rows, lo, LS, out, D, nc, fl, xn)?;
        } else {
            self.mv(rec, &h.up, lo, LS, None, g, wd, nc, false)?;
            rec.barrier();
            self.k.hc(rec, HcOp::Pre, xn, g, out, dm, f)?;
        }
        Ok(())
    }

    fn hc_dims(q: &Q4Gpu, h: &HcW, n: u32) -> HcDims {
        HcDims {
            n,
            d: D,
            hc: q.hc,
            lr: h.lr,
            ls: LS,
        }
    }

    /// Blockausgang x auf die Stroeme verteilen (Einspeisung des letzten Mischers in lo)
    fn rec_hc_post(&self, rec: &mut Recorder, q: &Q4Gpu, h: &HcW, n: u32) -> VkResult<()> {
        let hb = &q.bufs;
        let dm = Self::hc_dims(q, h, n);
        self.k.hc(
            rec,
            HcOp::Post,
            self.b.act.x.addr,
            hb.lo.addr,
            hb.res.addr,
            dm,
            0.0,
        )?;
        rec.barrier();
        Ok(())
    }

    /// Block von n Spalten fuer Qwen4 (wie `record_block`)
    pub(crate) fn record_block_q4(&self, rec: &mut Recorder, key: Key) -> VkResult<()> {
        let q = self
            .io
            .q4
            .as_ref()
            .ok_or_else(|| VkError("kein Qwen4".into()))?;
        let snap = key.adv & ADV_SNAP != 0;
        if snap && key.n > SNAPN {
            return Err(VkError(format!(
                "Zustandssicherung nur fuer <= {SNAPN} Spalten"
            )));
        }
        self.rec_q4_rows(rec, q, key.n)?;
        self.rec_q4_layers(rec, q, 0..self.layers.len(), key.n, snap)?;
        self.rec_q4_end(rec, q, key)
    }

    /// Die Schichten `part` eines Blocks. Die Einspeisung des MoE verschmilzt mit der Norm des naechsten Mischers
    /// (auch ueber einen Teil hinweg: sie liegt bis dahin in lo)
    pub(super) fn rec_q4_layers(
        &self,
        rec: &mut Recorder,
        q: &Q4Gpu,
        part: Range<usize>,
        n: u32,
        snap: bool,
    ) -> VkResult<()> {
        let pos = self.b.io.st.addr;
        let mut pend = part.start.checked_sub(1).map(|i| &q.layers[i].1);
        for i in part {
            let (l, lw) = (&self.layers[i], &q.layers[i]);
            self.rec_q4_layer(rec, q, l, lw, n, pend, pos, snap)?;
            pend = Some(&lw.1);
        }
        Ok(())
    }

    /// Was nach den Schichten kommt: letzte Einspeisung, Endzustaende, Ausgabekopf, Schrittzaehler
    pub(super) fn rec_q4_end(&self, rec: &mut Recorder, q: &Q4Gpu, key: Key) -> VkResult<()> {
        if let Some(lw) = q.layers.last() {
            self.rec_hc_post(rec, q, &lw.1, key.n)?;
        }
        if key.adv & ADV_HM != 0 {
            // breiter Endzustand aller Spalten: Eingang h des MTP-Blocks
            let size = key.n as u64 * (q.hc * D) as u64 * 4;
            let reg = [CopyRegion {
                src_offset: 0,
                dst_offset: 0,
                size,
            }];
            rec.copy(&q.bufs.res, &self.b.act.hm, &reg)?;
            rec.barrier();
        }
        self.rec_q4_head(rec, q, key)?;
        if key.adv & ADV_SKIP == 0 {
            let b = &self.b;
            rec.mark("Schrittzaehler");
            self.s.advance(
                rec,
                b.io.st.addr,
                b.io.tok.addr,
                b.io.out_ids.addr,
                b.io.acc.addr,
                key.n,
                key.adv & 3,
            )?;
            rec.barrier();
        }
        Ok(())
    }

    /// Eine Schicht: N-Gramm-Einbettung, Mischer mit HC, MoE mit HC. `pend`: Einspeisung der vorigen Schicht
    /// steht noch aus; die eigene des MoE bleibt fuer die naechste Schicht offen. `pos`: Adresse der Position,
    /// `snap`: Zustaende je Spalte sichern (Spekulation).
    #[allow(clippy::too_many_arguments)]
    fn rec_q4_layer(
        &self,
        rec: &mut Recorder,
        q: &Q4Gpu,
        l: &LayerW,
        lw: &LayerHc,
        n: u32,
        mut pend: Option<&HcW>,
        pos: u64,
        snap: bool,
    ) -> VkResult<()> {
        let (b, (ha, hf, ple)) = (&self.b, lw);
        let xbytes = n as u64 * D as u64 * 4;
        if let Some(p) = ple {
            if let Some(h) = pend.take() {
                self.rec_hc_post(rec, q, h, n)?;
            }
            self.rec_ple(rec, q, p, n, snap)?;
        }
        rec.mark("HC");
        let res = q.bufs.res.addr;
        self.rec_hc_mix(rec, q, ha, res, n, b.act.xn.addr, pend)?;
        rec.fill(&b.act.x, 0, xbytes, 0);
        rec.barrier();
        match &l.mix {
            _ if n > MAXN => self.wide_mix(rec, l, n, pos)?,
            Mix::Lin(m) => self.rec_lin(rec, m, None, n, snap)?,
            Mix::Full(m) => {
                let mask = self.rec_mask(rec, m, n, pos)?;
                self.rec_full(rec, m, None, n, pos, mask)?
            }
        }
        rec.barrier();
        rec.mark("HC");
        self.rec_hc_mix(rec, q, hf, res, n, b.act.xn.addr, Some(ha))?;
        rec.fill(&b.act.x, 0, xbytes, 0);
        rec.barrier();
        match n > MAXN {
            true => self.wide_moe(rec, l, n),
            false => self.rec_moe(rec, l, n),
        }
    }

    /// Auswahlmaske einer vollen Schicht (Adresse, Woerter je Spalte); (0, 0): dicht
    pub(super) fn rec_mask(
        &self,
        rec: &mut Recorder,
        m: &FullW,
        n: u32,
        pos: u64,
    ) -> VkResult<(u64, u32)> {
        let qsa = self.io.q4.as_ref().and_then(|q| q.qsa.as_ref());
        match (qsa, &m.idx) {
            (Some(qs), Some(ix)) => self.rec_qsa(rec, qs, ix, m.slot, n, pos),
            _ => Ok((0, 0)),
        }
    }

    /// Letzter Mischer (Ausgangsnorm), Logits, Argmax der gewuenschten Spalten
    fn rec_q4_head(&self, rec: &mut Recorder, q: &Q4Gpu, key: Key) -> VkResult<()> {
        let b = &self.b;
        let (c0, nc) = match key.out {
            Out::None => return Ok(()),
            Out::Last => (key.n - 1, 1),
            Out::All => (0, key.n),
        };
        rec.mark("Ausgabekopf + Argmax");
        let ra = q.bufs.res.addr + (c0 * q.hc * D) as u64 * 4;
        self.rec_hc_mix(rec, q, &q.head, ra, nc, b.act.xn.addr, None)?;
        self.head_matvec(rec, &self.output, None, nc, self.n_vocab)?;
        rec.barrier();
        let dst = if key.adv & ADV_VOUT != 0 {
            b.io.vout.addr
        } else {
            b.io.tok.addr
        };
        let nv = self.n_vocab;
        self.k
            .argmax(rec, b.io.logits.addr, nv, nv, nc, b.io.scratch.addr, dst)?;
        rec.barrier();
        Ok(())
    }
}
