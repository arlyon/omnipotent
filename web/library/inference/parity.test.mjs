import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { createHash } from 'node:crypto';
import { Tokenizer } from '@huggingface/tokenizers';
import * as ort from 'onnxruntime-web';
import { createEncoder, maxTokens } from '../src/embedding.ts';
import { modelFiles } from '../src/model-assets.ts';

const directory = process.env.OMNIPOTENT_BROWSER_MODEL;
assert(directory, 'Set OMNIPOTENT_BROWSER_MODEL to the reference directory, including model_q4.onnx');
function read(name) {
  const bytes = readFileSync(join(directory, name));
  const digest = name === 'model_q4.onnx' ? 'f9eeba97acddf139b8ee2ddf04bc30dceafa88de93fadf74d7644e0d61a477a9' : modelFiles[name].sha256;
  assert.equal(createHash('sha256').update(bytes).digest('hex'), digest);
  return bytes;
}

test('pinned Q4 text path matches ONNX through tile boundaries and the query limit', async () => {
  const weights = read('model_q4.onnx_data');
  const wasm = readFileSync(new URL('./q4.wasm', import.meta.url));
  await assert.rejects(createEncoder(wasm, weights.subarray(1)), /layout/);
  const encode = await createEncoder(wasm, weights);
  assert.throws(() => encode([]));
  assert.throws(() => encode(Array(maxTokens + 1).fill(1)));
  for (const id of [-1, 0.5, 262144]) assert.throws(() => encode([id]), /token/);
  const tokenizer = new Tokenizer(JSON.parse(read('tokenizer.json')), JSON.parse(read('tokenizer_config.json')));
  ort.env.wasm.numThreads = 1;
  const ref = await ort.InferenceSession.create(read('model_q4.onnx'), {
    executionProviders: ['wasm'], externalData: [{path: 'model_q4.onnx_data', data: weights}],
  });
  try {
    const text = ['solar energy', '東京の歴史', 'Tourism in the Republic of Ireland'];
    const inputs = text.map(query => tokenizer.encode(`task: search result | query: ${query}`, {add_special_tokens: true}).ids);
    for (const n of [1, 32, 33, maxTokens]) inputs.push(Array.from({length:n}, (_,i) => (i * 7919 + 31) % 240000));
    for (const ids of inputs) {
      const tensor = values => new ort.Tensor('int64', BigInt64Array.from(values, BigInt), [1, ids.length]);
      const empty = new ort.Tensor('float32', new Float32Array(0), [0, 512]);
      const result = await ref.run({input_ids: tensor(ids), attention_mask: tensor(ids.map(() => 1)),
        image_features: empty, video_features: empty, audio_features: empty}, ['sentence_embedding']);
      const expected = result.sentence_embedding.data, actual = encode(ids);
      assert.equal(actual.length, 768);
      const similarity = actual.reduce((sum, x, i) => sum + x * expected[i], 0) / (Math.hypot(...actual) * Math.hypot(...expected));
      console.log(ids.length, 'tokens, cosine', similarity);
      assert(similarity > .99999);
      const scale = vector => 127 / Math.max(...vector.slice(0, 256).map(Math.abs));
      const a = scale(actual), b = scale(expected);
      for (let i = 0; i < 256; i++) assert(Math.abs(Math.round(actual[i] * a) - Math.round(expected[i] * b)) <= 1);
    }
  } finally { await ref.release(); }
});
