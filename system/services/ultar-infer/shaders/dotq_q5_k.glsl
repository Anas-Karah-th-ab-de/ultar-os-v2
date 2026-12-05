// Q5_K × 8-Bit-Aktivierungen (siehe dotq_kq.glsl)
#define KQ_BYTES 176u
void kq_load(uint64_t ba, uint w, uint m, uint j, out uint lo, out uint hi) {
    uint qhw = RU(ba + 16u).v[m];
    uint q = RU(ba + 48u).v[w];
    lo = (q & 0x0F0F0F0Fu) | (((qhw >> (2u * j)) & 0x01010101u) << 4);
    hi = ((q >> 4) & 0x0F0F0F0Fu) | (((qhw >> (2u * j + 1u)) & 0x01010101u) << 4);
}
#include "dotq_kq.glsl"
