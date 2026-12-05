// Argmax-Schluessel: (geordnete Float-Bits << 32) | (~Index) → groesster Wert, bei Gleichstand kleinster Index.
uint64_t amax_key(float v, uint i) {
    uint u = floatBitsToUint(v);
    u = (u >> 31) != 0u ? ~u : (u | 0x80000000u);
    return (uint64_t(u) << 32) | uint64_t(0xFFFFFFFFu - i);
}

shared uint64_t amax_red[64];
uint64_t wg_maxk(uint64_t v) {
    v = subgroupMax(v);
    if (subgroupElect()) amax_red[gl_SubgroupID] = v;
    barrier();
    uint64_t r = amax_red[0];
    for (uint i = 1; i < gl_NumSubgroups; i++) r = max(r, amax_red[i]);
    return r;
}
