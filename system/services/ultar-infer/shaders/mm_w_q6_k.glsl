// Q6_K: Block von 210 Byte (128 Byte untere 4 Bits, 64 Byte obere 2 Bits, 16 Skalen int8, d f16). 32 Werte ab
// 64·ch + 32·hh: 32 Byte untere und 32 Byte obere Bits, zwei Skalen. Bloecke liegen nur auf 2 Byte: gelesen wird ab
// der Wortgrenze davor, dann um 16 Bit geschoben. Voraussetzung: Zeilen auf Wortgrenzen (KX Vielfaches von 512).
uvec4 wa, wb;
vec2 wm;

// 16 Byte ab Byte o der Zeile (o gerade)
uvec4 at2(uint64_t ra, uint o) {
    uint64_t a = ra + uint64_t(o & ~3u);
    uvec4 v = RU4a(a).v[0];
    uint e = RU(a + 16u).v[0];
    return (o & 2u) == 0u ? v : (v >> 16) | (uvec4(v.yzw, e) << 16);
}

void w_load(uint64_t ra, uint ch, const uint hh) {
    uint ba = (ch >> 2) * 210u, up = ch & 1u;
    uint lo = ba + ((ch >> 1) & 1u) * 64u + hh * 32u, hi = ba + 128u + ((ch >> 1) & 1u) * 32u;
    uint sl = 4u * up, sh = 4u * up + 2u * hh;
    wa = ((at2(ra, lo) >> sl) & 0x0F0F0F0Fu) | (((at2(ra, hi) >> sh) & 0x03030303u) << 4);
    wb = ((at2(ra, lo + 16u) >> sl) & 0x0F0F0F0Fu) | (((at2(ra, hi + 16u) >> sh) & 0x03030303u) << 4);
    // zwei Skalen je 32 Werte ab Byte 192, d ab Byte 208
    int two = int(uint(RU16(ra + uint64_t(ba + 192u + (ch & 3u) * 4u + 2u * hh)).v[0]));
    float d = unpackHalf2x16(uint(RU16(ra + uint64_t(ba + 208u)).v[0])).x;
    wm = d * vec2(float(bitfieldExtract(two, 0, 8)), float(bitfieldExtract(two, 8, 8)));
    w_scale = 1.0;
}

float w_val(const uint hh, const uint k) {
    return k < 16u ? wm.x * (ub(wa, k) - 32.0) : wm.y * (ub(wb, k - 16u) - 32.0);
}
