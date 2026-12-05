#!/bin/sh
# Erzeugt shaders/moeg_{gate_up,down}_<format>.comp (Agent C) aus dot_<format>.glsl + moeg_*.glsl
cd /root/rw/c-gpu/shaders
for part in gate_up down; do
  for t in q4_k q5_k q6_k q8_0; do
    d=$t; [ $t = q6_k ] && d=q6_kx
    r=1; [ $part = gate_up ] && r=2
    {
      echo '#version 460'
      echo "// Erzeugt von c-tools/gen-moeg.sh (Agent C) – Format $t, Teil moeg_$part."
      echo '#include "common.glsl"'
      echo 'layout(local_size_x_id = 0) in;'
      echo 'layout(constant_id = 1) const uint NCOLS = 1;'
      echo "layout(constant_id = 2) const uint R = $r;"
      echo 'uint64_t rows_a[R];'
      echo 'float acc[R * NCOLS];'
      echo 'uint g_ks = 0, g_nks = 1;'
      echo "#include \"dot_$d.glsl\""
      echo "#include \"moeg_$part.glsl\""
    } > moeg_${part}_$t.comp
  done
done
ls moeg_*
