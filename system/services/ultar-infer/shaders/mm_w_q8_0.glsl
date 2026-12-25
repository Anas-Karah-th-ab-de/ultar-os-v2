// Q8_0: Blockpaar von 68 Byte (je Block Skala f16, 32 Werte). Je Haelfte 9 Woerter ab einer vollen Wortgrenze:
// Haelfte 0 ab Byte 0 (Werte ab Byte 2), Haelfte 1 ab Byte 32 (Skala in der oberen Haelfte des Worts, Werte ab Byte 36).
uvec4 wa, wb;
uint wc;

void w_load(uint64_t ra, uint ch, const uint hh) {
    uint64_t ba = ra + uint64_t(ch * 68u);
    if (hh == 0u) {
        RU4a p = RU4a(ba);
        wa = p.v[0];
        wb = p.v[1];
        wc = RU(ba + 32u).v[0];
        w_scale = unpackHalf2x16(wa.x).x;
    } else {
        RU4a p = RU4a(ba + 36u);
        wa = p.v[0];
        wb = p.v[1];
        w_scale = unpackHalf2x16(RU(ba + 32u).v[0]).y;
    }
}

float w_val(const uint hh, const uint k) {
    uint b = hh == 0u ? k + 2u : k;
    if (b < 16u) return sb(wa, b);
    if (b < 32u) return sb(wb, b - 16u);
    return sb(uvec4(wc), b - 32u);
}
