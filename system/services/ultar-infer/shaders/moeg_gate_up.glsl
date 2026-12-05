// MoE gate+up gruppiert (Agent C): je verschiedenem Experten u (aus moeg_group) und Zeile eine Subgruppe;
// gate- und up-Zeile (R = 2) laufen ueber dot_rows fuer alle NCOLS Spalten (Gewichte einmal aus dem Speicher,
// je Spalte gleiche Rechnung wie bei einer Spalte → Ergebnis unabhaengig von der Blockzusammensetzung).
// Ausgabe hg[u][c][M] = silu(gate·x_c) · (up·x_c) fuer Spalten der Maske.
// Raster: x = Zeilenbloecke, y = u (bis NCOLS·n_used, ueberzaehlige enden sofort).

layout(push_constant, scalar) uniform PC {
    uint64_t wg;     // gate_exps
    uint64_t wu;     // up_exps
    uint64_t x;      // f32 [c][x_stride]
    uint64_t grp;    // moeg_group
    uint64_t hg;     // f32 [u][NCOLS][M]
    uint64_t es;     // Bytes je Experte
    uint K;
    uint M;
    uint row_bytes;
    uint x_stride;
} pc;

void main() {
    uint row = gl_WorkGroupID.x * gl_NumSubgroups + gl_SubgroupID;
    uint u = gl_WorkGroupID.y;
    if (row >= pc.M || u >= RU(pc.grp).v[0]) return;
    uint e = RU(pc.grp).v[16u + 2u * u];
    uint mask = RU(pc.grp).v[17u + 2u * u];
    uint64_t off = uint64_t(e) * pc.es + uint64_t(row) * pc.row_bytes;
    rows_a[0] = pc.wg + off;
    rows_a[R - 1u] = pc.wu + off;
    for (uint i = 0; i < R * NCOLS; i++) acc[i] = 0.0;
    dot_rows(pc.x, pc.x_stride, pc.K);
    for (uint c = 0; c < NCOLS; c++) {
        float g = subgroupAdd(acc[c]);
        float v = subgroupAdd(acc[(R - 1u) * NCOLS + c]);
        if (subgroupElect() && (mask & (1u << c)) != 0u) WF(pc.hg).v[(u * NCOLS + c) * pc.M + row] = silu(g) * v;
    }
}
