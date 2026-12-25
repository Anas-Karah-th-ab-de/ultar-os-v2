// Matrix × viele Spalten mit f32-x (5.1g d, Prompt in breiten Bloecken): eine Lane rechnet eine Zeile, eine Subgruppe
// also gl_SubgroupSize Zeilen gegen bis zu 8 Spalten zugleich. Das Gewicht wird je Einheit einmal gelesen und nach f32
// gewandelt und dann fuer alle ihre Spalten benutzt; x kommt gepackt (die Spalten eines k nebeneinander, `mm_pack`): ein
// Ladezugriff der Subgruppe bringt 64 Werte, die jede Lane per Broadcast mit fester Lane liest – keine Kopie in Registern.
// Teilsummen je 32 Werte halten den Rundungsfehler so klein wie bei den Kernen je Spalte (`mvf`, `moef`).
// Das Ergebnis einer Spalte haengt nicht von den anderen Spalten der Einheit ab.
//
// Einheit u: dicht die Spalten 8u … 8u + 7, sonst der Eintrag u der Tabelle aus `mm_group`: 8, 4, 2 oder 1 Plaetze
// fuer Paare (Spalte, Expertenplatz) mit demselben Experten. Raster: x = Einheiten, y = Zeilenbloecke – dieselben Zeilen rechnen fuer alle
// Einheiten (bzw. alle Einheiten eines Experten, sie stehen nebeneinander) zur selben Zeit: der Speicher wird einmal
// gelesen, die uebrigen Einheiten finden die Gewichte im Cache.
//
// Das Format liefert `w_load(row, ch, hh)` (32 Werte ab 64·ch + 32·hh), `w_val(hh, k)` (Wert k, 0..31) und
// `w_scale` (Faktor der 32 Werte).
layout(local_size_x_id = 0) in;

layout(push_constant, scalar) uniform PC {
    uint64_t w;      // Gewichte (Experte 0, Zeile 0)
    uint64_t es;     // Bytes je Experte
    uint64_t xp;     // f32 [p0·KX + k·n + i], p0 = erste Stelle der Einheit, n = ihre Groesse
    uint64_t units;  // u32 [0] Anzahl, dann je Einheit (Experte | Groesse << 16, p0); dicht unbenutzt
    uint64_t y;      // f32 [Stelle][y_stride]
    uint M;          // Zeilen
    uint row_bytes;
    uint y_stride;
    uint flags;      // Bit0: y += statt y =
} pc;

// Die vier Groessen als Spezialisierungskonstanten, die niemand setzt: so rollt erst der Treiber die Schleifen auf und
// die eingebetteten Kerne bleiben klein (je Format rund 15 statt 100 KB).
layout(constant_id = 3) const uint N8 = 8u;
layout(constant_id = 4) const uint N4 = 4u;
layout(constant_id = 5) const uint N2 = 2u;
layout(constant_id = 6) const uint N1 = 1u;
#define MM_N N8
#define MM_FN unit8
#include "mm_unit.glsl"
#undef MM_N
#undef MM_FN
#define MM_N N4
#define MM_FN unit4
#include "mm_unit.glsl"
#undef MM_N
#undef MM_FN
#define MM_N N2
#define MM_FN unit2
#include "mm_unit.glsl"
#undef MM_N
#undef MM_FN
#define MM_N N1
#define MM_FN unit1
#include "mm_unit.glsl"

void main() {
    uint first = (gl_WorkGroupID.y * gl_NumSubgroups + gl_SubgroupID) * gl_SubgroupSize;
    uint u = gl_WorkGroupID.x, e = 0u, p0 = u * 8u, n = 8u;
    if (first >= pc.M) return;
    if (!DENSE) {
        RU t = RU(pc.units);
        if (u >= t.v[0]) return;
        uint en = t.v[1u + 2u * u];
        e = en & 0xFFFFu;
        n = en >> 16;
        p0 = t.v[2u + 2u * u];
    }
    uint row = first + gl_SubgroupInvocationID;
    uint64_t ra = pc.w + uint64_t(e) * pc.es + uint64_t(min(row, pc.M - 1u)) * pc.row_bytes;
    uint64_t xa = pc.xp + uint64_t(p0 * KX + gl_SubgroupInvocationID * 4u) * 4u;
    if (DENSE || n == 8u) unit8(ra, xa, row, p0);
    else if (n == 4u) unit4(ra, xa, row, p0);
    else if (n == 2u) unit2(ra, xa, row, p0);
    else unit1(ra, xa, row, p0);
}
