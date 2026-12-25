#!/bin/sh
# Erzeugt die Kern-Dateien je Format (mv_*, mvq_*, mvx_*, moe_*, moex_*) aus den gemeinsamen Teilen.
set -e
cd "$(dirname "$0")/../shaders"
sed -i '/subgroup_extended_types_int64/d' topk.comp argmax.glsl
hdr() {
cat <<EOF
#version 460
// Erzeugt von tools/gen-shaders.sh – nicht von Hand aendern. Format $1, Teil $2.
#include "common.glsl"
layout(local_size_x_id = 0) in;
layout(constant_id = 1) const uint NCOLS = 1;
layout(constant_id = 2) const uint R = 1;
layout(constant_id = 4) const uint KS = 1;
uint64_t rows_a[R];
float acc[R * NCOLS];
uint g_ks = 0, g_nks = 1;
EOF
}
for t in q8_0 q4_k q5_k q6_k q6_kx f32 bf16; do
  { hdr $t mv_main; echo "#include \"dot_$t.glsl\""; echo '#include "mv_main.glsl"'; } > mv_$t.comp
done
for t in q8_0 q4_k q5_k; do
  { hdr $t mvq_main; echo '#include "mvq_head.glsl"'; echo "#include \"dotq_$t.glsl\""; echo '#include "mvq_main.glsl"'; } > mvq_$t.comp
done
# Agent D: Einheiten-Kerne mit 8-Bit-x (alle Spalten je Gewichtslesen)
for t in q8_0 q4_k q5_k q6_k; do
  { hdr $t mvx_main; echo '#include "mvx_pc.glsl"'; echo '#include "mvx_head.glsl"'; echo "#include \"dotx_$t.glsl\""; echo '#include "mvx_main.glsl"'; } > mvx_$t.comp
  { hdr $t moex_gate_up; echo '#include "mvx_head.glsl"'; echo "#include \"dotx_$t.glsl\""; echo '#include "moex_gate_up.glsl"'; } > moex_gate_up_$t.comp
  { hdr $t moex_down; echo '#include "mvx_head.glsl"'; echo "#include \"dotx_$t.glsl\""; echo '#include "moex_down.glsl"'; } > moex_down_$t.comp
done
for t in q8_0 q4_k q5_k q6_k q6_kx; do
  { hdr $t moe_gate_up; echo "#include \"dot_$t.glsl\""; echo '#include "moe_gate_up.glsl"'; } > moe_gate_up_$t.comp
  { hdr $t moe_down; echo "#include \"dot_$t.glsl\""; echo '#include "moe_down.glsl"'; } > moe_down_$t.comp
done
# 5.1g (c): MoE mit f32-x in Einheiten-Bauart (16 Byte je Lane, R Zeilen je Subgruppe, x einmal je Einheit)
for t in q4_k q5_k; do
  for p in gate_up down; do
    { printf '#version 460\n// Erzeugt von tools/gen-shaders.sh – nicht von Hand aendern. Format %s, Teil moef_%s.\n' $t $p
      echo '#include "common.glsl"'; echo 'layout(local_size_x_id = 0) in;'
      echo 'layout(constant_id = 2) const uint R = 4;'
      echo "#include \"dotf_$t.glsl\""; echo "#include \"moef_$p.glsl\""; } > moef_${p}_$t.comp
  done
done
# 5.1g (d): breite Prompt-Bloecke, eine Lane je Zeile, N Spalten je Subgruppe
for t in q8_0 q4_k q5_k q6_k f32; do
  { printf '#version 460\n// Erzeugt von tools/gen-shaders.sh – nicht von Hand aendern. Format %s, Teil mm.\n' $t
    echo '#include "mm_head.glsl"'; echo "#include \"mm_w_$t.glsl\""; echo '#include "mm_main.glsl"'; } > mm_$t.comp
done
ls
