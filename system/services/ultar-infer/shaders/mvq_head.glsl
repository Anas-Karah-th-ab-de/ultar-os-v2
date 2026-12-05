// Kopf der Matvec-Kerne mit 8-Bit-Aktivierungen (quant_x) und Integer-Skalarprodukt
// (SPIR-V OpSDot, 4×8 Bit gepackt; per GL_EXT_spirv_intrinsics, da glslc 2023 GL_EXT_integer_dot_product nicht kennt).
#extension GL_EXT_spirv_intrinsics : require
spirv_instruction(extensions = ["SPV_KHR_integer_dot_product"], capabilities = [6019, 6018], id = 4450)
int sdot4x8(uint a, uint b, spirv_literal int fmt);
int sdot(uint a, uint b) { return sdot4x8(a, b, 0); }

layout(push_constant, scalar) uniform PC {
    uint64_t w;      // Gewichte (Zeile 0)
    uint64_t xq;     // int8 [c][K]
    uint64_t xd;     // f32 [c][K/32] Skala
    uint64_t xs;     // f32 [c][K/32] Blocksumme d·Σq
    uint64_t y;      // f32 [c][row]
    uint K;
    uint M;
    uint row_bytes;
    uint y_stride;
    uint flags;      // Bit0: y += statt y =
} pc;
