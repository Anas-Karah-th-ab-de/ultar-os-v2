// Matvec mit 8-Bit-Aktivierungen fuer NCOLS Spalten, jedes Gewicht wird genau einmal gelesen (Agent D).
// Eine Lane rechnet je Schritt eine Einheit (64 Werte einer Zeile) fuer R Zeilen: Gewichte der R Zeilen
// in Register, dann je Spalte x der Einheit laden und fuer alle R Zeilen nutzen.
// Lanes je Zeile lpr = min(K/64, Subgruppe) (Zweierpotenz oder Vielfaches der Subgruppe); bei kleinem K
// rechnen Subgruppe/lpr Zeilengruppen nebeneinander. Summe ueber die lpr Lanes per Shuffle-Xor.
// Push-Konstanten wie mvq (mvq_head.glsl): x in QAct-Ablage, Spalte c: q + c·K, d/s + c·K/32·4.
void main() {
    uint SG = gl_SubgroupSize;
    const uint U = KX / 64u;
    uint lpr = U >= SG ? SG : (1u << findMSB(2u * U - 1u));
    uint slots = SG / lpr;
    uint lane = gl_SubgroupInvocationID;
    uint slot = lane / lpr, ul = lane - slot * lpr;
    uint sgi = wg_linear() * gl_NumSubgroups + gl_SubgroupID;
    if (sgi * slots * R >= pc.M) return;
    uint row0 = (sgi * slots + slot) * R;
    for (uint r = 0; r < R; r++) rows_a[r] = pc.w + uint64_t(min(row0 + r, pc.M - 1u)) * pc.row_bytes;
    for (uint i = 0; i < R * NCOLS; i++) acc[i] = 0.0;
    for (uint u = ul; u < U; u += lpr) {
        for (uint r = 0; r < R; r++) w_load(r, rows_a[r], u);
        for (uint c = 0; c < NCOLS; c++) {
            x_load(pc.xq, pc.xd, pc.xs, u, c);
            for (uint r = 0; r < R; r++) acc[r * NCOLS + c] += w_dot(r);
        }
    }
    for (uint i = 0; i < R * NCOLS; i++)
        for (uint m = lpr >> 1; m > 0u; m >>= 1) acc[i] += subgroupShuffleXor(acc[i], m);
    if (ul == 0u) {
        for (uint r = 0; r < R; r++) {
            if (row0 + r >= pc.M) break;
            for (uint c = 0; c < NCOLS; c++) {
                WF yp = WF(pc.y + uint64_t(c * pc.y_stride + row0 + r) * 4u);
                float s = acc[r * NCOLS + c];
                if ((pc.flags & 2u) != 0u) s *= sigmoid(RF(pc.g).v[c]);
                if ((pc.flags & 1u) != 0u) s += yp.v[0];
                yp.v[0] = s;
            }
        }
    }
}
