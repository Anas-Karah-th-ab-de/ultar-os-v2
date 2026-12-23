//! Arbeits- und Zustandspuffer der Grafik-Rechnung (fuer MAXN Spalten), nach Zweck gruppiert.

use super::{Opts, CONV_BYTES, D, HD, MAXN, NH, NKV, QG, QKV, SNAPN, SSM_BYTES, ZD};
use crate::vk::kernels_seq::SeqKernels;
use crate::vk::{Buffer, Ctx, Kernels, MemKind, QAct, VkResult};

/// Aktivierungen je Spalte (Schichtein- und -ausgang, Zwischenwerte von Attention/DeltaNet)
pub struct ActBufs {
    pub x: Buffer,
    pub xn: Buffer,
    pub big: Buffer,
    pub z: Buffer,
    pub ab: Buffer,
    pub u: Buffer,
    pub o: Buffer,
    pub kk: Buffer,
    pub vv: Buffer,
    pub qr: Buffer,
    pub y: Buffer,
    /// normierter Endzustand je Spalte [MAXN][2048] (ADV_HM)
    pub hm: Buffer,
    /// 8-Bit-Aktivierungen von xn bzw. o
    pub qx: Buffer,
    pub qo: Buffer,
}

/// Zwischenwerte der Mixture-of-Experts
pub struct MoeBufs {
    pub rl: Buffer,
    pub ids: Buffer,
    pub wts: Buffer,
    pub h: Buffer,
    pub hs: Buffer,
    pub gs: Buffer,
    pub wsh: Buffer,
    /// down des geteilten Experten je Spalte [MAXN][2048] (ohne Gewicht; Weg `shared_f`)
    pub ysh: Buffer,
    pub zero: Buffer,
    /// 8-Bit-Aktivierungen der MoE-Zwischenwerte (geteilter Experte / Experten)
    pub qhs: Buffer,
    pub qh: Buffer,
    /// Hilfspuffer der gruppierten MoE (Gruppen, gate·up je Experte/Spalte, Teilergebnisse)
    pub grp: Buffer,
    pub hg: Buffer,
    pub pp: Buffer,
}

/// Ausgabekopf, Token und Zaehler
pub struct IoBufs {
    pub logits: Buffer,
    pub scratch: Buffer,
    pub tok: Buffer,
    pub st: Buffer,
    pub out_ids: Buffer,
    pub acc: Buffer,
    /// Argmax je Spalte (ADV_VOUT)
    pub vout: Buffer,
    /// normierter Ausgang des MTP-Blocks [2048]
    pub hmtp: Buffer,
}

/// Zustaende ueber Token hinweg: Conv/DeltaNet, KV-Cache, RoPE-Tabelle, Teilergebnisse der Attention
pub struct StateBufs {
    pub conv: Buffer,
    pub ssm: Buffer,
    /// KV-Cache, je volle Schicht ein Puffer: bei 1 Mio. Positionen waere einer fuer alle groesser als maxBufferSize
    pub kc: Vec<Buffer>,
    pub vc: Vec<Buffer>,
    pub part: Buffer,
    pub rope: Buffer,
    /// Zustaende je Spalte (nur mit `snapshots`)
    pub conv_hist: Option<Buffer>,
    pub ssm_hist: Option<Buffer>,
}

/// Arbeits- und Zustandspuffer (fuer MAXN Spalten)
pub struct Bufs {
    pub act: ActBufs,
    pub moe: MoeBufs,
    pub io: IoBufs,
    pub mem: StateBufs,
}

/// Groessen, von denen die Puffer abhaengen
pub(super) struct Sizes {
    pub n_lin: u64,
    pub n_full: u64,
    pub n_vocab: u32,
    pub max_chunks: u32,
    pub n_rot: u64,
}

/// Geraetepuffer fuer `len` f32 je Spalte (MAXN Spalten)
fn dev(ctx: &Ctx, len: u64) -> VkResult<Buffer> {
    ctx.buffer(len * 4 * MAXN as u64, MemKind::Device)
}

fn buf(ctx: &Ctx, bytes: u64) -> VkResult<Buffer> {
    ctx.buffer(bytes, MemKind::Device)
}

