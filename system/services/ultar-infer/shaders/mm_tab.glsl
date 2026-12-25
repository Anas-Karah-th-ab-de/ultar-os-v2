// Tabelle der Experten eines breiten Blocks (geschrieben von `mm_group`), u32. Paare (Spalte, Platz) ≤ MM_P, sortiert
// nach Experten, bei Gleichstand nach Paar. Jeder Experte zerfaellt in Einheiten zu 8, 4, 2 und 1 Paaren.
// [0] Zahl der Einheiten, dann je Einheit (Experte | Groesse << 16, erste Stelle).
const uint MM_P = 2048u;
const uint MM_POS = 1u + 2u * MM_P;             // [Paar] → Stelle
const uint MM_COL = MM_POS + MM_P;              // [Stelle] → Spalte
const uint MM_UNIT = MM_COL + MM_P;             // [Stelle] → erste Stelle ihrer Einheit | Groesse << 16
