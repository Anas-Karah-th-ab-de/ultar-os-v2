// Tabelle der Experten eines breiten Blocks (geschrieben von `mm_group`), u32. Paar p = (Spalte, Platz), hoechstens MM_P.
// Jeder Experte bekommt Einheiten zu 8 Paaren, der Rest eine zu 1, 2, 4 oder 8: aufgerundet, denn ein leerer Platz
// kostet weniger als noch einmal dasselbe Gewicht zu wandeln. Stellen zaehlen die Plaetze aller Einheiten hintereinander.
// [0] Zahl der Einheiten, dann je Einheit (Experte | Groesse << 16, erste Stelle).
const uint MM_P = 2048u;
const uint MM_U = MM_P / 8u + 256u;
const uint MM_POS = 1u + 2u * MM_U;             // [Paar] → Stelle
const uint MM_UNIT = MM_POS + MM_P;             // [Paar] → erste Stelle seiner Einheit | Groesse << 16
