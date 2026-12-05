// Matrix·Vektor (Decode, NCOLS Spalten): y[c][row] = Σ_k W[row][k] · x[c][k]
// Eine Subgruppe rechnet R benachbarte Zeilen (x wird einmal geladen und fuer alle R Zeilen genutzt).
// KS > 1: KS Subgruppen teilen sich dieselben R Zeilen und je einen Teil von K (mehr Parallelitaet fuer
// kleine Matrizen); Zusammenfassung ueber Shared Memory.
// Erwartet aus der Formatdatei: dot_rows(x_addr, x_stride, K) auf rows_a[R] → acc[r*NCOLS + c].

layout(push_constant, scalar) uniform PC {
    uint64_t w;      // Gewichte (Zeile 0)
    uint64_t x;      // x[c][k] f32, Spalte c bei x + c*x_stride*4
    uint64_t y;      // y[c][row] f32
    uint K;          // Eingangslaenge
    uint M;          // Anzahl Zeilen
    uint row_bytes;  // Bytes je Gewichtszeile
    uint x_stride;   // Floats je x-Spalte
    uint y_stride;   // Floats je y-Spalte
    uint flags;      // Bit0: y += statt y =
} pc;

shared float part[KS > 1u ? 32u * R * NCOLS : 1u];

void main() {
    uint groups = gl_NumSubgroups / KS;
    uint rg = gl_SubgroupID / KS;
    g_ks = gl_SubgroupID % KS;
    g_nks = KS;
    uint row0 = (wg_linear() * groups + rg) * R;
    if (KS == 1u && row0 >= pc.M) return;
    for (uint r = 0; r < R; r++) rows_a[r] = pc.w + uint64_t(min(row0 + r, pc.M - 1u)) * pc.row_bytes;
    for (uint i = 0; i < R * NCOLS; i++) acc[i] = 0.0;
    dot_rows(pc.x, pc.x_stride, pc.K);
    for (uint i = 0; i < R * NCOLS; i++) acc[i] = subgroupAdd(acc[i]);
    if (KS > 1u) {
        if (subgroupElect())
            for (uint i = 0; i < R * NCOLS; i++) part[gl_SubgroupID * R * NCOLS + i] = acc[i];
        barrier();
        if (g_ks != 0u) return;
        for (uint j = 1; j < KS; j++)
            for (uint i = 0; i < R * NCOLS; i++) acc[i] += part[(gl_SubgroupID + j) * R * NCOLS + i];
    }
    if (subgroupElect()) {
        for (uint r = 0; r < R; r++) {
            if (row0 + r >= pc.M) break;
            for (uint c = 0; c < NCOLS; c++) {
                WF yp = WF(pc.y + uint64_t(c * pc.y_stride + row0 + r) * 4u);
                float s = acc[r * NCOLS + c];
                if ((pc.flags & 1u) != 0u) s += yp.v[0];
                yp.v[0] = s;
            }
        }
    }
}
