//! Sequenz-Kerne (Agent C): Zustandsbehaftete Teile eines Decode-/Prefill-Schritts, die innerhalb eines
//! Blocks Token fuer Token laufen – Conv1d, Gated-DeltaNet-Schritt, gated RMSNorm, Attention-Vorbereitung
//! (Norm, RoPE, KV-Cache), Attention mit geteilter Softmax, Schrittzaehler.
//!
//! Alles, was sich je Token aendert (Position, KV-Laenge), lesen die Kerne aus einem Geraetepuffer (`pos`),
//! damit derselbe aufgezeichnete Befehlspuffer beliebig oft abgeschickt werden kann.
//! Abmessungen von qwen35moe sind in den Shadern fest (DeltaNet 16/32 Koepfe à 128, Attention-Kopf 256).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use super::cmd::{Push, Recorder};
use super::ctx::{Ctx, Dev, VkResult};
use super::pipeline::Kernel;
use super::verr;

type Key = (&'static str, u32, u32, Vec<u32>);

/// Positionen je Attention-Abschnitt (geteilte Softmax)
pub const ATTN_CHUNK: u32 = 128;

pub struct SeqKernels {
    dev: Arc<Dev>,
    cache: RefCell<HashMap<Key, Rc<Kernel>>>,
    /// Zeilen je Subgruppe im DeltaNet-Kern (`ULTAR_DN_RJ`, Standard 2)
    pub dn_rj: u32,
    /// KV-Cache in f32 statt f16 (2x Speicher, genauer)
    pub kv32: bool,
    /// Zeilen je Lane-Gruppe im mvf-Kern
    pub mvf_r: u32,
    /// Spalten je mvf-Dispatch
    pub mvf_maxc: u32,
}

impl SeqKernels {
    pub fn new(ctx: &Ctx) -> VkResult<SeqKernels> {
        let i = ctx.info();
        if i.subgroup_min > 16 || i.subgroup_max < 16 {
            return verr("Sequenz-Kerne brauchen Subgruppen der Groesse 16");
        }
        let dn_rj = std::env::var("ULTAR_DN_RJ")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(2u32)
            .clamp(1, 8);
        Ok(SeqKernels {
            dev: ctx.dev.clone(),
            cache: RefCell::new(HashMap::new()),
            dn_rj,
            kv32: false,
            mvf_r: 1,
            mvf_maxc: 8,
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

    /// Kausale Conv1d (Kern 4) + SiLU ueber `ncols` Spalten nacheinander; Zustand f32 [ch][3].
    /// `hist` != 0: Zustand nach jeder Spalte nach hist[c][ch][3].
    #[allow(clippy::too_many_arguments)]
    pub fn conv_step(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        w: u64,
        state: u64,
        y: u64,
        y_stride: u32,
        hist: u64,
        ch: u32,
        ncols: u32,
    ) -> VkResult<()> {
        let local = 256;
        let k = self.get("conv_step", local, 0, &[], 56)?;
        let p = Push::new()
            .u64(x)
            .u64(w)
            .u64(state)
            .u64(y)
            .u64(hist)
            .u32(ch)
            .u32(ncols)
            .u32(x_stride)
            .u32(y_stride);
        rec.dispatch(&k, [ch.div_ceil(local), 1, 1], &p);
        Ok(())
    }

    /// Gated-DeltaNet-Schritt (32 v-Koepfe, 16 k-Koepfe, 128 Dimensionen) ueber `ncols` Spalten.
    /// u = [q | k | v] nach Conv, a/b = alpha/beta roh (Abstand `ab_stride`), Ausgabe o roh.
    #[allow(clippy::too_many_arguments)]
    pub fn dn_step(
        &self,
        rec: &mut Recorder,
        u: u64,
        u_stride: u32,
        a: u64,
        b: u64,
        ab_stride: u32,
        dt: u64,
        a_log: u64,
        state: u64,
        o: u64,
        o_stride: u32,
        hist: u64,
        ncols: u32,
        eps: f32,
    ) -> VkResult<()> {
        let nsg = 8;
        let rj = self.dn_rj;
        if 128 % (nsg * rj) != 0 {
            return verr("ULTAR_DN_RJ muss 128 / 8 teilen");
        }
        let k = self.get("dn_step", 16 * nsg, 16, &[rj], 84)?;
        let p = Push::new()
            .u64(u)
            .u64(a)
            .u64(b)
            .u64(dt)
            .u64(a_log)
            .u64(state)
            .u64(o)
            .u64(hist)
            .u32(ncols)
            .u32(u_stride)
            .u32(ab_stride)
            .u32(o_stride)
            .f32(eps);
        rec.dispatch(&k, [32 * 128 / (nsg * rj), 1, 1], &p);
        Ok(())
    }

    /// Gated RMSNorm je Kopf (Kopfgroesse 128): y = RMSNorm(x)·w·silu(z); darf an Ort und Stelle rechnen.
    #[allow(clippy::too_many_arguments)]
    pub fn gated_norm(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        z: u64,
        z_stride: u32,
        w: u64,
        y: u64,
        y_stride: u32,
        heads: u32,
        ncols: u32,
        eps: f32,
    ) -> VkResult<()> {
        let k = self.get("dn_gnorm", 128, 16, &[], 56)?;
        let rows = heads * ncols;
        let p = Push::new()
            .u64(x)
            .u64(z)
            .u64(w)
            .u64(y)
            .u32(heads)
            .u32(rows)
            .u32(x_stride)
            .u32(z_stride)
            .u32(y_stride)
            .f32(eps);
        rec.dispatch(&k, [rows, 1, 1], &p);
        Ok(())
    }

    /// Attention-Vorbereitung: Query/Key RMSNorm je Kopf + RoPE NEOX (Tabelle), Key/Value → KV-Cache f16 bei
    /// Position pos[0]+c, Query → `qout` f32 [c][nh][256].
    #[allow(clippy::too_many_arguments)]
    pub fn attn_prep(
        &self,
        rec: &mut Recorder,
        qg: u64,
        qg_stride: u32,
        k: u64,
        v: u64,
        kv_stride: u32,
        qn: u64,
        kn: u64,
        rope: u64,
        pos: u64,
        qout: u64,
        kc: u64,
        vc: u64,
        nh: u32,
        nkv: u32,
        n_rot: u32,
        ncols: u32,
        eps: f32,
    ) -> VkResult<()> {
        let kern = self.get("attn_prep", 256, 16, &[self.kv32 as u32], 104)?;
        let p = Push::new()
            .u64(qg)
            .u64(k)
            .u64(v)
            .u64(qn)
            .u64(kn)
            .u64(rope)
            .u64(pos)
            .u64(qout)
            .u64(kc)
            .u64(vc)
            .u32(nh)
            .u32(nkv)
            .u32(qg_stride)
            .u32(kv_stride)
            .u32(n_rot)
            .f32(eps);
        rec.dispatch(&kern, [nh + nkv, ncols, 1], &p);
        Ok(())
    }

    /// Bytes des Zwischenpuffers der Attention fuer `ncols` Spalten
    pub fn attn_part_bytes(nh: u32, max_chunks: u32, ncols: u32) -> u64 {
        ncols as u64 * max_chunks as u64 * nh as u64 * 258 * 4
    }

    /// Volle Attention (Kopf 256, GQA nh/nkv) fuer `ncols` Spalten: geteilte Softmax ueber Abschnitte,
    /// Zusammenfuehrung mit sigmoid(Gate) → out [c][nh·256]. Zwei Dispatches, Barriere dazwischen.
    #[allow(clippy::too_many_arguments)]
    pub fn attn(
        &self,
        rec: &mut Recorder,
        q: u64,
        kc: u64,
        vc: u64,
        pos: u64,
        part: u64,
        qg: u64,
        qg_stride: u32,
        out: u64,
        out_stride: u32,
        nh: u32,
        nkv: u32,
        max_chunks: u32,
        ncols: u32,
    ) -> VkResult<()> {
        let g = nh / nkv;
        let k1 = self.get("attn_part", 256, 16, &[ATTN_CHUNK, g, self.kv32 as u32], 52)?;
        let p1 = Push::new()
            .u64(q)
            .u64(kc)
            .u64(vc)
            .u64(pos)
            .u64(part)
            .u32(nkv)
            .u32(max_chunks)
            .f32(1.0 / 16.0);
        rec.dispatch(&k1, [max_chunks, nkv, ncols], &p1);
        rec.barrier();
        let k2 = self.get("attn_reduce", 256, 16, &[], 52)?;
        let p2 = Push::new()
            .u64(part)
            .u64(pos)
            .u64(qg)
            .u64(out)
            .u32(nh)
            .u32(max_chunks)
            .u32(ATTN_CHUNK)
            .u32(qg_stride)
            .u32(out_stride);
        rec.dispatch(&k2, [nh, ncols, 1], &p2);
        Ok(())
    }

    /// Kann `matvec_f` diese Matrix? (Q8_0, K Vielfaches von 64)
    pub fn has_f(w: &super::weights::WRef) -> bool {
        w.ty == crate::quant::GgmlType::Q8_0
            && w.ne[0].is_multiple_of(64)
            && std::env::var("ULTAR_MVF_OFF").is_err()
    }

    /// Matvec Q8_0 × f32-x (exakt): y[c] (+)= W·x[c] fuer m Zeilen, ncols Spalten (je Dispatch bis 8).
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_f(
        &self,
        rec: &mut Recorder,
        w: &super::weights::WRef,
        m: u64,
        x: u64,
        x_stride: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        if !Self::has_f(w) {
            return verr(format!(
                "matvec_f: {:?} K={} nicht unterstuetzt",
                w.ty, w.ne[0]
            ));
        }
        let kx = w.ne[0] as u32;
        let MvfParams {
            lmax,
            slots,
            nsg,
            r,
            maxc,
        } = self.mvf_params(kx);
        let mut c0 = 0;
        while c0 < ncols {
            let n = maxc.min(ncols - c0);
            let k = self.get("mvf_q8_0", 16 * nsg, 16, &[n, r, kx, lmax], 44)?;
            let p = Push::new()
                .u64(w.addr)
                .u64(x + c0 as u64 * x_stride as u64 * 4)
                .u64(y + c0 as u64 * y_stride as u64 * 4)
                .u32(m as u32)
                .u32(w.row_bytes as u32)
                .u32(x_stride)
                .u32(y_stride)
                .u32(accumulate as u32);
            let groups = m.div_ceil((slots * nsg * r) as u64);
            let mx = 65535u64;
            let grid = if groups <= mx {
                [groups as u32, 1, 1]
            } else {
                [mx as u32, groups.div_ceil(mx) as u32, 1]
            };
            rec.dispatch(&k, grid, &p);
            c0 += n;
        }
        Ok(())
    }

    /// Aufteilung von `matvec_f` fuer K = kx (Umgebung `ULTAR_MVF_L|NSG|R|MAXC` ueberschreibt)
    fn mvf_params(&self, kx: u32) -> MvfParams {
        let env = |k: &str| std::env::var(k).ok().and_then(|s| s.parse::<u32>().ok());
        let u = kx / 64;
        // wie im Kern: kleinste Zweierpotenz >= Einheiten je Zeile, hoechstens Subgruppe
        let lmax: u32 = env("ULTAR_MVF_L")
            .unwrap_or(8u32)
            .clamp(1, 16)
            .next_power_of_two(); // gemessen: 8 knapp vor 16 und 4
        let lpr = if u >= lmax {
            lmax
        } else {
            u.next_power_of_two()
        };
        MvfParams {
            lmax,
            slots: 16 / lpr,
            nsg: env("ULTAR_MVF_NSG").unwrap_or(4u32).clamp(1, 16),
            // Zeilen je Lane-Gruppe (x-Ladezugriffe werden fuer R Zeilen genutzt), `ULTAR_MVF_R`
            r: env("ULTAR_MVF_R").unwrap_or(self.mvf_r).clamp(1, 4),
            maxc: env("ULTAR_MVF_MAXC").unwrap_or(self.mvf_maxc).clamp(1, 8),
        }
    }

    /// Bytes der Hilfspuffer von `moe_grouped` (grp, hg, p) fuer n_used Plaetze und Ausgangslaenge m
    pub fn moe_grouped_bytes(n_used: u32, k_ff: u32, m: u32) -> (u64, u64, u64) {
        let u = 8 * n_used as u64;
        (
            4 * (256 + u * n_used as u64 + 64),
            u * 8 * k_ff as u64 * 4,
            u * 8 * m as u64 * 4,
        )
    }

    fn fmt(ty: crate::quant::GgmlType) -> VkResult<&'static str> {
        use crate::quant::GgmlType as T;
        Ok(match ty {
            T::Q4K => "q4_k",
            T::Q5K => "q5_k",
            T::Q6K => "q6_k",
            T::Q8_0 => "q8_0",
            _ => return verr(format!("moe_grouped: Format {ty:?} fehlt")),
        })
    }

    /// MoE mit f32-x, gruppiert nach Experten (Agent C): jeder in einem Block von bis zu 8 Spalten gewaehlte
    /// Experte wird einmal gelesen und fuer alle Spalten gerechnet (je Spalte gleiche Rechnung wie bei einer
    /// Spalte → Ergebnis haengt nicht von den anderen Spalten ab). y[c] (+)= Σ_s wts[c][s]·down(silu(gate·x)⊙up·x).
    /// Setzt intern Barrieren, am Ende keine.
    #[allow(clippy::too_many_arguments)]
    pub fn moe_grouped(
        &self,
        rec: &mut Recorder,
        gate: &super::weights::WRef,
        up: &super::weights::WRef,
        down: &super::weights::WRef,
        x: u64,
        x_stride: u32,
        ids: u64,
        wts: u64,
        n_used: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
        grp: u64,
        hg: u64,
        p: u64,
    ) -> VkResult<()> {
        let (gname, dname) = (Self::fmt(gate.ty)?, Self::fmt(down.ty)?);
        let names = |part: &str, f: &str| -> &'static str {
            thread_local!(static N: RefCell<HashMap<String, &'static str>> = RefCell::new(HashMap::new()));
            let s = format!("moeg_{part}_{f}");
            N.with(|n| {
                *n.borrow_mut()
                    .entry(s.clone())
                    .or_insert_with(|| Box::leak(s.into_boxed_str()))
            })
        };
        let a = MoegArgs {
            gate,
            up,
            down,
            kg: names("gate_up", gname),
            kd: names("down", dname),
            x,
            x_stride,
            ids,
            wts,
            n_used,
            y,
            y_stride,
            accumulate,
            aux: [grp, hg, p],
        };
        let mut c0 = 0;
        while c0 < ncols {
            let n = 8.min(ncols - c0);
            if c0 > 0 {
                rec.barrier();
            }
            self.moe_grouped_block(rec, &a, c0, n)?;
            c0 += n;
        }
        Ok(())
    }

    /// Ein Block von `moe_grouped` (Spalten c0..c0+n, n ≤ 8): Gruppen, gate·up, down, Zusammenfassen
    fn moe_grouped_block(&self, rec: &mut Recorder, a: &MoegArgs, c0: u32, n: u32) -> VkResult<()> {
        let MoegArgs {
            gate,
            up,
            kg,
            x,
            x_stride,
            ids,
            n_used,
            aux: [grp, hg, _],
            ..
        } = *a;
        let (k_in, m_ff) = (gate.ne[0] as u32, gate.ne[1] as u32);
        let nsg = 4u32;
        let kgr = self.get("moeg_group", 16, 0, &[], 24)?;
        rec.dispatch(
            &kgr,
            [1, 1, 1],
            &Push::new()
                .u64(ids + (c0 * n_used) as u64 * 4)
                .u64(grp)
                .u32(n)
                .u32(n_used),
        );
        rec.barrier();
        let k1 = self.get(kg, 16 * nsg, 16, &[n, 2], 64)?;
        let p1 = Push::new()
            .u64(gate.addr)
            .u64(up.addr)
            .u64(x + (c0 * x_stride) as u64 * 4)
            .u64(grp)
            .u64(hg)
            .u64(gate.expert_stride())
            .u32(k_in)
            .u32(m_ff)
            .u32(gate.row_bytes as u32)
            .u32(x_stride);
        rec.dispatch(&k1, [m_ff.div_ceil(nsg), n * n_used, 1], &p1);
        rec.barrier();
        self.moe_grouped_down(rec, a, c0, n)
    }

    /// Zweite Hälfte eines `moe_grouped`-Blocks: down je Gruppe, dann gewichtet zusammenfassen
    fn moe_grouped_down(&self, rec: &mut Recorder, a: &MoegArgs, c0: u32, n: u32) -> VkResult<()> {
        let MoegArgs {
            gate,
            down,
            kd,
            wts,
            n_used,
            y,
            y_stride,
            accumulate,
            aux: [grp, hg, p],
            ..
        } = *a;
        let (m_ff, m_out) = (gate.ne[1] as u32, down.ne[1] as u32);
        let nsg = 4u32;
        let k2 = self.get(kd, 16 * nsg, 16, &[n, 1], 52)?;
        let p2 = Push::new()
            .u64(down.addr)
            .u64(hg)
            .u64(grp)
            .u64(p)
            .u64(down.expert_stride())
            .u32(m_ff)
            .u32(m_out)
            .u32(down.row_bytes as u32);
        rec.dispatch(&k2, [m_out.div_ceil(nsg), n * n_used, 1], &p2);
        rec.barrier();
        let k3 = self.get("moeg_combine", 256, 0, &[], 52)?;
        let p3 = Push::new()
            .u64(p)
            .u64(grp)
            .u64(wts + (c0 * n_used) as u64 * 4)
            .u64(y + (c0 * y_stride) as u64 * 4)
            .u32(m_out)
            .u32(n)
            .u32(n_used)
            .u32(y_stride)
            .u32(accumulate as u32);
        rec.dispatch(&k3, [m_out.div_ceil(256), n, 1], &p3);
        Ok(())
    }

    /// v[0] = table[v[0]] (Index im Teilvokabular → Token-ID)
    pub fn map_id(&self, rec: &mut Recorder, v: u64, table: u64) -> VkResult<()> {
        let k = self.get("map_id", 16, 0, &[], 16)?;
        rec.dispatch(&k, [1, 1, 1], &Push::new().u64(v).u64(table));
        Ok(())
    }

    /// Schrittzaehler: st[0] += n (Bit1: n aus acc[0]); Bit0: out[st[1]++] = tok[0]
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &self,
        rec: &mut Recorder,
        st: u64,
        tok: u64,
        out: u64,
        acc: u64,
        n: u32,
        flags: u32,
    ) -> VkResult<()> {
        let k = self.get("seq_advance", 16, 0, &[], 40)?;
        let p = Push::new()
            .u64(st)
            .u64(tok)
            .u64(out)
            .u64(acc)
            .u32(n)
            .u32(flags);
        rec.dispatch(&k, [1, 1, 1], &p);
        Ok(())
    }
}

/// Aufteilung von `matvec_f`
struct MvfParams {
    lmax: u32,
    slots: u32,
    nsg: u32,
    r: u32,
    maxc: u32,
}

/// Argumente von `moe_grouped` (fuer die Bloecke zu 8 Spalten)
#[derive(Clone, Copy)]
struct MoegArgs<'a> {
    gate: &'a super::weights::WRef,
    up: &'a super::weights::WRef,
    down: &'a super::weights::WRef,
    kg: &'static str,
    kd: &'static str,
    x: u64,
    x_stride: u32,
    ids: u64,
    wts: u64,
    n_used: u32,
    y: u64,
    y_stride: u32,
    accumulate: bool,
    /// Hilfspuffer grp, hg, p
    aux: [u64; 3],
}
