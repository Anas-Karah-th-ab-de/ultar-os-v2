// Hauptteil der Matvec-Kerne mit 8-Bit-Aktivierungen (Kopf: mvq_head.glsl, Format: dotq_*.glsl).
// Eine Subgruppe rechnet R Zeilen.
void main() {
    uint row0 = (wg_linear() * gl_NumSubgroups + gl_SubgroupID) * R;
    if (row0 >= pc.M) return;
    for (uint r = 0; r < R; r++) rows_a[r] = pc.w + uint64_t(min(row0 + r, pc.M - 1u)) * pc.row_bytes;
    for (uint i = 0; i < R * NCOLS; i++) acc[i] = 0.0;
    dot_rows(pc.K);
    for (uint r = 0; r < R; r++) {
        for (uint c = 0; c < NCOLS; c++) {
            float s = subgroupAdd(acc[r * NCOLS + c]);
            if (subgroupElect() && row0 + r < pc.M) {
                WF yp = WF(pc.y + uint64_t(c * pc.y_stride + row0 + r) * 4u);
                if ((pc.flags & 1u) != 0u) s += yp.v[0];
                yp.v[0] = s;
            }
        }
    }
}
