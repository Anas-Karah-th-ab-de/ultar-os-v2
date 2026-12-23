// Sicherheit eines Entwurfs: p = 1 / Σ exp(x_i − max). Je Abschnitt (max, Σ exp(x − max)), dann zusammenfassen.
shared vec2 conf_red[64];
// (max, Summe relativ zu max) zweier Teile
vec2 conf_join(vec2 a, vec2 b) {
    float m = max(a.x, b.x);
    return vec2(m, a.y * exp(a.x - m) + b.y * exp(b.x - m));
}
vec2 conf_wg(float m, float s) {
    float sm = subgroupMax(m);
    float ss = subgroupAdd(s * exp(m - sm));
    if (subgroupElect()) conf_red[gl_SubgroupID] = vec2(sm, ss);
    barrier();
    vec2 r = conf_red[0];
    for (uint i = 1; i < gl_NumSubgroups; i++) r = conf_join(r, conf_red[i]);
    return r;
}
