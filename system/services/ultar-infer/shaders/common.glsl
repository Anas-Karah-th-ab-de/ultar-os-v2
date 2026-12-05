// Gemeinsame Kopfzeilen aller Rechenkerne (Agent B).
// Alle Daten werden ueber Geraeteadressen (GL_EXT_buffer_reference) angesprochen.
#extension GL_EXT_buffer_reference : require
#extension GL_EXT_shader_explicit_arithmetic_types : require
#extension GL_EXT_shader_16bit_storage : require
#extension GL_EXT_shader_8bit_storage : require
#extension GL_EXT_scalar_block_layout : require
#extension GL_KHR_shader_subgroup_basic : require
#extension GL_KHR_shader_subgroup_arithmetic : require
#extension GL_KHR_shader_subgroup_ballot : require
#extension GL_KHR_shader_subgroup_shuffle : require
#extension GL_KHR_shader_subgroup_shuffle_relative : require
#extension GL_EXT_shader_subgroup_extended_types_int64 : require

layout(buffer_reference, scalar, buffer_reference_align = 16) readonly buffer RU4 { uvec4 v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 8) readonly buffer RU2 { uvec2 v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 4) readonly buffer RU { uint v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 2) readonly buffer RU16 { uint16_t v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 4) readonly buffer RF { float v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 16) readonly buffer RF4 { vec4 v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 4) buffer WF { float v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 4) buffer WU { uint v[]; };
layout(buffer_reference, scalar, buffer_reference_align = 8) buffer WU64 { uint64_t v[]; };

// Lineare Arbeitsgruppennummer (Raster x·y)
uint wg_linear() { return gl_WorkGroupID.x + gl_WorkGroupID.y * gl_NumWorkGroups.x; }

float silu(float x) { return x / (1.0 + exp(-x)); }
float sigmoid(float x) { return 1.0 / (1.0 + exp(-x)); }

// Summe der 4 Komponenten
float hsum(vec4 v) { return (v.x + v.y) + (v.z + v.w); }

// 4 vorzeichenlose Bytes eines Worts als vec4
vec4 u8x4(uint w) { return vec4(unpack8(w)); }
// 4 vorzeichenbehaftete Bytes eines Worts als vec4
vec4 i8x4(uint w) { return vec4(unpack8(int(w))); }
