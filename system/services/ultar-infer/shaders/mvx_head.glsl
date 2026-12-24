// Gemeinsamer Kopf der Kerne mit 8-Bit-Aktivierungen und "Einheiten" (Agent D):
// Integer-Skalarprodukt mit Akkumulator (OpSDotAccSat → dp4a), Ladetypen mit 4-Byte-Ausrichtung
// (LSC laedt uvec4 auch von nur 4-Byte-ausgerichteten Adressen in einem Zugriff).
// KX = K als Spezialisierungskonstante: feste Schleifenlaenge, Spaltenversaetze als Konstanten (gemessen −0..6 %
// Befehle; Sofortwerte im Ladebefehl nutzt der Uebersetzer fuer 64-Bit-Adressen auf Gfx12 nicht, siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil D)).
#extension GL_EXT_spirv_intrinsics : require
spirv_instruction(extensions = ["SPV_KHR_integer_dot_product"], capabilities = [6019, 6018], id = 4453)
int sdotacc4x8(uint a, uint b, int c, spirv_literal int fmt);
int sdota(uint a, uint b, int c) { return sdotacc4x8(a, b, c, 0); }

layout(constant_id = 5) const uint KX = 2048;

layout(buffer_reference, scalar, buffer_reference_align = 4) readonly buffer RU4a { uvec4 v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 8) readonly buffer RF2 { vec2 v[]; };

// x der aktuellen Einheit und Spalte (gesetzt von x_load)
uvec4 xv[4];
vec4 xdv;
vec4 xsv;

// 64 Byte x (4 × uvec4) ab 16-Byte-ausgerichteter Adresse. (Versuch mit u64vec4 = 2 Zugriffen à 32 Byte:
// der Uebersetzer teilt wieder in 4 × 16 Byte, gleiche Befehlszahl – siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil D))
void x_load64(uint64_t a) {
    RU4 p = RU4(a);
    xv[0] = p.v[0];
    xv[1] = p.v[1];
    xv[2] = p.v[2];
    xv[3] = p.v[3];
}

// K-Quant-Skala und -Minimum des Unterblocks is (0..7) aus den 12 Skalenbytes (h.y, h.z, h.w), ohne Verzweigung
vec2 ksm(uvec4 h, uint is) {
    uint sh = 8u * (is & 3u);
    uint Y = (h.y >> sh) & 0xFFu, Z = (h.z >> sh) & 0xFFu, W = (h.w >> sh) & 0xFFu;
    bool lo = is < 4u;
    uint sc = lo ? (Y & 63u) : ((W & 15u) | ((Y >> 6) << 4));
    uint mn = lo ? (Z & 63u) : ((W >> 4) | ((Z >> 6) << 4));
    return vec2(float(sc), float(mn));
}

// Format-Teil (dotx_*.glsl) liefert fuer eine Einheit u (64 Werte einer Zeile):
//   w_load(r, Zeilenadresse, u)  Gewichte der Einheit fuer Zeilenplatz r in Register
//   x_load(q, d, s, u, c)        8-Bit-x der Einheit fuer Spalte c (q/d/s = Anfang Spalte 0 der QAct-Teile,
//                                Spaltenabstand KX Bytes bzw. KX/32 Floats)
//   w_dot(r)                     Beitrag Zeile r · x (nach x_load)
