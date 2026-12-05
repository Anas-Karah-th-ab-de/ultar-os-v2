// Q4_K × 8-Bit-x, Einheit u = Abschnitt j = u%4 (64 Werte) von Block b = u/4:
// qs-Bytes 32j..32j+31 (2 × uvec4), untere Nibbles = Unterblock 2j (x-Block 2u), obere = 2j+1 (x-Block 2u+1).
// Kopf (d, dmin, Skalen) ein uvec4. Minimum-Term ueber die Blocksumme s aus quant_x.
uvec4 wq[2 * R];
vec4 wsc[R];

void w_load(uint r, uint64_t ra, uint u) {
    uint64_t ba = ra + uint64_t(u >> 2) * 144u;
    uint j = u & 3u;
    uvec4 h = RU4(ba).v[0];
    RU4 q = RU4(ba + 16u + 32u * j);
    wq[2u * r] = q.v[0];
    wq[2u * r + 1u] = q.v[1];
    vec2 dm = unpackHalf2x16(h.x);
    vec2 a = ksm(h, 2u * j), b = ksm(h, 2u * j + 1u);
    wsc[r] = vec4(dm.x * a.x, dm.y * a.y, dm.x * b.x, dm.y * b.y);
}

void x_load(uint64_t q, uint64_t d, uint64_t s, uint u, uint c) {
    x_load64(q + uint64_t(u * 64u + c * KX));
    uint od = c * (KX / 64u);
    xdv.xy = RF2(d + uint64_t(u * 8u)).v[od];
    xsv.xy = RF2(s + uint64_t(u * 8u)).v[od];
}

float w_dot(uint r) {
    int lo = 0, hi = 0;
    for (uint i = 0; i < 2u; i++) {
        uvec4 q = wq[2u * r + i];
        for (uint k = 0; k < 4u; k++) {
            lo = sdota(q[k] & 0x0F0F0F0Fu, xv[i][k], lo);
            hi = sdota((q[k] >> 4) & 0x0F0F0F0Fu, xv[2u + i][k], hi);
        }
    }
    vec4 c = wsc[r];
    return (c.x * xdv.x) * float(lo) - c.y * xsv.x + (c.z * xdv.y) * float(hi) - c.w * xsv.y;
}
