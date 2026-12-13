// Q4_K-Einheit (144 Byte je Block: d, dmin, 12 Byte Skalen, 128 Byte qs ab Byte 16), siehe moef_unit.glsl
#include "moef_unit.glsl"

float unit_dot(uint64_t row, uint u) {
    uint b = u >> 3, t = u & 7u;
    uint64_t ba = row + uint64_t(b) * 144u;
    uvec4 h = RU4(ba).v[0];
    uvec4 q = RU4(ba + 16u).v[t];
    return unit_sum(h, t >> 1, q & 0x0F0F0F0Fu, (q >> 4) & 0x0F0F0F0Fu);
}

