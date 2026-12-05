// MoE down mit 8-Bit-h und gewichteter Summe (Agent D):
// y[c][row] (+)= Σ_s wts[c][s] · (down_e · h[c][s]), e = ids[c][s].
// Raster: x = Zeilenbloecke. Jede Subgruppe geht alle verschiedenen Experten der Paare durch
// (doppelte uebersprungen), laedt deren Zeilen einmal und rechnet sie fuer jede Spalte, die den
// Experten gewaehlt hat. Keine Atomics: die Summe je Spalte bleibt in Registern.
// h liegt als QAct (K = Zeilen des up/gate-Teils, Spalten = Paare c·n_used + s) vor.
#include "moex_common.glsl"

layout(push_constant, scalar) uniform PC {
    uint64_t w;      // down_exps
    uint64_t xq;     // QAct von h: int8 [p][K]
    uint64_t xd;
    uint64_t xs;
    uint64_t ids;    // u32 [c][n_used]
    uint64_t wts;    // f32 [c][n_used]
    uint64_t y;      // f32 [c][M] (Abstand y_stride)
    uint64_t es;
    uint K;
    uint M;
    uint row_bytes;
    uint n_used;
    uint ncols;
    uint y_stride;
    uint flags;      // Bit0: y += statt y =
} pc;

void main() {
    uint SG = gl_SubgroupSize;
    const uint U = KX / 64u;
    uint lpr = U >= SG ? SG : (1u << findMSB(2u * U - 1u));
    uint slots = SG / lpr;
    uint lane = gl_SubgroupInvocationID;
    uint slot = lane / lpr, ul = lane - slot * lpr;
    uint sgi = gl_WorkGroupID.x * gl_NumSubgroups + gl_SubgroupID;
    if (sgi * slots * R >= pc.M) return;
    uint row0 = (sgi * slots + slot) * R;
    uint64_t roff[R];
    for (uint r = 0; r < R; r++) roff[r] = uint64_t(min(row0 + r, pc.M - 1u)) * pc.row_bytes;
    for (uint i = 0; i < R * NCOLS; i++) acc[i] = 0.0;
    uint np = pc.n_used * pc.ncols;
    uint nb4 = (pc.K >> 5) * 4u;
    uint64_t done = 0ul;
    for (uint p = 0; p < np; p++) {
        if (((done >> p) & 1ul) != 0ul) continue;
        uint e = RU(pc.ids).v[p];
        uint64_t m = pairs_with(pc.ids, np, e);
        done |= m;
        uint64_t eb = pc.w + uint64_t(e) * pc.es;
        for (uint u = ul; u < U; u += lpr) {
            for (uint r = 0; r < R; r++) w_load(r, eb + roff[r], u);
            for (uint c = 0; c < NCOLS; c++) {
                if (c >= pc.ncols) break;
                int s = slot_of(m, c, pc.n_used);
                if (s < 0) continue;
                uint q = c * pc.n_used + uint(s);
                float wt = RF(pc.wts).v[q];
                x_load(pc.xq, pc.xd, pc.xs, u, q);
                for (uint r = 0; r < R; r++) acc[r * NCOLS + c] += wt * w_dot(r);
            }
        }
    }
    for (uint i = 0; i < R * NCOLS; i++)
        for (uint k = lpr >> 1; k > 0u; k >>= 1) acc[i] += subgroupShuffleXor(acc[i], k);
    if (ul == 0u) {
        for (uint r = 0; r < R; r++) {
            if (row0 + r >= pc.M) break;
            for (uint c = 0; c < NCOLS; c++) {
                if (c >= pc.ncols) break;
                WF yp = WF(pc.y + uint64_t(c * pc.y_stride + row0 + r) * 4u);
                float s = acc[r * NCOLS + c];
                if ((pc.flags & 1u) != 0u) s += yp.v[0];
                yp.v[0] = s;
            }
        }
    }
}
