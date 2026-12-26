// EmbeddingGemma2 Q4: two unsigned nibbles per byte, one zero point and
// one float scale per block of 32. Reuse each unpacked block across tokens.
#include <wasm_simd128.h>

void project(const float *input, const unsigned char *weights,
             const float *scales, const unsigned char *zeros, float *output,
             int width, int columns, int rows) {
  if (rows < 1 || rows > 32 || width % 32) __builtin_trap();
  for (int col = 0; col < columns; col++) {
    v128_t sums[32];
    for (int r = 0; r < rows; r++) sums[r] = wasm_f32x4_splat(0);
    for (int b = 0; b < width / 32; b++) {
      int j = col * (width / 32) + b;
      v128_t zero = wasm_i16x8_splat((zeros[j / 2] >> (4 * (j % 2))) & 15);
      v128_t scale = wasm_f32x4_splat(scales[j]);
      for (int t = 0; t < 16; t += 4) {
        v128_t packed = wasm_v128_load32_zero(weights + 16 * j + t);
        v128_t low = wasm_v128_and(packed, wasm_i8x16_splat(15));
        v128_t high = wasm_u8x16_shr(packed, 4);
        v128_t bytes = wasm_i8x16_shuffle(low, high, 0, 16, 1, 17, 2, 18, 3, 19,
                                         4, 20, 5, 21, 6, 22, 7, 23);
        v128_t w = wasm_i16x8_sub(wasm_u16x8_extend_low_u8x16(bytes), zero);
        v128_t a = wasm_f32x4_mul(scale, wasm_f32x4_convert_i32x4(wasm_i32x4_extend_low_i16x8(w)));
        v128_t b4 = wasm_f32x4_mul(scale, wasm_f32x4_convert_i32x4(wasm_i32x4_extend_high_i16x8(w)));
        for (int r = 0; r < rows; r++) {
          const float *x = input + r * width + b * 32 + t * 2;
          sums[r] = wasm_f32x4_add(sums[r], wasm_f32x4_mul(a, wasm_v128_load(x)));
          sums[r] = wasm_f32x4_add(sums[r], wasm_f32x4_mul(b4, wasm_v128_load(x + 4)));
        }
      }
    }
    for (int r = 0; r < rows; r++) {
      v128_t s = sums[r];
      output[r * columns + col] = wasm_f32x4_extract_lane(s, 0) + wasm_f32x4_extract_lane(s, 1) +
                                  wasm_f32x4_extract_lane(s, 2) + wasm_f32x4_extract_lane(s, 3);
    }
  }
}
