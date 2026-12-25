// Eine Einheit von MM_N Spalten (1, 2, 4 oder 8) als Funktion MM_FN; mehrfach eingebunden von mm_main.glsl.
// ra = Zeile dieser Lane, xa = gepacktes x der Einheit (Wert 0 dieser Lane), row = Zeile, p0 = erste Stelle.
void MM_FN(uint64_t ra, uint64_t xa, uint row, uint p0) {
    const uint RUN = 64u / MM_N;  // k-Werte je Ladezugriff von x
    float acc[MM_N];
    [[unroll]] for (uint i = 0; i < MM_N; i++) acc[i] = 0.0;
    for (uint ch = 0; ch < KX / 64u; ch++) {
        vec4 xv = vec4(0.0);
        [[unroll]] for (uint hh = 0; hh < 2u; hh++) {
            w_load(ra, ch, hh);
            float s[MM_N];
            [[unroll]] for (uint i = 0; i < MM_N; i++) s[i] = 0.0;
            [[unroll]] for (uint k = 0; k < 32u; k++) {
                uint kk = 32u * hh + k;
                if (kk % RUN == 0u) xv = RF4(xa + uint64_t((ch * 64u + kk) * MM_N) * 4u).v[0];
                float q = w_val(hh, k);
                [[unroll]] for (uint i = 0; i < MM_N; i++) {
                    uint at = (kk % RUN) * MM_N + i;
                    s[i] += q * subgroupBroadcast(xv[at & 3u], at >> 2);
                }
            }
            [[unroll]] for (uint i = 0; i < MM_N; i++) acc[i] += w_scale * s[i];
        }
    }
    if (row >= pc.M) return;
    [[unroll]] for (uint i = 0; i < MM_N; i++) {
        WF yp = WF(pc.y + uint64_t((p0 + i) * pc.y_stride + row) * 4u);
        yp.v[0] = (pc.flags & 1u) != 0u ? yp.v[0] + acc[i] : acc[i];
    }
}
