// Q8_0: 34 Byte je 32 Werte (f16 d, 32×int8). Ein Blockpaar = 68 Byte = 17 Woerter (4-Byte-ausgerichtet).
// Je 16 Lanes ein Blockpaar: Lane l rechnet Gruppe l (4 Werte). Alle Lanes laden Wort l+1 (zusammenhaengend);
// Block 0 (l<8) liegt 2 Byte versetzt: Werte 4l..4l+3 = obere Haelfte Wort l + untere Haelfte Wort l+1,
// Wort l kommt per Shuffle von Lane l-1, Wort 0 (mit d0) wird von allen geladen; d1 steckt in Wort 8 (Lane 7).
// x wird je Spalte einmal geladen (16 Lanes × 16 Byte zusammenhaengend) und fuer alle R Zeilen genutzt.
// U Blockpaare je Schleifendurchlauf: erst alle Ladezugriffe, dann rechnen (mehr Speicherzugriffe gleichzeitig).
// Voraussetzung: K % 64 == 0, Zeilenanfang 4-Byte-ausgerichtet.
layout(constant_id = 3) const uint U = 1;

void dot_rows(uint64_t xa, uint xs, uint K) {
    uint lane = gl_SubgroupInvocationID, hl = lane & 15u, base = lane & ~15u;
    uint np = K >> 6, step = gl_SubgroupSize >> 4;
    uint iters = (np + step - 1u) / step;
    bool lo = hl < 8u;
    for (uint it0 = g_ks * U; it0 < iters; it0 += U * g_nks) {
        bool valid[U];
        vec4 xv[U * NCOLS];
        uint wn[U * R], w0[U * R];
        for (uint u = 0; u < U; u++) {
            uint p = (it0 + u) * step + (lane >> 4);
            valid[u] = p < np;
            p = min(p, np - 1u);
            for (uint c = 0; c < NCOLS; c++) xv[u * NCOLS + c] = RF4(xa + uint64_t(c * xs + p * 64u + hl * 4u) * 4u).v[0];
            for (uint r = 0; r < R; r++) {
                RU wp = RU(rows_a[r] + uint64_t(p) * 68u);
                wn[u * R + r] = wp.v[hl + 1u];
                w0[u * R + r] = wp.v[0];
            }
        }
        for (uint u = 0; u < U; u++) {
            for (uint r = 0; r < R; r++) {
                uint a = wn[u * R + r], z = w0[u * R + r];
                uint wl = subgroupShuffleUp(a, 1u);
                uint w8 = subgroupShuffle(a, base + 7u);
                uint q = lo ? (((hl == 0u ? z : wl) >> 16) | (a << 16)) : a;
                float d = lo ? unpackHalf2x16(z).x : unpackHalf2x16(w8).y;
                vec4 wv = i8x4(q) * (valid[u] ? d : 0.0);
                for (uint c = 0; c < NCOLS; c++) acc[r * NCOLS + c] += dot(wv, xv[u * NCOLS + c]);
            }
        }
    }
}
