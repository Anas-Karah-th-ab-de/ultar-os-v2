// Q8_0 × 8-Bit-Aktivierungen: Aufteilung wie dot_q8_0 (Lane l → Gruppe l eines Blockpaars),
// je Spalte ein Wort x (4×int8) und die Blockskala; Produkt per sdot.
void dot_rows(uint K) {
    uint lane = gl_SubgroupInvocationID, hl = lane & 15u, base = lane & ~15u;
    uint np = K >> 6, step = gl_SubgroupSize >> 4, nb = K >> 5;
    uint iters = (np + step - 1u) / step;
    bool lo = hl < 8u;
    for (uint it = g_ks; it < iters; it += g_nks) {
        uint p = it * step + (lane >> 4);
        bool valid = p < np;
        p = min(p, np - 1u);
        uint xb = 2u * p + (lo ? 0u : 1u);
        uint xw[NCOLS];
        float dx[NCOLS];
        for (uint c = 0; c < NCOLS; c++) {
            xw[c] = RU(pc.xq + uint64_t(c * K + p * 64u + hl * 4u)).v[0];
            dx[c] = RF(pc.xd).v[c * nb + xb];
        }
        for (uint r = 0; r < R; r++) {
            RU wp = RU(rows_a[r] + uint64_t(p) * 68u);
            uint wn = wp.v[hl + 1u];
            uint w0 = wp.v[0];
            uint wl = subgroupShuffleUp(wn, 1u);
            uint w8 = subgroupShuffle(wn, base + 7u);
            uint q = lo ? (((hl == 0u ? w0 : wl) >> 16) | (wn << 16)) : wn;
            float d = lo ? unpackHalf2x16(w0).x : unpackHalf2x16(w8).y;
            d = valid ? d : 0.0;
            for (uint c = 0; c < NCOLS; c++) acc[r * NCOLS + c] += float(sdot(q, xw[c])) * (d * dx[c]);
        }
    }
}
