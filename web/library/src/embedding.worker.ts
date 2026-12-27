import { Tokenizer } from '@huggingface/tokenizers';
import { createEncoder } from './embedding.ts';
import { modelCache, type ModelFile, type Reply, type Request } from './model-assets.ts';
import { createModelLoader } from './model-loader.ts';
import kernel from '../inference/q4.wasm?url';

const send = (reply: Reply) => self.postMessage(reply);
let encode: Awaited<ReturnType<typeof createEncoder>> | undefined;
let tokenizer: Tokenizer | undefined;

// The loader requests one file at a time. Only device-local requests use the
// workbench channel; direct downloads still use the worker's native fetch.
function transport(port: MessagePort): typeof fetch {
  return (path, init) => {
    if (!String(path).startsWith('/')) return fetch(path, init);
    return new Promise((resolve, reject) => {
      port.onmessage = ({ data }) => {
        if (data.error) reject(new Error(data.error));
        else resolve(new Response(data.body, { status: data.status, headers: data.headers }));
      };
      port.postMessage({ path, range: new Headers(init?.headers).get('Range') });
    });
  };
}

async function load({ offline, source, port }: Extract<Request, { kind: 'load' }>) {
  if (!self.isSecureContext) throw new Error('Browser search requires HTTPS or localhost.');
  const cache = typeof caches === 'undefined' ? undefined : await caches.open(modelCache);
  const asset = createModelLoader({ origin: self.location.origin, offline, cache, source,
    embedded: !!port, request: port && transport(port),
    progress: (loaded, total) => send({ kind: 'progress', loaded, total }),
  });
  const response = await fetch(kernel, { credentials: 'omit', redirect: 'error' });
  if (!response.ok) throw new Error('Search kernel unavailable.');
  const wasm = await response.arrayBuffer();
  async function json(name: ModelFile) {
    const bytes = await asset(name);
    try { return JSON.parse(new TextDecoder().decode(bytes)); }
    catch { throw new Error(`Invalid search asset: ${name}`); }
  }
  tokenizer = new Tokenizer(await json('tokenizer.json'), await json('tokenizer_config.json'));
  encode = await createEncoder(wasm, await asset('model_q4.onnx_data'));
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
  try { if (data.kind === 'load') await load(data); else await embed(data.text); }
  catch (error) { send({ kind: 'error', message: error instanceof Error ? error.message : 'Browser inference failed.' }); }
  finally { if (data.kind === 'load') data.port?.close(); }
});
