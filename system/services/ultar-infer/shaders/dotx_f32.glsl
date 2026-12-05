// F32-Gewichte × 8-Bit-x (fuer kleine F32-Matrizen in matvec_multi, z. B. ssm_alpha/ssm_beta):
// Einheit u = 64 Werte (256 Byte). Gewichte werden erst in w_dot geladen (je Spalte erneut, aus dem Cache),
// damit sie keine Register belegen.
uint64_t wfa[R];

void w_load(uint r, uint64_t ra, uint u) {
    wfa[r] = ra + uint64_t(u * 256u);
}

void x_load(uint64_t q, uint64_t d, uint64_t s, uint u, uint c) {
    x_load64(q + uint64_t(u * 64u + c * KX));
    xdv.xy = RF2(d + uint64_t(u * 8u)).v[c * (KX / 64u)];
}

float w_dot(uint r) {
    RF4 p = RF4(wfa[r]);
    float lo = 0.0, hi = 0.0;
    for (uint i = 0; i < 8u; i++) {
        lo += dot(p.v[i], i8x4(xv[i >> 2][i & 3u]));
        hi += dot(p.v[8u + i], i8x4(xv[2u + (i >> 2)][i & 3u]));
    }
    return lo * xdv.x + hi * xdv.y;
}
