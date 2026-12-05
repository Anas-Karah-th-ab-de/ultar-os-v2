// Q8_0 × 8-Bit-x, Einheit u = Blockpaar u (64 Werte, 68 Byte = 17 Woerter, 4-Byte-ausgerichtet):
// 4 × uvec4 + 1 Wort laden; Block 0 liegt 2 Byte versetzt (Trichter-Verschiebung), Block 1 ab Wort 9.
uvec4 wq[4 * R];
vec2 wsc[R];

void w_load(uint r, uint64_t ra, uint u) {
    uint64_t ba = ra + uint64_t(u) * 68u;
    RU4a p = RU4a(ba);
    uvec4 a = p.v[0], b = p.v[1], c = p.v[2], d = p.v[3];
    uint e = RU(ba + 64u).v[0];
    wq[4u * r] = (a >> 16) | (uvec4(a.yzw, b.x) << 16);
    wq[4u * r + 1u] = (b >> 16) | (uvec4(b.yzw, c.x) << 16);
    wq[4u * r + 2u] = uvec4(c.yzw, d.x);
    wq[4u * r + 3u] = uvec4(d.yzw, e);
    wsc[r] = vec2(unpackHalf2x16(a.x).x, unpackHalf2x16(c.x).y);
}

void x_load(uint64_t q, uint64_t d, uint64_t s, uint u, uint c) {
    x_load64(q + uint64_t(u * 64u + c * KX));
    xdv.xy = RF2(d + uint64_t(u * 8u)).v[c * (KX / 64u)];
}

float w_dot(uint r) {
    int lo = 0, hi = 0;
    for (uint i = 0; i < 2u; i++) {
        uvec4 a = wq[4u * r + i], b = wq[4u * r + 2u + i];
        for (uint k = 0; k < 4u; k++) {
            lo = sdota(a[k], xv[i][k], lo);
            hi = sdota(b[k], xv[2u + i][k], hi);
        }
    }
    vec2 c = wsc[r];
    return (c.x * xdv.x) * float(lo) + (c.y * xdv.y) * float(hi);
}
