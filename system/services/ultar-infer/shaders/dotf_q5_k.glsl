// Q5_K-Einheit (176 Byte je Block: d, dmin, 12 Byte Skalen, qh[32] ab Byte 16, qs[128] ab Byte 48),
// siehe moef_unit.glsl. Das 5. Bit des Werts l im Abschnitt j steht in qh[l], Bit 2j (unten) bzw. 2j+1 (oben).
#include "moef_unit.glsl"

float unit_dot(uint64_t row, uint u) {
    uint b = u >> 3, t = u & 7u, j = t >> 1;
    uint64_t ba = row + uint64_t(b) * 176u;
    uvec4 h = RU4(ba).v[0];
    uvec4 qh = RU4(ba + 16u).v[t & 1u];
    uvec4 q = RU4(ba + 48u).v[t];
    uvec4 lo = (q & 0x0F0F0F0Fu) | (((qh >> (2u * j)) & 0x01010101u) << 4);
    uvec4 hi = ((q >> 4) & 0x0F0F0F0Fu) | (((qh >> (2u * j + 1u)) & 0x01010101u) << 4);
    return unit_sum(h, j, lo, hi);
}

