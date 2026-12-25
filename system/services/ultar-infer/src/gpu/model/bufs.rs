//! Arbeits- und Zustandspuffer der Grafik-Rechnung (fuer MAXN Spalten, die Aktivierungen fuer die breiten
//! Prompt-Bloecke), nach Zweck gruppiert.

use super::wide::WideBufs;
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
    /// normierter Endzustand je Spalte [2048] (ADV_HM)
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
    pub kc: Buffer,
    pub vc: Buffer,
    pub part: Buffer,
    pub rope: Buffer,
    /// Zustaende je Spalte (nur mit `snapshots`)
    pub conv_hist: Option<Buffer>,
    pub ssm_hist: Option<Buffer>,
}

/// Arbeits- und Zustandspuffer
pub struct Bufs {
    pub act: ActBufs,
    pub moe: MoeBufs,
    pub io: IoBufs,
    pub mem: StateBufs,
    /// nur, wenn das Modell breite Prompt-Bloecke rechnen kann
    pub wide: Option<WideBufs>,
}

/// Groessen, von denen die Puffer abhaengen
pub(super) struct Sizes {
    pub n_lin: u64,
    pub n_full: u64,
    pub n_vocab: u32,
    pub max_chunks: u32,
    pub n_rot: u64,
    /// Spalten der Aktivierungen und Token
    pub cols: u32,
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
            act: ActBufs::new(ctx, sz.cols)?,
            moe: MoeBufs::new(ctx)?,
            io: IoBufs::new(ctx, opts, sz)?,
            mem: StateBufs::new(ctx, opts, sz)?,
            wide: match sz.cols > MAXN {
                true => Some(WideBufs::new(ctx)?),
                false => None,
            },
        };
        b.moe.zero.write(0, &[0u32; MAXN as usize])?;
        Ok(b)
    }
}

impl ActBufs {
    fn new(ctx: &Ctx, cols: u32) -> VkResult<ActBufs> {
        let act = |len: u32| buf(ctx, len as u64 * 4 * cols as u64);
        Ok(ActBufs {
            x: act(D)?,
            xn: act(D)?,
            big: act(QG.max(QKV))?,
            z: act(ZD)?,
            ab: act(64)?,
            u: act(QKV)?,
            o: act(ZD)?,
            kk: act(NKV * HD)?,
            vv: act(NKV * HD)?,
            qr: act(NH * HD)?,
            y: dev(ctx, D as u64)?,
            // breit genug fuer den Residualstrom von Qwen4 (4 Stroeme; rechnet keine breiten Bloecke)
            hm: act(if cols > MAXN { D } else { 4 * D })?,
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
    fn new(ctx: &Ctx, opts: &Opts, sz: &Sizes) -> VkResult<IoBufs> {
        let n_vocab = sz.n_vocab;
        Ok(IoBufs {
            logits: dev(ctx, n_vocab as u64)?,
            scratch: buf(ctx, Kernels::argmax_scratch_bytes(n_vocab, MAXN))?,
            tok: buf(ctx, sz.cols as u64 * 4)?,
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
        let kv_bytes =
            kv_slots * opts.ctx as u64 * (NKV * HD) as u64 * if opts.kv32 { 4 } else { 2 };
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
            kc: buf(ctx, kv_bytes)?,
            vc: buf(ctx, kv_bytes)?,
            part: buf(ctx, SeqKernels::attn_part_bytes(NH, sz.max_chunks, MAXN))?,
            rope: buf(ctx, opts.ctx as u64 * (sz.n_rot / 2) * 8)?,
            conv_hist: hist(CONV_BYTES)?,
            ssm_hist: hist(SSM_BYTES)?,
        })
    }
}
