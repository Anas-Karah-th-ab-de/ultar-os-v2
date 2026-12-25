// Q5_K: Block von 176 Byte (d, dmin, 12 Byte Skalen, 32 Byte oberste Bits, 128 Byte Werte), sonst wie Q4_K. Das 5. Bit
// des Werts l der 64 steht in Byte l der obersten Bits: Bit 2j (untere Haelfte) bzw. 2j + 1 (obere).
uvec4 wa, wb, wh, wp, wq;
vec2 wm;

void w_load(uint64_t ra, uint ch, const uint hh) {
    uint64_t ba = ra + uint64_t((ch >> 2) * 176u);
    uint j = ch & 3u;
    if (hh == 0u) {
        RU4 p = RU4(ba);
        wh = p.v[0];
        wp = p.v[1] >> (2u * j);
        wq = p.v[2] >> (2u * j);
        RU4 v = RU4(ba + 48u + j * 32u);
        wa = v.v[0];
        wb = v.v[1];
    }
    wm = ksm(wh, 2u * j + hh);
    w_scale = 1.0;
}

float w_val(const uint hh, const uint k) {
    uvec4 v = k < 16u ? wa : wb, h = k < 16u ? wp : wq;
    v = (hh == 0u ? v : v >> 4) & 0x0F0F0F0Fu;
    h = hh == 0u ? (h & 0x01010101u) << 4 : (h & 0x02020202u) << 3;
    return fma(wm.x, ub(v | h, k & 15u), -wm.y);
}
