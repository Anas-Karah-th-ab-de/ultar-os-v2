// Hilfen fuer K-Quants (Q4_K/Q5_K): 6-Bit-Skalen und -Minima aus 12 Byte (Woerter h.y, h.z, h.w).
uint kbyte(uvec4 h, uint i) {
    uint wv = i < 4u ? h.y : (i < 8u ? h.z : h.w);
    return (wv >> (8u * (i & 3u))) & 0xFFu;
}
// (Skala, Minimum) des Unterblocks is (0..7)
vec2 k_scale_min(uvec4 h, uint is) {
    if (is < 4u) return vec2(float(kbyte(h, is) & 63u), float(kbyte(h, is + 4u) & 63u));
    return vec2(float((kbyte(h, is + 4u) & 0xFu) | ((kbyte(h, is - 4u) >> 6) << 4)),
                float((kbyte(h, is + 4u) >> 4) | ((kbyte(h, is) >> 6) << 4)));
}
