// MoE down gruppiert (Agent C): je verschiedenem Experten u und Zeile eine Subgruppe, alle NCOLS Spalten
// (x = hg[u][c][K]); Teilergebnis p[u][c][row] = down_e · hg[u][c] (nur Spalten der Maske).
// Gewichtete Summe ueber die Plaetze in fester Reihenfolge folgt in moeg_combine.

layout(push_constant, scalar) uniform PC {
    uint64_t w;      // down_exps
    uint64_t hg;     // f32 [u][NCOLS][K]
    uint64_t grp;
    uint64_t p;      // f32 [u][NCOLS][M]
    uint64_t es;
    uint K;
    uint M;
    uint row_bytes;
} pc;

void main() {
    uint row = gl_WorkGroupID.x * gl_NumSubgroups + gl_SubgroupID;
    uint u = gl_WorkGroupID.y;
    if (row >= pc.M || u >= RU(pc.grp).v[0]) return;
    uint e = RU(pc.grp).v[16u + 2u * u];
    uint mask = RU(pc.grp).v[17u + 2u * u];
    rows_a[0] = pc.w + uint64_t(e) * pc.es + uint64_t(row) * pc.row_bytes;
    for (uint i = 0; i < R * NCOLS; i++) acc[i] = 0.0;
    dot_rows(pc.hg + uint64_t(u * NCOLS * pc.K) * 4u, pc.K, pc.K);
    for (uint c = 0; c < NCOLS; c++) {
        float s = subgroupAdd(acc[c]);
        if (subgroupElect() && (mask & (1u << c)) != 0u) WF(pc.p).v[(u * NCOLS + c) * pc.M + row] = s;
    }
}
