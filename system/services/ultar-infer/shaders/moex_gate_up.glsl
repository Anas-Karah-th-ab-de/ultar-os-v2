// MoE gate+up mit 8-Bit-x, SiLU·Mul verschmolzen (Agent D):
// h[c][s][row] = silu(gate_e·x_c) · (up_e·x_c) fuer alle Paare (c, s) mit ids[c][s] = e.
// Raster: x = Zeilenbloecke, y = Paar p. Eine Arbeitsgruppe rechnet nur, wenn p das erste Paar mit
// seinem Experten e ist, dann aber fuer ALLE Spalten mit e → jedes Expertengewicht wird je Aufruf
// einmal gelesen, auch wenn mehrere Spalten (Entwurfs-Token) denselben Experten waehlen.
// R = 2 Zeilenplaetze: 0 = gate-Zeile, 1 = up-Zeile; NCOLS = hoechste Spaltenzahl (Akkus je Spalte).
#include "moex_common.glsl"

layout(push_constant, scalar) uniform PC {
    uint64_t wg;     // gate_exps
    uint64_t wu;     // up_exps
    uint64_t xq;     // QAct von x: int8 [c][K]
    uint64_t xd;     // f32 [c][K/32]
    uint64_t xs;     // f32 [c][K/32]
    uint64_t ids;    // u32 [c][n_used]
    uint64_t h;      // f32 [c][n_used][M]
    uint64_t es;     // Bytes je Experte
    uint K;
    uint M;
    uint row_bytes;
    uint n_used;
    uint ncols;
} pc;

void main() {
    uint np = pc.n_used * pc.ncols;
    uint p = gl_WorkGroupID.y;
    uint e = RU(pc.ids).v[p];
    uint64_t m = pairs_with(pc.ids, np, e);
    if ((m & ((uint64_t(1) << p) - 1ul)) != 0ul) return;  // frueheres Paar rechnet diesen Experten

    uint SG = gl_SubgroupSize;
    const uint U = KX / 64u;
    uint lpr = U >= SG ? SG : (1u << findMSB(2u * U - 1u));
    uint slots = SG / lpr;
    uint lane = gl_SubgroupInvocationID;
    uint slot = lane / lpr, ul = lane - slot * lpr;
    uint row = (gl_WorkGroupID.x * gl_NumSubgroups + gl_SubgroupID) * slots + slot;
    if ((gl_WorkGroupID.x * gl_NumSubgroups + gl_SubgroupID) * slots >= pc.M) return;
    uint64_t off = uint64_t(e) * pc.es + uint64_t(min(row, pc.M - 1u)) * pc.row_bytes;
    int sl[NCOLS];
    for (uint c = 0; c < NCOLS; c++) sl[c] = c < pc.ncols ? slot_of(m, c, pc.n_used) : -1;
    for (uint i = 0; i < R * NCOLS; i++) acc[i] = 0.0;
    for (uint u = ul; u < U; u += lpr) {
        w_load(0u, pc.wg + off, u);
        w_load(R - 1u, pc.wu + off, u);
        for (uint c = 0; c < NCOLS; c++) {
            if (sl[c] < 0) continue;
            x_load(pc.xq, pc.xd, pc.xs, u, c);
            acc[c] += w_dot(0u);
            acc[(R - 1u) * NCOLS + c] += w_dot(R - 1u);
        }
    }
    for (uint c = 0; c < NCOLS; c++) {
        if (sl[c] < 0) continue;
        float g = acc[c], v = acc[(R - 1u) * NCOLS + c];
        for (uint k = lpr >> 1; k > 0u; k >>= 1) {
            g += subgroupShuffleXor(g, k);
            v += subgroupShuffleXor(v, k);
        }
        if (ul == 0u && row < pc.M) WF(pc.h).v[(c * pc.n_used + uint(sl[c])) * pc.M + row] = silu(g) * v;
    }
}
