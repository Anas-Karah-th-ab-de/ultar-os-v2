// MoE down mit gewichteter Summe: y[c][row] (+)= Σ_s wts[c][s] · (down_e · h[c][s]), e = ids[c][s].
// Raster: x = Zeilenbloecke (eine Subgruppe je Zeile), z = Spalte c. Keine Atomics noetig.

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
    uint flags;      // Bit0: y += statt y =
} pc;

void main() {
    uint row = wg_linear() * gl_NumSubgroups + gl_SubgroupID;
    uint col = gl_WorkGroupID.z;
    if (row >= pc.M) return;
    float tot = 0.0;
    for (uint s = 0; s < pc.n_used; s++) {
        uint e = RU(pc.ids).v[col * pc.n_used + s];
        float wt = RF(pc.wts).v[col * pc.n_used + s];
        rows_a[0] = pc.w + uint64_t(e) * pc.es + uint64_t(row) * pc.row_bytes;
        acc[0] = 0.0;
        dot_rows(pc.h + uint64_t((col * pc.n_used + s) * pc.K) * 4u, 0u, pc.K);
        tot += wt * acc[0];
    }
    float r = subgroupAdd(tot);
    if (subgroupElect()) {
        WF yp = WF(pc.y + uint64_t(col * pc.y_stride + row) * 4u);
        if ((pc.flags & 1u) != 0u) r += yp.v[0];
        yp.v[0] = r;
    }
}
