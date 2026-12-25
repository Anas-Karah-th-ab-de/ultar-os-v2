// Kopf der Kerne `mm_*` (siehe mm_main.glsl)
#extension GL_EXT_control_flow_attributes : require
#include "common.glsl"
layout(constant_id = 1) const bool DENSE = true;  // dicht: jede Einheit hat 8 Spalten desselben x
layout(constant_id = 2) const uint KX = 2048;     // Zeilenlaenge, Vielfaches von 64 (K-Quants 256, Q6_K 512)
layout(buffer_reference, scalar, buffer_reference_align = 4) readonly buffer RU4a { uvec4 v[]; };
float w_scale;

// Byte b (0..15) von v als f32, ohne und mit Vorzeichen
float ub(uvec4 v, uint b) { return float(unpack8(v[b >> 2])[b & 3u]); }
float sb(uvec4 v, uint b) { return float(unpack8(int(v[b >> 2]))[b & 3u]); }

// (Skala, Minimum) des Unterblocks i (0..7) eines Blocks Q4_K/Q5_K aus dem Kopf h
vec2 ksm(uvec4 h, uint i) {
    uint sh = 8u * (i & 3u);
    uint a = (h.y >> sh) & 0xFFu, b = (h.z >> sh) & 0xFFu, c = (h.w >> sh) & 0xFFu;
    bool hi = i >= 4u;
    uint sc = hi ? ((c & 0xFu) | ((a >> 6) << 4)) : (a & 63u);
    uint mn = hi ? ((c >> 4) | ((b >> 6) << 4)) : (b & 63u);
    return unpackHalf2x16(h.x) * vec2(float(sc), float(mn));
}
