// MoE mit f32-x in Einheiten-Bauart (5.1g c, Tempo 13.12.): eine Lane rechnet eine Einheit = 16 Byte qs
// (32 Werte: 16 aus dem unteren, 16 aus dem oberen Nibble) fuer R Zeilen; x der Einheit wird einmal geladen
// und fuer alle R Zeilen verwendet (vorher je Zeile und Wort neu, x-Verkehr ≈ 8× Gewichtsverkehr).
// Einheit u einer Zeile (K-Quants, 256 Werte je Block): Block b = u/8, t = u%8, Abschnitt j = t/2, Haelfte hh = t%2;
// unten: Werte 64j + 16hh + 0..15 (Unterblock 2j), oben: 64j + 32 + 16hh + 0..15 (Unterblock 2j+1).
// Die Summe je Spalte haengt nur von Spalte und Zeile ab, nicht von der Blockgroesse → MTP bleibt greedy-identisch.

vec4 gxl[4], gxh[4];
float gsl, gsh;

// x der Einheit u laden (32 f32) und die beiden 16er-Summen fuer die Minima bilden
void unit_x(uint64_t xa, uint u) {
    uint b = u >> 3, t = u & 7u;
    RF4 xp = RF4(xa + uint64_t(b * 256u + (t >> 1) * 64u + (t & 1u) * 16u) * 4u);
    for (uint i = 0; i < 4u; i++) {
        gxl[i] = xp.v[i];
        gxh[i] = xp.v[8u + i];
    }
    gsl = (hsum(gxl[0]) + hsum(gxl[1])) + (hsum(gxl[2]) + hsum(gxl[3]));
    gsh = (hsum(gxh[0]) + hsum(gxh[1])) + (hsum(gxh[2]) + hsum(gxh[3]));
}

// (Skala, Minimum) der Unterbloecke 2j und 2j+1 ohne Verzweigung (12 Byte in h.y, h.z, h.w)
vec4 ksm2(uvec4 h, uint j) {
    uint s0 = 16u * (j & 1u);  // Byte 2j (j < 2) bzw. 2j-4 (j ≥ 2) → Verschiebung 16·(j mod 2)
    uint s1 = s0 + 8u;
    bool hi = j >= 2u;
    uint a0 = (h.y >> s0) & 0xFFu, b0 = (h.z >> s0) & 0xFFu, c0 = (h.w >> s0) & 0xFFu;
    uint a1 = (h.y >> s1) & 0xFFu, b1 = (h.z >> s1) & 0xFFu, c1 = (h.w >> s1) & 0xFFu;
    uint sc0 = hi ? ((c0 & 0xFu) | ((a0 >> 6) << 4)) : (a0 & 63u);
    uint mn0 = hi ? ((c0 >> 4) | ((b0 >> 6) << 4)) : (b0 & 63u);
    uint sc1 = hi ? ((c1 & 0xFu) | ((a1 >> 6) << 4)) : (a1 & 63u);
    uint mn1 = hi ? ((c1 >> 4) | ((b1 >> 6) << 4)) : (b1 & 63u);
    return vec4(float(sc0), float(mn0), float(sc1), float(mn1));
}

// Skalarprodukt von 4 Woertern (je Byte ein Wert 0..31) mit x
float dot4(uvec4 q, vec4 x0, vec4 x1, vec4 x2, vec4 x3) {
    return (dot(u8x4(q.x), x0) + dot(u8x4(q.y), x1)) + (dot(u8x4(q.z), x2) + dot(u8x4(q.w), x3));
}

// Beitrag einer Einheit aus Blockkopf h, Abschnitt j und den unteren/oberen Werten lo/hi
float unit_sum(uvec4 h, uint j, uvec4 lo, uvec4 hi) {
    vec2 dm = unpackHalf2x16(h.x);
    vec4 s = ksm2(h, j);
    float dl = dot4(lo, gxl[0], gxl[1], gxl[2], gxl[3]);
    float dh = dot4(hi, gxh[0], gxh[1], gxh[2], gxh[3]);
    return dm.x * (s.x * dl + s.z * dh) - dm.y * (s.y * gsl + s.w * gsh);
}

