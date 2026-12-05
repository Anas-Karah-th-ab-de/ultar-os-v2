// Einheiten-Schleife einer Zeile fuer alle NCOLS Spalten (R = 1), Format ueber umbenannte
// w_load/x_load/w_dot (siehe mvm.comp). Ergebnis in acc[c].
void mvm_unit_loop(uint64_t ra, uint ul, uint lpr) {
    for (uint u = ul; u < KX / 64u; u += lpr) {
        w_load(0u, ra, u);
        for (uint c = 0; c < NCOLS; c++) {
            x_load(pc.xq, pc.xd, pc.xs, u, c);
            acc[c] += w_dot(0u);
        }
    }
}
