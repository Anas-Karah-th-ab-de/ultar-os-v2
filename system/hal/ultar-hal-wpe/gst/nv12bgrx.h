/* NV12 -> BGRx (BT.601, limited range), one row; the chroma row belongs to two picture rows.
 * NEON for 16 pixels at a time where the compiler targets it, plain C for the rest. */
#include <stdint.h>
#if defined(__ARM_NEON) || defined(__ARM_NEON__)
#include <arm_neon.h>
#endif

static inline uint8_t umd_clamp(int v) { return v < 0 ? 0 : v > 255 ? 255 : (uint8_t)v; }

static void umd_nv12_row_bgrx(const uint8_t *y, const uint8_t *uv, uint8_t *dst, int width) {
  int x = 0;
#if defined(__ARM_NEON) || defined(__ARM_NEON__)
  const int16x8_t c16 = vdupq_n_s16(16), c128 = vdupq_n_s16(128);
  for (; x + 16 <= width; x += 16) {
    uint8x16_t yy = vld1q_u8(y + x);
    uint8x8x2_t c = vld2_u8(uv + x);
    int16x8_t u = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(c.val[0])), c128);
    int16x8_t v = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(c.val[1])), c128);
    int16x8_t rv = vmulq_n_s16(v, 51);
    int16x8_t g = vmlaq_n_s16(vmulq_n_s16(u, -13), v, -26);
    int16x8_t bu = vmulq_n_s16(u, 65);
    int16x8x2_t r2 = vzipq_s16(rv, rv), g2 = vzipq_s16(g, g), b2 = vzipq_s16(bu, bu);
    for (int h = 0; h < 2; h++) {
      uint8x8_t part = h ? vget_high_u8(yy) : vget_low_u8(yy);
      int16x8_t l = vmulq_n_s16(vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(part)), c16), 37);
      uint8x8x4_t out;
      out.val[0] = vqrshrun_n_s16(vaddq_s16(l, b2.val[h]), 5);
      out.val[1] = vqrshrun_n_s16(vaddq_s16(l, g2.val[h]), 5);
      out.val[2] = vqrshrun_n_s16(vaddq_s16(l, r2.val[h]), 5);
      out.val[3] = vdup_n_u8(255);
      vst4_u8(dst + 4 * (x + 8 * h), out);
    }
  }
#endif
  for (; x < width; x++) {
    int l = 37 * (y[x] - 16);
    int u = uv[x & ~1] - 128, v = uv[(x & ~1) + 1] - 128;
    dst[4 * x + 0] = umd_clamp((l + 65 * u + 16) >> 5);
    dst[4 * x + 1] = umd_clamp((l - 13 * u - 26 * v + 16) >> 5);
    dst[4 * x + 2] = umd_clamp((l + 51 * v + 16) >> 5);
    dst[4 * x + 3] = 255;
  }
}
