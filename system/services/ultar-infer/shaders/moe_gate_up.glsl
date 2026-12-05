// MoE gate+up verschmolzen: h[c][s][row] = silu(gate_e·x_c) · (up_e·x_c), e = ids[c][s].
// Raster: x = Zeilenbloecke (eine Subgruppe je Zeile), y = Expertenplatz s, z = Spalte c.
// gate- und up-Zeile laufen als zwei "Zeilen" (R = 2 per Spezialisierung) durch dot_rows, x wird einmal geladen.
// Experten-IDs liegen im Geraetespeicher (vom Router-Kern geschrieben).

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
    uint row = gl_WorkGroupID.x * gl_NumSubgroups + gl_SubgroupID;
    uint slot = gl_WorkGroupID.y, col = gl_WorkGroupID.z;
    if (row >= pc.M) return;
    uint e = RU(pc.ids).v[col * pc.n_used + slot];
    uint64_t off = uint64_t(e) * pc.es + uint64_t(row) * pc.row_bytes;
    rows_a[0] = pc.wg + off;
    rows_a[R - 1u] = pc.wu + off;  // R = 2 (Spezialisierung; Standardwert 1 nur fuer den Uebersetzer)
    acc[0] = 0.0;
    acc[R - 1u] = 0.0;
    dot_rows(pc.x + uint64_t(col * pc.x_stride) * 4u, 0u, pc.K);
    float g = subgroupAdd(acc[0]);
    float u = subgroupAdd(acc[R - 1u]);
    if (subgroupElect()) WF(pc.h).v[(col * pc.n_used + slot) * pc.M + row] = silu(g) * u;
}
