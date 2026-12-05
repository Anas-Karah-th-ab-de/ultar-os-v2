// BF16: 4 Werte (8 Byte) je Lane und Schritt. Voraussetzung: K % 4 == 0, Zeile 8-Byte-ausgerichtet.
vec2 bf2(uint w) { return vec2(uintBitsToFloat(w << 16), uintBitsToFloat(w & 0xFFFF0000u)); }

void dot_rows(uint64_t xa, uint xs, uint K) {
    uint n4 = K >> 2;
    for (uint i = gl_SubgroupInvocationID + g_ks * gl_SubgroupSize; i < n4; i += gl_SubgroupSize * g_nks) {
        vec4 xv[NCOLS];
        for (uint c = 0; c < NCOLS; c++) xv[c] = RF4(xa + uint64_t(c * xs) * 4u).v[i];
        for (uint r = 0; r < R; r++) {
            uvec2 q = RU2(rows_a[r]).v[i];
            vec4 wv = vec4(bf2(q.x), bf2(q.y));
            for (uint c = 0; c < NCOLS; c++) acc[r * NCOLS + c] += dot(wv, xv[c]);
        }
    }
}
