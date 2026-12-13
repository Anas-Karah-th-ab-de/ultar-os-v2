// MoE gate+up mit f32-x in Einheiten-Bauart: h[c][s][row] = silu(gate_e·x_c) · (up_e·x_c), e = ids[c][s].
// Raster: x = Zeilenbloecke (eine Subgruppe je R Zeilen, gate und up je Zeile), y = Expertenplatz s, z = Spalte c.
// Push-Konstanten wie moe_gate_up.glsl.

layout(push_constant, scalar) uniform PC {
    uint64_t wg;     // gate_exps (Experte 0, Zeile 0)
    uint64_t wu;     // up_exps
    uint64_t x;      // x[c][k]
    uint64_t ids;    // u32 [c][n_used]
    uint64_t h;      // f32 [c][n_used][M]
    uint64_t es;     // Bytes je Experte
    uint K;
    uint M;          // Zeilen je Experte
    uint row_bytes;
    uint n_used;
    uint x_stride;
} pc;

void main() {
    uint r0 = (gl_WorkGroupID.x * gl_NumSubgroups + gl_SubgroupID) * R;
    uint slot = gl_WorkGroupID.y, col = gl_WorkGroupID.z;
    if (r0 >= pc.M) return;
    uint e = RU(pc.ids).v[col * pc.n_used + slot];
    uint64_t base = uint64_t(e) * pc.es + uint64_t(r0) * pc.row_bytes;
    uint64_t xa = pc.x + uint64_t(col * pc.x_stride) * 4u;
    uint nr = min(R, pc.M - r0);
    float ag[R], au[R];
    for (uint r = 0; r < R; r++) {
        ag[r] = 0.0;
        au[r] = 0.0;
    }
    uint nu = pc.K >> 5;
    for (uint u = gl_SubgroupInvocationID; u < nu; u += gl_SubgroupSize) {
        unit_x(xa, u);
        for (uint r = 0; r < R; r++) {
            if (r < nr) {
                uint64_t off = base + uint64_t(r) * pc.row_bytes;
                ag[r] += unit_dot(pc.wg + off, u);
                au[r] += unit_dot(pc.wu + off, u);
            }
        }
    }
    uint64_t ho = uint64_t((col * pc.n_used + slot) * pc.M + r0);
    for (uint r = 0; r < R; r++) {
        float g = subgroupAdd(ag[r]);
        float v = subgroupAdd(au[r]);
        if (subgroupElect() && r < nr) WF(pc.h + (ho + r) * 4u).v[0] = silu(g) * v;
    }
}

