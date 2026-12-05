// F32: 4 Werte je Lane und Schritt (vec4, zusammenhaengend). Voraussetzung: K % 4 == 0, Zeile 16-Byte-ausgerichtet.
void dot_rows(uint64_t xa, uint xs, uint K) {
    uint n4 = K >> 2;
    for (uint i = gl_SubgroupInvocationID + g_ks * gl_SubgroupSize; i < n4; i += gl_SubgroupSize * g_nks) {
        vec4 xv[NCOLS];
        for (uint c = 0; c < NCOLS; c++) xv[c] = RF4(xa + uint64_t(c * xs) * 4u).v[i];
        for (uint r = 0; r < R; r++) {
            vec4 wv = RF4(rows_a[r]).v[i];
            for (uint c = 0; c < NCOLS; c++) acc[r * NCOLS + c] += dot(wv, xv[c]);
        }
    }
}
