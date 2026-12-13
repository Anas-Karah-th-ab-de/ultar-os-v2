// MoE down mit f32-x in Einheiten-Bauart: y[c][row] (+)= Σ_s wts[c][s] · (down_e · h[c][s]), e = ids[c][s].
// Raster: x = Zeilenbloecke (eine Subgruppe je R Zeilen), z = Spalte c. Push-Konstanten wie moe_down.glsl.

layout(push_constant, scalar) uniform PC {
    uint64_t w;      // down_exps (Experte 0, Zeile 0)
    uint64_t h;      // f32 [c][n_used][K]
    uint64_t ids;    // u32 [c][n_used]
    uint64_t wts;    // f32 [c][n_used]
    uint64_t y;      // f32 [c][M]
    uint64_t es;     // Bytes je Experte
    uint K;
    uint M;
    uint row_bytes;
    uint n_used;
    uint y_stride;
    uint flags;      // Bit0: y += statt y =; Bit1: + sw[c] · sy[c][row] (geteilter Experte, 5.1g Tempo)
    uint64_t sy;     // f32 [c][M] down des geteilten Experten (ohne Gewicht)
    uint64_t sw;     // f32 [c] Gewicht sigmoid(Gate) des geteilten Experten
} pc;

void main() {
    uint r0 = (wg_linear() * gl_NumSubgroups + gl_SubgroupID) * R;
    uint col = gl_WorkGroupID.z;
    if (r0 >= pc.M) return;
    uint nr = min(R, pc.M - r0);
    uint nu = pc.K >> 5;
    float tot[R];
    for (uint r = 0; r < R; r++) tot[r] = 0.0;
    for (uint s = 0; s < pc.n_used; s++) {
        uint e = RU(pc.ids).v[col * pc.n_used + s];
        float wt = RF(pc.wts).v[col * pc.n_used + s];
        uint64_t base = pc.w + uint64_t(e) * pc.es + uint64_t(r0) * pc.row_bytes;
        uint64_t xa = pc.h + uint64_t((col * pc.n_used + s) * pc.K) * 4u;
        float a[R];
        for (uint r = 0; r < R; r++) a[r] = 0.0;
        for (uint u = gl_SubgroupInvocationID; u < nu; u += gl_SubgroupSize) {
            unit_x(xa, u);
            for (uint r = 0; r < R; r++)
                if (r < nr) a[r] += unit_dot(base + uint64_t(r) * pc.row_bytes, u);
        }
        for (uint r = 0; r < R; r++) tot[r] += wt * a[r];
    }
    for (uint r = 0; r < R; r++) {
        float v = subgroupAdd(tot[r]);
        if (subgroupElect() && r < nr) {
            WF yp = WF(pc.y + uint64_t(col * pc.y_stride + r0 + r) * 4u);
            if ((pc.flags & 2u) != 0u) v += RF(pc.sw).v[col] * RF(pc.sy).v[col * pc.M + r0 + r];
            if ((pc.flags & 1u) != 0u) v += yp.v[0];
            yp.v[0] = v;
        }
    }
}

