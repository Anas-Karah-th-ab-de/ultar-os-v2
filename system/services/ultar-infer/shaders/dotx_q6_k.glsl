// Q6_K × 8-Bit-x. Block 210 Byte: ql[128], qh[64], Skalen int8[16], d (f16). Bloecke sind nur
// 2-Byte-ausgerichtet (gerade Bloecke 4-, ungerade 2-Byte) → je 16 Byte ein uvec4 + 1 Wort von der
// abgerundeten Adresse laden und um 16 Bit verschieben (statt 16-Bit-Einzelzugriffen).
// Einheit u: Block b = u/4, Haelfte hh = (u/2)%2, l16 = u%2 → 64 Werte = 4 Gruppen g à 16 Werte
// (Index hh·128 + 32g + 16·l16 + i), Gruppe g gehoert zu x-Block 8b + 4hh + g und hat Skala sc[8hh + 2g + l16].
// Werte q−32 werden beim Laden als vorzeichenbehaftete Bytes gepackt.
// Voraussetzung: Zeilenanfang 4-Byte-ausgerichtet, Bloecke je Zeile gerade (K % 512 == 0).
uvec4 wq[4 * R];
vec4 wsc[R];

// 16 Byte ab 2-Byte-ausgerichteter Adresse a; e = das folgende Wort (fuer d)
uvec4 ld16(uint64_t a, out uint e) {
    uint64_t a0 = a & ~uint64_t(3);
    uvec4 v = RU4a(a0).v[0];
    e = RU(a0 + 16u).v[0];
    bool odd = (uint(a) & 2u) != 0u;
    uvec4 s = (v >> 16) | (uvec4(v.yzw, e) << 16);
    if (odd) e = e >> 16;
    return odd ? s : v;
}

// 6-Bit-Werte (0..63, je Byte) → q − 32 als int8
uvec4 s6(uvec4 q) {
    uvec4 t = q ^ 0x20202020u;
    uvec4 m = t & 0x20202020u;
    return t | (m << 1) | (m << 2);
}

void w_load(uint r, uint64_t ra, uint u) {
    uint64_t ba = ra + uint64_t(u >> 2) * 210u;
    uint hh = (u >> 1) & 1u, l16 = u & 1u;
    uint e;
    uvec4 A = ld16(ba + hh * 64u + l16 * 16u, e);
    uvec4 B = ld16(ba + hh * 64u + 32u + l16 * 16u, e);
    uvec4 H = ld16(ba + 128u + hh * 32u + l16 * 16u, e);
    uvec4 S = ld16(ba + 192u, e);
    float d = unpackHalf2x16(e).x;
    const uint M4 = 0x0F0F0F0Fu;
    wq[4u * r] = s6((A & M4) | ((H & 0x03030303u) << 4));
    wq[4u * r + 1u] = s6((B & M4) | ((H & 0x0C0C0C0Cu) << 2));
    wq[4u * r + 2u] = s6(((A >> 4) & M4) | (H & 0x30303030u));
    wq[4u * r + 3u] = s6(((B >> 4) & M4) | ((H >> 2) & 0x30303030u));
    uint s0 = hh == 0u ? S.x : S.z, s1 = hh == 0u ? S.y : S.w;
    int o = int(8u * l16);
    wsc[r] = d * vec4(float(bitfieldExtract(int(s0), o, 8)), float(bitfieldExtract(int(s0), o + 16, 8)),
                      float(bitfieldExtract(int(s1), o, 8)), float(bitfieldExtract(int(s1), o + 16, 8)));
}

void x_load(uint64_t q, uint64_t d, uint64_t s, uint u, uint c) {
    uint hh = (u >> 1) & 1u;
    RU4 p = RU4(q + uint64_t((u >> 2) * 256u + hh * 128u + (u & 1u) * 16u));
    uint o = c * (KX / 16u);
    xv[0] = p.v[o];
    xv[1] = p.v[o + 2u];
    xv[2] = p.v[o + 4u];
    xv[3] = p.v[o + 6u];
    xdv = RF4(d + uint64_t(((u >> 2) * 8u + hh * 4u) * 4u)).v[c * (KX / 128u)];
}

float w_dot(uint r) {
    ivec4 s = ivec4(0);
    for (uint g = 0; g < 4u; g++) {
        uvec4 a = wq[4u * r + g];
        uvec4 x = xv[g];
        s[g] = sdota(a.x, x.x, sdota(a.y, x.y, sdota(a.z, x.z, sdota(a.w, x.w, 0))));
    }
    return dot(wsc[r] * xdv, vec4(s));
}
