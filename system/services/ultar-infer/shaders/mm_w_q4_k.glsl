// Q4_K: Block von 144 Byte (d, dmin, 12 Byte Skalen, 128 Byte Werte). 64 Werte = 32 Byte, untere Haelfte der Bytes
// Unterblock 2j, obere 2j + 1. Das Gewicht wird ganz gewandelt: Skala · q − Minimum.
uvec4 wa, wb, wh;
vec2 wm;

void w_load(uint64_t ra, uint ch, const uint hh) {
    uint64_t ba = ra + uint64_t((ch >> 2) * 144u);
    if (hh == 0u) {
        if ((ch & 3u) == 0u) wh = RU4(ba).v[0];
        RU4 p = RU4(ba + 16u + (ch & 3u) * 32u);
        wa = p.v[0];
        wb = p.v[1];
    }
    wm = ksm(wh, 2u * (ch & 3u) + hh);
    w_scale = 1.0;
}

float w_val(const uint hh, const uint k) {
    uvec4 v = k < 16u ? wa : wb;
    v = (hh == 0u ? v : v >> 4) & 0x0F0F0F0Fu;
    return fma(wm.x, ub(v, k & 15u), -wm.y);
}
