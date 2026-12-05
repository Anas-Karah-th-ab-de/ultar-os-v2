// Push-Konstanten der Einheiten-Matvec-Kerne mvx_* (Agent D)
layout(push_constant, scalar) uniform PC {
    uint64_t w;      // Gewichte (Zeile 0)
    uint64_t xq;     // QAct: int8 [c][K]
    uint64_t xd;     // f32 [c][K/32] Skala
    uint64_t xs;     // f32 [c][K/32] Blocksumme d·Σq
    uint64_t y;      // f32 [c][row] (Abstand y_stride)
    uint64_t g;      // Bit1: Gate-Skalar je Spalte (f32 [c]), Ergebnis · sigmoid(g[c])
    uint K;
    uint M;
    uint row_bytes;
    uint y_stride;
    uint flags;      // Bit0: y += statt y =, Bit1: · sigmoid(g[c])
} pc;
