// Tabelle der Experten eines breiten Blocks (geschrieben von `mm_group`), u32. P = Paare (Spalte, Platz) ≤ MM_P.
// Sortiert nach Experten, bei Gleichstand nach Paar. Jeder Experte zerfaellt in Einheiten zu 8, 4, 2 und 1 Paaren;
// je Groesse eine Liste [0] Anzahl, dann je Einheit (Experte, erste Stelle).
const uint MM_P = 2048u;
const uint MM_LIST = 520u;                      // Woerter je Liste: Liste i (Groesse 8 >> i) ab i · MM_LIST
const uint MM_POS = 4u * MM_LIST;               // [Paar] → Stelle
const uint MM_COL = MM_POS + MM_P;              // [Stelle] → Spalte
const uint MM_UNIT = MM_COL + MM_P;             // [Stelle] → erste Stelle ihrer Einheit | Groesse << 16
