//! MoE-Teil einer Schicht: Router, geteilter Experte, Experten (f32-x, gruppiert oder 8-Bit-x).
//! Reihenfolge der Dispatches und Barrieren wie zuvor in einer Funktion.

use super::layer::LayerW;
use super::{moe_grouped, GpuModel, D};
use crate::vk::{EltOp, QAct, Recorder, VkError, VkResult};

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
        rec.mark("Router + geteilter Experte gate/up");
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
        self.rec_router_sigmoid(rec, l, n)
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
