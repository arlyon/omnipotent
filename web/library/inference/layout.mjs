// Regenerate only when updating the pinned text model. No graph parser ships to browsers.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import proto from '../node_modules/onnxruntime-web/lib/onnxjs/ort-schema/protobuf/onnx.js';
import { modelFiles } from '../src/model-assets.ts';

const bytes = readFileSync(process.argv[2]);
assert.equal(createHash('sha256').update(bytes).digest('hex'), 'f9eeba97acddf139b8ee2ddf04bc30dceafa88de93fadf74d7644e0d61a477a9');
const { node, initializer } = proto.onnx.ModelProto.decode(bytes).graph;
const tensors = new Map(initializer.map(t => [t.name, t]));
const offset = name => {
  const info = Object.fromEntries(tensors.get(name).externalData.map(a => [a.key, a.value]));
  assert.equal(info.location, 'model_q4.onnx_data');
  const start = Number(info.offset);
  assert(start >= 0 && start % 4 === 0 && start + Number(info.length) <= modelFiles[info.location].bytes);
  return start;
};
const projections = [], norms = [], qkv = [], residual = [1];
for (const n of node) {
  const attr = Object.fromEntries(n.attribute.map(a => [a.name, a]));
  if (n.opType === 'MatMulNBits') {
    assert.equal(Number(attr.bits.i), 4);
    assert.equal(Number(attr.block_size.i), 32);
    projections.push([Number(attr.K.i), Number(attr.N.i), ...n.input.slice(1).map(offset)]);
  } else if (n.opType.endsWith('SimplifiedLayerNormalization')) {
    norms.push([offset(n.input.at(-1)), attr.epsilon.f]);
  } else if (n.opType === 'Mul' && projections.length) {
    const weight = tensors.get(n.input[1]);
    if (weight?.rawData.length) residual.push(weight.rawData.readFloatLE());
    else if (weight) qkv.push(offset(weight.name));
  }
}
const gather = node.find(n => n.opType === 'GatherBlockQuantized');
const embeddings = [0, 2, 3].map(i => offset(gather.input[i]));
const full = offset('model.rotary_emb.full_attention_inv_freq');
const sliding = tensors.get('model.rotary_emb.sliding_attention_inv_freq').rawData;
const local = Array.from({ length: 128 }, (_, i) => sliding.readFloatLE(i * 4));
assert.deepEqual([projections.length, norms.length, qkv.length, residual.length], [146, 146, 24, 24]);
const layout = { weights: modelFiles['model_q4.onnx_data'].sha256, embeddings, full, local, projections, norms, qkv, residual };
writeFileSync(new URL('./layout.json', import.meta.url), JSON.stringify(layout) + '\n');
