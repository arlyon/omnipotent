import { Tokenizer } from '@huggingface/tokenizers';
import { createEncoder } from './embedding.ts';
import { modelBytes, modelCache, modelDownload, modelFiles, modelPath, type ModelFile, type Reply, type Request } from './model-assets.ts';
import kernel from '../inference/q4.wasm?url';

const send = (reply: Reply) => self.postMessage(reply);
let loaded = 0;
let offline = false;
let encode: Awaited<ReturnType<typeof createEncoder>> | undefined;
let tokenizer: Tokenizer | undefined;

async function verified(data: Uint8Array<ArrayBuffer>, hash: string) {
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', data));
  return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('') === hash;
}

async function asset(name: ModelFile, cache: Cache | undefined, hosted: boolean): Promise<Uint8Array<ArrayBuffer>> {
  const expected = modelFiles[name];
  const url = new URL(`${modelPath}/${name}`, self.location.origin);
  const hit = await cache?.match(url);
  if (hit) {
    const data = await hit.arrayBuffer();
    if (data.byteLength === expected.bytes && await verified(new Uint8Array(data), expected.sha256)) {
      loaded += data.byteLength;
      send({ kind: 'progress', loaded, total: modelBytes });
      return new Uint8Array(data);
    }
    await cache?.delete(url);
  }
  if (offline && !hosted) throw new Error('Search is not cached. Turn off Offline only in Settings to download it.');
  const response = hosted
    ? await fetch(offline ? `${url.href}?cached` : url, { mode: 'same-origin', redirect: 'error' })
    : await fetch(modelDownload(name), { mode: 'cors', credentials: 'omit', referrerPolicy: 'no-referrer' });
  if (!response.ok || !response.body) throw new Error('The host has not made the browser model available.');
  const data = new Uint8Array(expected.bytes);
  const stream = response.body.getReader();
  let offset = 0;
  let reported = 0;
  for (;;) {
    const { value, done } = await stream.read();
    if (done) break;
    if (!value || offset + value.length > data.length) {
      await stream.cancel();
      throw new Error('Unexpected model size.');
    }
    data.set(value, offset);
    offset += value.length;
    loaded += value.length;
    if (offset - reported >= 4 * 1024 * 1024 || offset === expected.bytes) {
      send({ kind: 'progress', loaded, total: modelBytes });
      reported = offset;
    }
  }
  if (offset !== data.length) throw new Error('The model download ended early.');
  if (!await verified(data, expected.sha256)) throw new Error('The browser model failed its integrity check.');
  if (cache) await cache.put(url, new Response(data));
  return data;
}

async function load(embedded: boolean) {
  if (!self.isSecureContext) throw new Error('Browser search requires HTTPS or localhost.');
  const cache = typeof caches === 'undefined' ? undefined : await caches.open(modelCache);
  loaded = 0;
  let hosted = false;
  if (!embedded) {
    const manifest = await fetch(`${modelPath}/manifest.json`, { mode: 'same-origin', redirect: 'error' });
    if (!manifest.ok && manifest.status !== 404) throw new Error('The model host is unavailable.');
    hosted = manifest.ok && manifest.headers.get('Content-Type')?.startsWith('application/json')
      ? (await manifest.json()).hosted === true : false;
  }
  const response = await fetch(kernel);
  if (!response.ok) throw new Error('Search kernel unavailable.');
  const wasm = await response.arrayBuffer();
  async function json(name: ModelFile) {
    const bytes = await asset(name, cache, hosted);
    try { return JSON.parse(new TextDecoder().decode(bytes)); }
    catch { throw new Error(`Invalid search asset: ${name}`); }
  }
  const tokenizerJson = await json('tokenizer.json');
  const config = await json('tokenizer_config.json');
  tokenizer = new Tokenizer(tokenizerJson, config);

  encode = await createEncoder(wasm, await asset('model_q4.onnx_data', cache, hosted));
  send({ kind: 'ready', backend: 'WebAssembly' });
}

async function embed(text: string) {
  if (!encode || !tokenizer) throw new Error('Local search is still loading.');
  const { ids } = tokenizer.encode(`task: search result | query: ${text}`, { add_special_tokens: true });
  const data = encode(ids);
  const values = data.slice(0, 256);
  const peak = Math.max(...values.map(Math.abs));
  if (!Number.isFinite(peak) || peak <= 0) throw new Error('The model returned an invalid vector.');
  send({ kind: 'vector', values: Array.from(values, (x) => Math.sign(x) * Math.round(127 * Math.abs(x) / peak)) });
}

self.addEventListener('message', async ({ data }: MessageEvent<Request>) => {
  try { if (data.kind === 'load') { offline = data.offline; await load(data.embedded); } else await embed(data.text); }
  catch (error) { send({ kind: 'error', message: error instanceof Error ? error.message : 'Browser inference failed.' }); }
});
