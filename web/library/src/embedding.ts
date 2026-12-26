import layout from '../inference/layout.json' with { type: 'json' };
import { modelFiles } from './model-assets.ts';

export const maxTokens = 384;
const width = 512;
const layers = 24;
const tile = 32;
const weights = modelFiles['model_q4.onnx_data'];

// The projection kernel works on tiles, not independent queries. Attention
// below still sees the entire unpadded sequence (shorter than the 512 window).
export async function createEncoder(wasm: ArrayBuffer, data: Uint8Array) {
  if (data.byteLength !== weights.bytes || layout.weights !== weights.sha256) {
    throw new Error('Incompatible search model layout.');
  }
  const { instance } = await WebAssembly.instantiate(wasm);
  const { memory, project, __heap_base } = instance.exports;
  if (!(memory instanceof WebAssembly.Memory) || !(__heap_base instanceof WebAssembly.Global) || typeof project !== 'function') {
    throw new Error('Incompatible search kernel.');
  }
  const multiply = project;
  const input = Number(__heap_base.value);
  const output = input + tile * 2048 * 4;
  const base = output + tile * 12288 * 4;
  memory.grow(Math.ceil((base + data.length - memory.buffer.byteLength) / 65536));
  const buffer = memory.buffer;
  const bytes = new Uint8Array(buffer, base, data.length);
  bytes.set(data);
  const floats = (offset: number, size: number) => new Float32Array(buffer, base + offset, size);
  const nibble = (at: number, i: number) => (bytes[at + (i >> 1)] >> ((i & 1) * 4)) & 15;
  const [tokens, scales, zeros] = layout.embeddings;
  const tokenScale = floats(scales, 262144 * 16);
  const local = Float32Array.from(layout.local);
  const full = floats(layout.full, 256);

  return function encode(ids: number[]) {
    const rows = ids.length;
    if (!rows || rows > maxTokens) throw new Error('The search query is too long.');
    if (ids.some(id => !Number.isInteger(id) || id < 0 || id >= 262144)) throw new Error('Invalid search token.');
    let projection = 0, norm = 0;
    function linear(x: Float32Array) {
      const [k, n, q, s, z] = layout.projections[projection++];
      if (x.length !== rows * k || k > 2048 || n > 12288) throw new Error('Unexpected projection shape.');
      const result = new Float32Array(rows * n);
      for (let start = 0; start < rows; start += tile) {
        const count = Math.min(tile, rows - start);
        new Float32Array(buffer, input, count * k).set(x.subarray(start * k, (start + count) * k));
        multiply(input, base + q, base + s, base + z, output, k, n, count);
        result.set(new Float32Array(buffer, output, count * n), start * n);
      }
      return result;
    }
    function rms(x: Float32Array, d = width) {
      const [offset, epsilon] = layout.norms[norm++];
      const weight = floats(offset, d);
      const result = new Float32Array(x.length);
      for (let i = 0; i < x.length; i += d) {
        let sum = 0;
        for (let j = i; j < i + d; j++) sum += x[j] * x[j];
        const factor = 1 / Math.sqrt(sum / d + epsilon);
        for (let j = 0; j < d; j++) result[i + j] = x[i + j] * factor * weight[j];
      }
      return result;
    }
    const hidden = new Float32Array(rows * width);
    for (let i = 0; i < hidden.length; i++) {
      const j = ids[i >> 9] * width + i % width;
      hidden[i] = (nibble(tokens, j) - nibble(zeros, j >> 5)) * tokenScale[j >> 5];
    }
    const perLayer = rms(linear(hidden));
    for (let layer = 0; layer < layers; layer++) {
      const qkv = linear(rms(hidden));
      const d = qkv.length === rows * 3072 ? 512 : 256;
      const heads = rms(qkv, d);
      const gain = floats(layout.qkv[layer], qkv.length / rows);
      for (let i = 0; i < heads.length; i++) heads[i] *= gain[i % gain.length];
      const attn = rms(linear(attention(heads, rows, d, d === 512 ? full : local)));
      for (let i = 0; i < hidden.length; i++) hidden[i] = hidden[i] * layout.residual[layer] + attn[i];

      const pair = linear(rms(hidden));
      const gate = new Float32Array(rows * 2048);
      for (let i = 0; i < gate.length; i++) {
        const j = i + (i >> 11) * 2048;
        gate[i] = gelu(pair[j]) * pair[j + 2048];
      }
      const feed = rms(linear(gate));
      for (let i = 0; i < hidden.length; i++) hidden[i] += feed[i];
      const mix = linear(hidden);
      for (let i = 0; i < mix.length; i++) {
        mix[i] = gelu(mix[i]) * perLayer[((i >> 9) * layers + layer) * width + i % width];
      }
      const addition = rms(linear(mix));
      for (let i = 0; i < hidden.length; i++) hidden[i] += addition[i];
    }
    const values = linear(rms(hidden));
    const pooled = new Float32Array(768);
    for (let i = 0; i < values.length; i++) pooled[i % 768] += values[i];
    const magnitude = Math.hypot(...pooled);
    if (!Number.isFinite(magnitude) || !magnitude) throw new Error('Invalid search embedding.');
    return pooled.map(x => x / magnitude);
  };
}

// Four query heads share one or two key/value heads. RoPE rotates split halves,
// and the pinned export already incorporates the attention scale in its gains.
function attention(x: Float32Array, rows: number, d: number, frequency: Float32Array) {
  const stride = 4 * d + 1024;
  const kv = 512 / d;
  for (let r = 0; r < rows; r++) {
    for (let j = 0; j < d / 2; j++) {
      const angle = r * frequency[j], c = Math.cos(angle), s = Math.sin(angle);
      for (let h = 0; h < 4 + kv; h++) {
        const i = r * stride + h * d + j, u = x[i], v = x[i + d / 2];
        x[i] = u * c - v * s;
        x[i + d / 2] = u * s + v * c;
      }
    }
  }
  const out = new Float32Array(rows * 4 * d);
  const p = new Float32Array(rows);
  for (let r = 0; r < rows; r++) {
    for (let h = 0; h < 4; h++) {
      const q = r * stride + h * d, k = 4 * d + Math.floor(h * kv / 4) * d;
      let peak = -Infinity, sum = 0;
      for (let t = 0; t < rows; t++) {
        let dot = 0;
        for (let j = 0; j < d; j++) dot += x[q + j] * x[t * stride + k + j];
        p[t] = dot;
        peak = Math.max(peak, p[t]);
      }
      for (let t = 0; t < rows; t++) sum += p[t] = Math.exp(p[t] - peak);
      for (let t = 0; t < rows; t++) {
        const probability = p[t] / sum;
        for (let j = 0; j < d; j++) out[(r * 4 + h) * d + j] += probability * x[t * stride + k + 512 + j];
      }
    }
  }
  return out;
}

// Abramowitz & Stegun 7.1.26 approximation to erf for the GELU gates.
function gelu(x: number) {
  const a = Math.abs(x) * Math.SQRT1_2, t = 1 / (1 + .3275911 * a);
  const erf = 1 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - .284496736) * t + .254829592) * t * Math.exp(-a * a);
  return .5 * x * (1 + Math.sign(x) * erf);
}
