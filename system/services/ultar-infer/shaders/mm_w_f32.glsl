// F32: je Ladezugriff 4 Werte der Zeile
vec4 wv[8];

void w_load(uint64_t ra, uint ch, const uint hh) {
    RF4 p = RF4(ra + uint64_t(ch * 64u + 32u * hh) * 4u);
    [[unroll]] for (uint i = 0; i < 8u; i++) wv[i] = p.v[i];
    w_scale = 1.0;
}

float w_val(const uint hh, const uint k) { return wv[k >> 2][k & 3u]; }
