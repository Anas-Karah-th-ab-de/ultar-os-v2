// Q5_K: 176 Byte je 256 Werte: d, dmin, 12 Byte Skalen, qh[32] (Byte 16..47), qs[128] (Byte 48..175).
// Aufteilung wie Q4_K (ein qs-Wort je Lane); das 5. Bit kommt aus qh-Wort m, Bit 2j (unten) / 2j+1 (oben).
// Voraussetzung: K % 256 == 0, Subgruppe ≤ 32, Zeilenanfang 16-Byte-ausgerichtet.
#include "dot_kq.glsl"

void dot_rows(uint64_t xa, uint xs, uint K) {
    uint lane = gl_SubgroupInvocationID;
    uint nu = (K >> 8) * 32u;
    for (uint u = lane + g_ks * gl_SubgroupSize; u < nu; u += gl_SubgroupSize * g_nks) {
        uint b = u >> 5, w = u & 31u, j = w >> 3, m = w & 7u;
        uint xo = b * 256u + j * 64u + m * 4u;
        vec4 xl[NCOLS], xh[NCOLS];
        float sl[NCOLS], sh[NCOLS];
        for (uint c = 0; c < NCOLS; c++) {
            RF4 xp = RF4(xa + uint64_t(c * xs + xo) * 4u);
            xl[c] = xp.v[0];
            xh[c] = xp.v[8];
            sl[c] = hsum(xl[c]);
            sh[c] = hsum(xh[c]);
        }
        for (uint r = 0; r < R; r++) {
            uint64_t ba = rows_a[r] + uint64_t(b) * 176u;
            uvec4 h = RU4(ba).v[0];
            uint qhw = RU(ba + 16u).v[m];
            uint q = RU(ba + 48u).v[w];
            vec2 dm = unpackHalf2x16(h.x);
            vec2 sm1 = k_scale_min(h, 2u * j), sm2 = k_scale_min(h, 2u * j + 1u);
            float d1 = dm.x * sm1.x, m1 = dm.y * sm1.y, d2 = dm.x * sm2.x, m2 = dm.y * sm2.y;
            uint lo = (q & 0x0F0F0F0Fu) | (((qhw >> (2u * j)) & 0x01010101u) << 4);
            uint hi = ((q >> 4) & 0x0F0F0F0Fu) | (((qhw >> (2u * j + 1u)) & 0x01010101u) << 4);
            vec4 ql = u8x4(lo), qh = u8x4(hi);
            for (uint c = 0; c < NCOLS; c++)
                acc[r * NCOLS + c] += d1 * dot(ql, xl[c]) - m1 * sl[c] + d2 * dot(qh, xh[c]) - m2 * sh[c];
        }
    }
}
