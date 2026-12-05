// Gemeinsame Hilfen der MoE-Kerne mit 8-Bit-x (Agent D): Experten-Masken ueber alle (Spalte, Platz)-Paare.
// Paar p = c·n_used + s (hoechstens 64 Paare je Aufruf). Jede Lane prueft die Paare lane, lane+SG, …
// und eine Ballot-Maske ergibt alle Paare mit demselben Experten e.

// Maske (Bit p) aller Paare mit Experte e
uint64_t pairs_with(uint64_t ids, uint np, uint e) {
    uint64_t m = 0ul;
    uint SG = gl_SubgroupSize;
    for (uint b = 0; b < np; b += SG) {
        uint p = b + gl_SubgroupInvocationID;
        bool hit = p < np && RU(ids).v[min(p, np - 1u)] == e;
        uvec4 bl = subgroupBallot(hit);
        uint64_t w = uint64_t(bl.x) | (uint64_t(bl.y) << 32);
        if (SG < 64u) w &= (uint64_t(1) << SG) - 1ul;
        m |= w << b;
    }
    return m;
}

// Platz s des Experten in Spalte c laut Maske (−1 = nicht gewaehlt)
int slot_of(uint64_t m, uint c, uint n_used) {
    uint bits = uint(m >> (c * n_used)) & ((1u << n_used) - 1u);
    return bits == 0u ? -1 : findLSB(bits);
}
