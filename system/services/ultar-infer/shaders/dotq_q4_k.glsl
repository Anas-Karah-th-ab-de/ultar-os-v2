// Q4_K × 8-Bit-Aktivierungen (siehe dotq_kq.glsl)
#define KQ_BYTES 144u
void kq_load(uint64_t ba, uint w, uint m, uint j, out uint lo, out uint hi) {
    uint q = RU(ba + 16u).v[w];
    lo = q & 0x0F0F0F0Fu;
    hi = (q >> 4) & 0x0F0F0F0Fu;
}
#include "dotq_kq.glsl"
