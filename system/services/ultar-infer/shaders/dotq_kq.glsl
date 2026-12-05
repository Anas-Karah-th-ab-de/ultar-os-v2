// Q4_K/Q5_K × 8-Bit-Aktivierungen (gemeinsamer Teil). Aufteilung wie dot_q4_k: ein qs-Wort je Lane.
// Unterbloecke (32 Werte) fallen mit den 32er-Bloecken der Aktivierungen zusammen:
//   Σ (d·s·q − dmin·m)·x = d·s·dx·Σ q·qx − dmin·m·(Blocksumme x)
// Den Minimum-Term addiert je Unterblock nur die Lane mit m == 0 (Blocksumme aus quant_x).
// Erwartet: KQ_BYTES (Blockgroesse) und kq_load(ba, w, m, j, out lo, out hi) (gepackte Werte).
#include "dot_kq.glsl"

void dot_rows(uint K) {
    uint lane = gl_SubgroupInvocationID;
    uint nu = (K >> 8) * 32u, nb = K >> 5;
    for (uint u = lane + g_ks * gl_SubgroupSize; u < nu; u += gl_SubgroupSize * g_nks) {
        uint b = u >> 5, w = u & 31u, j = w >> 3, m = w & 7u;
        uint xo = b * 256u + j * 64u + m * 4u;
        uint xbl = 8u * b + 2u * j;
        float first = m == 0u ? 1.0 : 0.0;
        uint xl[NCOLS], xh[NCOLS];
        float dl[NCOLS], dh[NCOLS], sl[NCOLS], sh[NCOLS];
        for (uint c = 0; c < NCOLS; c++) {
            xl[c] = RU(pc.xq + uint64_t(c * K + xo)).v[0];
            xh[c] = RU(pc.xq + uint64_t(c * K + xo + 32u)).v[0];
            dl[c] = RF(pc.xd).v[c * nb + xbl];
            dh[c] = RF(pc.xd).v[c * nb + xbl + 1u];
            sl[c] = RF(pc.xs).v[c * nb + xbl] * first;
            sh[c] = RF(pc.xs).v[c * nb + xbl + 1u] * first;
        }
        for (uint r = 0; r < R; r++) {
            uint64_t ba = rows_a[r] + uint64_t(b) * KQ_BYTES;
            uvec4 h = RU4(ba).v[0];
            uint lo, hi;
            kq_load(ba, w, m, j, lo, hi);
            vec2 dm = unpackHalf2x16(h.x);
            vec2 sm1 = k_scale_min(h, 2u * j), sm2 = k_scale_min(h, 2u * j + 1u);
            float d1 = dm.x * sm1.x, m1 = dm.y * sm1.y, d2 = dm.x * sm2.x, m2 = dm.y * sm2.y;
            for (uint c = 0; c < NCOLS; c++)
                acc[r * NCOLS + c] += d1 * dl[c] * float(sdot(lo, xl[c])) - m1 * sl[c]
                                    + d2 * dh[c] * float(sdot(hi, xh[c])) - m2 * sh[c];
        }
    }
}
