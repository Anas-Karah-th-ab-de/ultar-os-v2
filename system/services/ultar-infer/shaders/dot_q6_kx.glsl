// Q6_K × f32-x mit 32-Bit-Vektorladezugriffen (Agent D; ersetzt die 16-Bit-Einzelzugriffe von dot_q6_k
// fuer K % 512 == 0). Aufteilung wie dotx_q6_k: Lane ↔ Einheit u (64 Werte = 4 Gruppen à 16),
// Block b = u/4, Haelfte hh = (u/2)%2, l16 = u%2; Gruppe g: Werte hh·128 + 32g + 16·l16 + i, Skala sc[8hh+2g+l16].
// Bloecke sind nur 2-Byte-ausgerichtet → uvec4 + 1 Wort von der abgerundeten Adresse, dann 16-Bit-Verschiebung.
layout(buffer_reference, scalar, buffer_reference_align = 4) readonly buffer RU4q6 { uvec4 v[]; };

uvec4 q6_ld16(uint64_t a, out uint e) {
    uint64_t a0 = a & ~uint64_t(3);
    uvec4 v = RU4q6(a0).v[0];
    e = RU(a0 + 16u).v[0];
    bool odd = (uint(a) & 2u) != 0u;
    uvec4 s = (v >> 16) | (uvec4(v.yzw, e) << 16);
    if (odd) e = e >> 16;
    return odd ? s : v;
}

uvec4 q6_s6(uvec4 q) {
    uvec4 t = q ^ 0x20202020u;
    uvec4 m = t & 0x20202020u;
    return t | (m << 1) | (m << 2);
}

void dot_rows(uint64_t xa, uint xs, uint K) {
    uint lane = gl_SubgroupInvocationID;
    uint U = K >> 6;
    for (uint u = lane + g_ks * gl_SubgroupSize; u < U; u += gl_SubgroupSize * g_nks) {
        uint hh = (u >> 1) & 1u, l16 = u & 1u;
        uint xo = (u >> 2) * 256u + hh * 128u + l16 * 16u;
        for (uint r = 0; r < R; r++) {
            uint64_t ba = rows_a[r] + uint64_t(u >> 2) * 210u;
            uint e;
            uvec4 A = q6_ld16(ba + hh * 64u + l16 * 16u, e);
            uvec4 B = q6_ld16(ba + hh * 64u + 32u + l16 * 16u, e);
            uvec4 H = q6_ld16(ba + 128u + hh * 32u + l16 * 16u, e);
            uvec4 S = q6_ld16(ba + 192u, e);
            float d = unpackHalf2x16(e).x;
            const uint M4 = 0x0F0F0F0Fu;
            uvec4 w[4];
            w[0] = q6_s6((A & M4) | ((H & 0x03030303u) << 4));
            w[1] = q6_s6((B & M4) | ((H & 0x0C0C0C0Cu) << 2));
            w[2] = q6_s6(((A >> 4) & M4) | (H & 0x30303030u));
            w[3] = q6_s6(((B >> 4) & M4) | ((H >> 2) & 0x30303030u));
            uint s0 = hh == 0u ? S.x : S.z, s1 = hh == 0u ? S.y : S.w;
            int o = int(8u * l16);
            vec4 sc = d * vec4(float(bitfieldExtract(int(s0), o, 8)), float(bitfieldExtract(int(s0), o + 16, 8)),
                               float(bitfieldExtract(int(s1), o, 8)), float(bitfieldExtract(int(s1), o + 16, 8)));
            for (uint c = 0; c < NCOLS; c++) {
                RF4 xp = RF4(xa + uint64_t(c * xs + xo) * 4u);
                float t = 0.0;
                for (uint g = 0; g < 4u; g++) {
                    float sg = dot(i8x4(w[g].x), xp.v[8u * g]) + dot(i8x4(w[g].y), xp.v[8u * g + 1u])
                             + dot(i8x4(w[g].z), xp.v[8u * g + 2u]) + dot(i8x4(w[g].w), xp.v[8u * g + 3u]);
                    t += sc[g] * sg;
                }
                acc[r * NCOLS + c] += t;
            }
        }
    }
}
