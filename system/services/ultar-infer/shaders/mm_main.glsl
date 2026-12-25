// Matrix × viele Spalten mit f32-x (5.1g d, Prompt in breiten Bloecken): eine Lane rechnet eine Zeile, eine Subgruppe
// also gl_SubgroupSize Zeilen gegen N Spalten zugleich. Das Gewicht wird einmal je Zeile gelesen und in f32 gewandelt
// und dann fuer alle N Spalten benutzt; x kommt gepackt (die N Spalten eines k nebeneinander, `mm_pack`), ein
// Ladezugriff der Subgruppe bringt 64 Werte, die jede Lane per Broadcast mit fester Lane liest – keine Kopie in Registern.
// Teilsummen je 32 Werte halten den Rundungsfehler so klein wie bei den Kernen je Spalte (`mvf`, `moef`).
// Das Ergebnis einer Spalte haengt nicht von den anderen Spalten der Einheit ab.
//
// Einheit u: dicht (`units` = 0) die Spalten u·N … u·N + N − 1, sonst der Eintrag u der Tabelle aus `mm_group`:
// (Experte, erste Stelle p0) – N Paare (Spalte, Platz) mit demselben Experten.
// Raster: x = Einheiten, y = Zeilenbloecke: dieselben Zeilen rechnen fuer alle Einheiten zur selben Zeit (dicht:
// Gewichte aus dem Cache).
//
// Das Format liefert `w_load(row, ch, hh)` (32 Werte ab 64·ch + 32·hh), `w_val(hh, k)` (Wert k, 0..31) und
// `w_scale` (Faktor der 32 Werte).
layout(local_size_x_id = 0) in;

layout(push_constant, scalar) uniform PC {
    uint64_t w;      // Gewichte (Experte 0, Zeile 0)
    uint64_t es;     // Bytes je Experte
    uint64_t xp;     // f32 [p·KX + k·N + i], p = erste Stelle der Einheit
    uint64_t units;  // 0: dicht; sonst u32 [0] Anzahl, dann je Einheit (Experte, p0)
    uint64_t y;      // f32 [Stelle][y_stride]
    uint M;          // Zeilen
    uint row_bytes;
    uint y_stride;
    uint flags;      // Bit0: y += statt y =
} pc;

const uint XR = 64u / N;  // k-Werte je Ladezugriff

float acc[N], s[N];
vec4 xv;

// 32 Werte der Zeile gegen alle Spalten; xa = Adresse des Werts (ch, hh, 0) dieser Lane
void run32(uint64_t ra, uint64_t xa, uint ch, const uint hh) {
    w_load(ra, ch, hh);
    [[unroll]] for (uint i = 0; i < N; i++) s[i] = 0.0;
    [[unroll]] for (uint k = 0; k < 32u; k++) {
        uint kk = 32u * hh + k;
        if (kk % XR == 0u) xv = RF4(xa + uint64_t((ch * 64u + kk) * N) * 4u).v[0];
        float q = w_val(hh, k);
        [[unroll]] for (uint i = 0; i < N; i++) {
            uint at = (kk % XR) * N + i;
            s[i] += q * subgroupBroadcast(xv[at & 3u], at >> 2);
        }
    }
    float f = w_scale;
    [[unroll]] for (uint i = 0; i < N; i++) acc[i] += f * s[i];
}

void main() {
    uint row = (gl_WorkGroupID.y * gl_NumSubgroups + gl_SubgroupID) * gl_SubgroupSize + gl_SubgroupInvocationID;
    uint u = gl_WorkGroupID.x, e = 0u, p0 = u * N;
    if (pc.units != 0ul) {
        RU t = RU(pc.units);
        if (u >= t.v[0]) return;
        e = t.v[1u + 2u * u];
        p0 = t.v[2u + 2u * u];
    }
    if (row - gl_SubgroupInvocationID >= pc.M) return;
    uint64_t ra = pc.w + uint64_t(e) * pc.es + uint64_t(min(row, pc.M - 1u)) * pc.row_bytes;
    uint64_t xa = pc.xp + uint64_t(p0 * KX + gl_SubgroupInvocationID * 4u) * 4u;
    [[unroll]] for (uint i = 0; i < N; i++) acc[i] = 0.0;
    for (uint ch = 0; ch < KX / 64u; ch++) {
        run32(ra, xa, ch, 0u);
        run32(ra, xa, ch, 1u);
    }
    if (row >= pc.M) return;
    [[unroll]] for (uint i = 0; i < N; i++) {
        WF yp = WF(pc.y + uint64_t((p0 + i) * pc.y_stride + row) * 4u);
        yp.v[0] = (pc.flags & 1u) != 0u ? yp.v[0] + acc[i] : acc[i];
    }
}
