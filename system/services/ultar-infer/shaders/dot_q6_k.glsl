// Q6_K: 210 Byte je 256 Werte: ql[128], qh[64], Skalen int8[16], d (f16, Byte 208).
// Bloecke sind nur 2-Byte-ausgerichtet → 16-Bit-Ladezugriffe. 16 Lanes je Block:
// Haelfte hh = s/8 (128 Werte), l0 = (s&7)·4; je Lane 4 Gruppen à 4 Werte (l0, l0+32, l0+64, l0+96).
// Voraussetzung: K % 256 == 0.
uint ld32(uint64_t a) {
    RU16 p = RU16(a);
    return uint(p.v[0]) | (uint(p.v[1]) << 16);
}

void dot_rows(uint64_t xa, uint xs, uint K) {
    uint lane = gl_SubgroupInvocationID;
    uint sub = lane & 15u, hh = sub >> 3, l0 = (sub & 7u) * 4u;
    uint nb = K >> 8;
    int is = int(l0 >> 4);
    uint step = gl_SubgroupSize >> 4;
    for (uint b = (lane >> 4) + g_ks * step; b < nb; b += step * g_nks) {
        uint xo = b * 256u + hh * 128u + l0;
        vec4 x1[NCOLS], x2[NCOLS], x3[NCOLS], x4[NCOLS];
        for (uint c = 0; c < NCOLS; c++) {
            RF4 xp = RF4(xa + uint64_t(c * xs + xo) * 4u);
            x1[c] = xp.v[0];
            x2[c] = xp.v[8];
            x3[c] = xp.v[16];
            x4[c] = xp.v[24];
        }
        for (uint r = 0; r < R; r++) {
            uint64_t ba = rows_a[r] + uint64_t(b) * 210u;
            uint A = ld32(ba + hh * 64u + l0);
            uint B = ld32(ba + hh * 64u + 32u + l0);
            uint H = ld32(ba + 128u + hh * 32u + l0);
            uint s0 = ld32(ba + 192u + hh * 8u);
            uint s1 = ld32(ba + 196u + hh * 8u);
            float d = unpackHalf2x16(uint(RU16(ba + 208u).v[0])).x;
            float c1 = d * float(bitfieldExtract(int(s0), 8 * is, 8));
            float c2 = d * float(bitfieldExtract(int(s0), 8 * (is + 2), 8));
            float c3 = d * float(bitfieldExtract(int(s1), 8 * is, 8));
            float c4 = d * float(bitfieldExtract(int(s1), 8 * (is + 2), 8));
            vec4 q1 = u8x4((A & 0x0F0F0F0Fu) | ((H & 0x03030303u) << 4)) - 32.0;
            vec4 q2 = u8x4((B & 0x0F0F0F0Fu) | (((H >> 2) & 0x03030303u) << 4)) - 32.0;
            vec4 q3 = u8x4(((A >> 4) & 0x0F0F0F0Fu) | (((H >> 4) & 0x03030303u) << 4)) - 32.0;
            vec4 q4 = u8x4(((B >> 4) & 0x0F0F0F0Fu) | (((H >> 6) & 0x03030303u) << 4)) - 32.0;
            for (uint c = 0; c < NCOLS; c++)
                acc[r * NCOLS + c] += c1 * dot(q1, x1[c]) + c2 * dot(q2, x2[c]) + c3 * dot(q3, x3[c]) + c4 * dot(q4, x4[c]);
        }
    }
}
