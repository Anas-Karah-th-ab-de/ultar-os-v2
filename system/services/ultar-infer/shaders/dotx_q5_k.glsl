// Q5_K × 8-Bit-x, Einheit wie Q4_K (Abschnitt j von Block b, 64 Werte). Block 176 Byte:
// Kopf 16 Byte, qh 32 Byte (Bit 2j / 2j+1 je Wert), qs 128 Byte. Beim Laden werden die 5-Bit-Werte
// gleich gepackt (4 × uvec4 je Zeile), damit je Spalte nur noch Skalarprodukte bleiben.
uvec4 wq[4 * R];
vec4 wsc[R];

void w_load(uint r, uint64_t ra, uint u) {
    uint64_t ba = ra + uint64_t(u >> 2) * 176u;
    uint j = u & 3u;
    uvec4 h = RU4(ba).v[0];
    RU4 hp = RU4(ba + 16u);
    uvec4 h0 = hp.v[0], h1 = hp.v[1];
    RU4 qp = RU4(ba + 48u + 32u * j);
    uvec4 q0 = qp.v[0], q1 = qp.v[1];
    uint s1 = 2u * j, s2 = s1 + 1u;
    const uint M4 = 0x0F0F0F0Fu, M1 = 0x01010101u;
    wq[4u * r] = (q0 & M4) | (((h0 >> s1) & M1) << 4);
    wq[4u * r + 1u] = (q1 & M4) | (((h1 >> s1) & M1) << 4);
    wq[4u * r + 2u] = ((q0 >> 4) & M4) | (((h0 >> s2) & M1) << 4);
    wq[4u * r + 3u] = ((q1 >> 4) & M4) | (((h1 >> s2) & M1) << 4);
    vec2 dm = unpackHalf2x16(h.x);
    vec2 a = ksm(h, s1), b = ksm(h, s2);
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
        uvec4 a = wq[4u * r + i], b = wq[4u * r + 2u + i];
        for (uint k = 0; k < 4u; k++) {
            lo = sdota(a[k], xv[i][k], lo);
            hi = sdota(b[k], xv[2u + i][k], hi);
        }
    }
    vec4 c = wsc[r];
    return (c.x * xdv.x) * float(lo) - c.y * xsv.x + (c.z * xdv.y) * float(hi) - c.w * xsv.y;
}