impl Bufs {
    pub(super) fn new(ctx: &Ctx, opts: &Opts, sz: &Sizes) -> VkResult<Bufs> {
        let b = Bufs {
            act: ActBufs::new(ctx)?,
            moe: MoeBufs::new(ctx)?,
            io: IoBufs::new(ctx, opts, sz.n_vocab)?,
            mem: StateBufs::new(ctx, opts, sz)?,
        };
        b.moe.zero.write(0, &[0u32; MAXN as usize])?;
        Ok(b)
    }
}

impl ActBufs {
    fn new(ctx: &Ctx) -> VkResult<ActBufs> {
        Ok(ActBufs {
            x: dev(ctx, D as u64)?,
            xn: dev(ctx, D as u64)?,
            big: dev(ctx, QG.max(QKV) as u64)?,
            z: dev(ctx, ZD as u64)?,
            ab: dev(ctx, 64)?,
            u: dev(ctx, QKV as u64)?,
            o: dev(ctx, ZD as u64)?,
            kk: dev(ctx, (NKV * HD) as u64)?,
            vv: dev(ctx, (NKV * HD) as u64)?,
            qr: dev(ctx, (NH * HD) as u64)?,
            y: dev(ctx, D as u64)?,
            // breit genug fuer den Residualstrom von Qwen4 (4 Stroeme)
            hm: dev(ctx, 4 * D as u64)?,
            qx: buf(ctx, QAct::bytes(D, MAXN))?,
            qo: buf(ctx, QAct::bytes(ZD, MAXN))?,
        })
    }
}

impl MoeBufs {
    fn new(ctx: &Ctx) -> VkResult<MoeBufs> {
        let g = SeqKernels::moe_grouped_bytes(8, 512, D);
        Ok(MoeBufs {
            rl: dev(ctx, 256)?,
            ids: dev(ctx, 8)?,
            wts: dev(ctx, 8)?,
            h: dev(ctx, 8 * 512)?,
            hs: dev(ctx, 512)?,
            gs: dev(ctx, 1)?,
            wsh: dev(ctx, 1)?,
            ysh: dev(ctx, D as u64)?,
            zero: dev(ctx, 1)?,
            qhs: buf(ctx, QAct::bytes(512, MAXN))?,
            qh: buf(ctx, QAct::bytes(512, 8 * MAXN))?,
            grp: buf(ctx, g.0)?,
            hg: buf(ctx, g.1)?,
            pp: buf(ctx, g.2)?,
        })
    }
}

impl IoBufs {
    fn new(ctx: &Ctx, opts: &Opts, n_vocab: u32) -> VkResult<IoBufs> {
        Ok(IoBufs {
            logits: dev(ctx, n_vocab as u64)?,
            scratch: buf(ctx, Kernels::argmax_scratch_bytes(n_vocab, MAXN))?,
            tok: dev(ctx, 1)?,
            st: buf(ctx, 16)?,
            out_ids: buf(ctx, (opts.ctx as u64 + 64) * 4)?,
            acc: buf(ctx, 16)?,
            vout: dev(ctx, 1)?,
            hmtp: buf(ctx, 4 * D as u64 * 4)?,
        })
    }
}

impl StateBufs {
    fn new(ctx: &Ctx, opts: &Opts, sz: &Sizes) -> VkResult<StateBufs> {
        // KV-Plaetze: volle Schichten (+1 fuer den MTP-Block)
        let kv_slots = sz.n_full + opts.snapshots as u64;
        let kv_bytes = opts.ctx as u64 * (NKV * HD) as u64 * if opts.kv32 { 4 } else { 2 };
        let kv =
            || -> VkResult<Vec<Buffer>> { (0..kv_slots).map(|_| buf(ctx, kv_bytes)).collect() };
        let sn = SNAPN as u64;
        let hist = |bytes: u64| -> VkResult<Option<Buffer>> {
            Ok(if opts.snapshots {
                Some(buf(ctx, sz.n_lin * bytes * sn)?)
            } else {
                None
            })
        };
        Ok(StateBufs {
            conv: buf(ctx, sz.n_lin * CONV_BYTES)?,
            ssm: buf(ctx, sz.n_lin * SSM_BYTES)?,
            kc: kv()?,
            vc: kv()?,
            part: buf(ctx, SeqKernels::attn_part_bytes(NH, sz.max_chunks, MAXN))?,
            rope: buf(ctx, opts.ctx as u64 * (sz.n_rot / 2) * 8)?,
            conv_hist: hist(CONV_BYTES)?,
            ssm_hist: hist(SSM_BYTES)?,
        })
    }
}
