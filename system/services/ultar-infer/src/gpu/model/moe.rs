//! MoE-Teil einer Schicht: Router, geteilter Experte, Experten (f32-x, gruppiert oder 8-Bit-x).
//! Reihenfolge der Dispatches und Barrieren wie zuvor in einer Funktion.

use super::layer::LayerW;
use super::{moe_grouped, GpuModel, D};
use crate::vk::{EltOp, QAct, Recorder, VkError, VkResult};

/// Zeilen des geteilten Experten (gate/up) bzw. Eingangslaenge seines down
const SH_FF: u64 = 512;
/// Abstand von up hinter gate im Puffer h (Bytes): MAXN Spalten zu SH_FF f32
const SH_UP: u64 = super::MAXN as u64 * SH_FF * 4;

impl GpuModel<'_> {
    /// MoE mit f32-Aktivierungen; Residuum direkt in x (mit Barriere am Ende)
    pub(super) fn rec_moe(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        self.rec_moe_router(rec, l, n)?;
        rec.barrier();
        // geteilter Experte down addiert direkt in x (parallel zu gate+up der Experten, die nur xn lesen)
        rec.mark("MoE gate+up (+ geteilter Experte down)");
        if moe_grouped() {
            return self.rec_moe_grouped(rec, l, n);
        }
        if self.shared_f(l) {
            return self.rec_moe_experts_f(rec, l, n);
        }
        k.moe_gate_up(
            rec,
            &l.gate_exps,
            &l.up_exps,
            b.act.xn.addr,
            D,
            b.moe.ids.addr,
            8,
            b.moe.h.addr,
            n,
        )?;
        k.moe_down(
            rec,
            &l.sh_down,
            b.moe.hs.addr,
            b.moe.zero.addr,
            b.moe.wsh.addr,
            1,
            b.act.x.addr,
            D,
            n,
            true,
        )?;
        rec.barrier();
        rec.mark("MoE down");
        k.moe_down(
            rec,
            &l.down_exps,
            b.moe.h.addr,
            b.moe.ids.addr,
            b.moe.wts.addr,
            8,
            b.act.x.addr,
            D,
            n,
            true,
        )?;
        rec.barrier();
        Ok(())
    }

    /// Norm vor dem MoE, gate/up des geteilten Experten, sein Gate, Router (Top-8) und sigmoid(Gate)
    fn rec_moe_router(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let (k, b, eps) = (&self.k, &self.b, self.eps);
        // Qwen4: der HC-Mischer hat die Eingabe schon nach xn geschrieben
        if self.io.q4.is_none() {
            k.rmsnorm(
                rec,
                b.act.x.addr,
                D,
                Some((l.post_norm.addr, D)),
                b.act.xn.addr,
                D,
                D,
                n,
                eps,
            )?;
            rec.barrier();
        }
        rec.mark("Router + geteilter Experte gate/up");
        let shf = self.shared_f(l);
        self.rec_shared_gate_up(rec, l, n, shf)?;
        k.matvec_ex(
            rec,
            &l.sh_inp,
            1,
            b.act.xn.addr,
            D,
            b.moe.gs.addr,
            1,
            n,
            false,
        )?;
        self.rec_router_sigmoid(rec, l, n)?;
        if shf {
            self.rec_shared_silu(rec, n)?;
        }
        Ok(())
    }

    /// gate/up des geteilten Experten: ueber `matvec_f` nach h[c][0..512] und h + SH_UP (h ist bis zu den Experten
    /// frei; SiluMul nach der Barriere), sonst als MoE mit einem Platz je Spalte
    fn rec_shared_gate_up(
        &self,
        rec: &mut Recorder,
        l: &LayerW,
        n: u32,
        shf: bool,
    ) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        if shf {
            let xn = b.act.xn.addr;
            self.s.matvec_f(
                rec,
                &l.sh_gate,
                SH_FF,
                xn,
                D,
                b.moe.h.addr,
                SH_FF as u32,
                n,
                false,
            )?;
            self.s.matvec_f(
                rec,
                &l.sh_up,
                SH_FF,
                xn,
                D,
                b.moe.h.addr + SH_UP,
                SH_FF as u32,
                n,
                false,
            )?;
        } else {
            k.moe_gate_up(
                rec,
                &l.sh_gate,
                &l.sh_up,
                b.act.xn.addr,
                D,
                b.moe.zero.addr,
                1,
                b.moe.hs.addr,
                n,
            )?;
        }
        Ok(())
    }

    /// SiluMul des geteilten Experten (Weg `matvec_f`): h × h + SH_UP → hs
    fn rec_shared_silu(&self, rec: &mut Recorder, n: u32) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        let h = b.moe.h.addr;
        let f = SH_FF as u32;
        k.eltwise(
            rec,
            EltOp::SiluMul,
            h,
            f,
            h + SH_UP,
            f,
            1,
            b.moe.hs.addr,
            f,
            f,
            n,
            0.0,
        )?;
        Ok(())
    }

    /// Geteilter Experte ueber `matvec_f` (Q8_0, exakt, Gewicht einmal fuer alle Spalten) und Experten-down mit
    /// dem geteilten Beitrag im selben Kern (`moe_down_ex`) – nur wenn alle Formate passen (5.1g Tempo).
    /// `ULTAR_SHF=0` schaltet auf den alten Weg (geteilter Experte als MoE mit einem Platz je Spalte).
    pub(super) fn shared_f(&self, l: &LayerW) -> bool {
        use crate::vk::{kernels_seq::SeqKernels, Kernels};
        !self.opts.q8moe
            && std::env::var("ULTAR_SHF").map_or(true, |v| v != "0")
            && SeqKernels::has_f(&l.sh_gate)
            && SeqKernels::has_f(&l.sh_up)
            && SeqKernels::has_f(&l.sh_down)
            && l.sh_gate.ne[1] == SH_FF
            && l.sh_down.ne[0] == SH_FF
            && Kernels::moef_on(l.down_exps.ty)
    }

    /// Experten gate+up und down des geteilten Experten (ohne Gewicht nach ysh), Barriere, Experten-down
    /// plus sigmoid-Gewicht · ysh in einem Kern; Residuum direkt in x (mit Barriere am Ende)
    fn rec_moe_experts_f(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        k.moe_gate_up(
            rec,
            &l.gate_exps,
            &l.up_exps,
            b.act.xn.addr,
            D,
            b.moe.ids.addr,
            8,
            b.moe.h.addr,
            n,
        )?;
        let f = SH_FF as u32;
        self.s.matvec_f(
            rec,
            &l.sh_down,
            D as u64,
            b.moe.hs.addr,
            f,
            b.moe.ysh.addr,
            D,
            n,
            false,
        )?;
        rec.barrier();
        rec.mark("MoE down");
        k.moe_down_ex(
            rec,
            &l.down_exps,
            b.moe.h.addr,
            b.moe.ids.addr,
            b.moe.wts.addr,
            8,
            b.act.x.addr,
            D,
            n,
            true,
            Some((b.moe.ysh.addr, b.moe.wsh.addr)),
        )?;
        rec.barrier();
        Ok(())
    }

    /// Router: Matvec, Barriere, Top-8; sigmoid(Gate des geteilten Experten) im selben Abschnitt wie Top-8
    fn rec_router_sigmoid(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        k.router(
            rec,
            &l.router,
            b.act.xn.addr,
            D,
            b.moe.rl.addr,
            b.moe.ids.addr,
            b.moe.wts.addr,
            8,
            n,
            true,
        )?;
        k.eltwise(
            rec,
            EltOp::Sigmoid,
            b.moe.gs.addr,
            1,
            0,
            0,
            0,
            b.moe.wsh.addr,
            1,
            1,
            n,
            0.0,
        )?;
        Ok(())
    }

    /// Versuch `ULTAR_MOEG=1`: Experten je Spaltenblock nur einmal lesen (gruppiert, f32, Ergebnis je Spalte
    /// unabhaengig vom Block); mit Barriere am Ende
    fn rec_moe_grouped(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        k.moe_down(
            rec,
            &l.sh_down,
            b.moe.hs.addr,
            b.moe.zero.addr,
            b.moe.wsh.addr,
            1,
            b.act.x.addr,
            D,
            n,
            true,
        )?;
        self.s.moe_grouped(
            rec,
            &l.gate_exps,
            &l.up_exps,
            &l.down_exps,
            b.act.xn.addr,
            D,
            b.moe.ids.addr,
            b.moe.wts.addr,
            8,
            b.act.x.addr,
            D,
            n,
            true,
            b.moe.grp.addr,
            b.moe.hg.addr,
            b.moe.pp.addr,
        )?;
        rec.barrier();
        Ok(())
    }

    /// MoE-Teil mit 8-Bit-Aktivierungen (Kerne von Agent D: Experten-Dedup bei N > 1, Residuum direkt in x).
    /// Router bleibt f32 (Auswahl der Experten exakt wie im f32-Weg).
    pub(super) fn rec_moe_q(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        let qn = self
            .norm_q(rec, b.act.x.addr, l.post_norm.addr, n, true)?
            .ok_or_else(|| VkError("8-Bit-Norm ohne Ergebnis".into()))?;
        rec.mark("Router + geteilter Experte gate/up");
        k.router(
            rec,
            &l.router,
            b.act.xn.addr,
            D,
            b.moe.rl.addr,
            b.moe.ids.addr,
            b.moe.wts.addr,
            8,
            n,
            true,
        )?;
        k.moe_gate_up_q(
            rec,
            &l.sh_gate,
            &l.sh_up,
            &qn,
            b.moe.zero.addr,
            1,
            b.moe.hs.addr,
        )?;
        k.matvec_ex(
            rec,
            &l.sh_inp,
            1,
            b.act.xn.addr,
            D,
            b.moe.gs.addr,
            1,
            n,
            false,
        )?;
        rec.barrier();
        self.rec_moe_q_experts(rec, l, n, &qn)
    }

    /// Experten-Teil des 8-Bit-MoE: gate/up der Experten, Quantisierung, down (geteilt und Experten)
    fn rec_moe_q_experts(&self, rec: &mut Recorder, l: &LayerW, n: u32, qn: &QAct) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        rec.mark("MoE gate+up (+ geteilter Experte down)");
        k.moe_gate_up_q(
            rec,
            &l.gate_exps,
            &l.up_exps,
            qn,
            b.moe.ids.addr,
            8,
            b.moe.h.addr,
        )?;
        let qhs = k.quantize_x(rec, b.moe.hs.addr, 512, 512, n, b.moe.qhs.addr)?;
        rec.barrier();
        rec.mark("MoE down (+ geteilter Experte)");
        let qh = k.quantize_x(rec, b.moe.h.addr, 512, 512, 8 * n, b.moe.qh.addr)?;
        k.matvec_q_gated(
            rec,
            &l.sh_down,
            l.sh_down.rows(),
            &qhs,
            b.act.x.addr,
            D,
            b.moe.gs.addr,
        )?;
        rec.barrier();
        rec.mark("MoE down");
        k.moe_down_q(
            rec,
            &l.down_exps,
            &qh,
            b.moe.ids.addr,
            b.moe.wts.addr,
            8,
            b.act.x.addr,
            D,
            n,
            true,
        )?;
        rec.barrier();
        Ok(())
    }
}
