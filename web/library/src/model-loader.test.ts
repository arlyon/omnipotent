import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { createModelLoader, readModel, supportsSearch } from './model-loader.ts';
import { chatChoices, chatSpec, weights } from './model-library.ts';
import { modelFiles, modelOrigin, modelRevision } from './model-assets.ts';

const json = (value: unknown) => Response.json(value);
const model = (files: unknown[] = []) => ({ collection: 'embedding-model', generation: 7, origin_uri: modelOrigin, revision: modelRevision, files });
const file = { id: 0, path: 'tokenizer_config.json', bytes: modelFiles['tokenizer_config.json'].bytes };
function loader(request: typeof fetch, offline = true, cache?: Pick<Cache, 'match' | 'delete' | 'put'>) {
  return createModelLoader({ origin: 'https://library.test', offline, request, cache, progress: () => {} });
}
function range(body: Uint8Array, start: number, end: number, total: number) {
  return new Response(body, { status: 206, headers: { 'Content-Type': 'application/octet-stream', 'Content-Range': `bytes ${start}-${end}/${total}` } });
}

function complete(bytes: Uint8Array) {
  return new Response(bytes, {headers: {'Content-Type':'application/octet-stream'}});
}

test('model uses a single streaming GET without credentials or artificial range limits', async () => {
  const bytes = 256 * 1024 + 3;
  let calls = 0;
  const result = await readModel('/models/model/1/0', bytes, async (url, init) => {
    assert.equal(url, '/models/model/1/0');
    assert.equal(init?.credentials, 'omit');
    assert.equal(init?.redirect, 'error');
    assert.equal(new Headers(init?.headers).has('Range'), false);
    calls++;
    return complete(new Uint8Array(bytes).fill(42));
  });
  assert.equal(calls, 1);
  assert.equal(result.length, bytes);
  assert.ok(result.every(byte => byte === 42));
});

test('network interruption resumes at the next byte and rejects mismatched offsets', async () => {
  for (const offset of [1, 2]) {
    let calls = 0;
    const result = readModel('/models/model/1/0', 3, async (_, init) => {
      if (++calls === 1) return new Response(new ReadableStream({
        start(c) { c.enqueue(Uint8Array.of(1)); }, pull(c) { c.error(new TypeError('disconnected')); },
      }), {headers:{'Content-Type':'application/octet-stream'}});
      assert.equal(new Headers(init?.headers).get('Range'), 'bytes=1-');
      return range(Uint8Array.of(2,3), offset, 2, 3);
    });
    if (offset === 1) assert.deepEqual(await result, Uint8Array.of(1,2,3));
    else await assert.rejects(result, /invalid/);
    assert.equal(calls, 2);
  }
});

test('model rejects missing/stale resources, wrong lengths and unsolicited partial responses', async () => {
  const headers = { 'Content-Type': 'application/octet-stream', 'Content-Range': 'bytes 0-2/3' };
  for (const response of [
    new Response(null, { status: 404 }), new Response(null, { status: 416 }), new Response('abc'),
    new Response('abc', { status: 206, headers: { ...headers, 'Content-Range': 'bytes 1-3/3' } }),
    new Response('abc', { status: 206, headers: { ...headers, 'Content-Range': 'bytes 0-2/*' } }),
    new Response('abc', { status: 206, headers: { ...headers, 'Content-Type': 'text/html' } }),
    complete(new Uint8Array(2)), complete(new Uint8Array(4)),
  ]) await assert.rejects(readModel('/models/model/1/0', 3, async () => response));
  await assert.rejects(readModel('/models/model/1/0', 0));
});

test('explicit embedding choice selects its immutable generation, never the first available source', async () => {
  const files = Object.entries(modelFiles).map(([name, meta], id) => ({ id, bytes: meta.bytes, path: name.startsWith('model_') ? `onnx/${name}` : name }));
  const first = { ...model(), files };
  const second = { ...first, collection: 'alternative', generation: 12 };
  assert.equal(supportsSearch(first), true);
  assert.equal(supportsSearch({...second, revision:'another'}), false);
  assert.equal(supportsSearch({...second, files:files.slice(1)}), false);
  const calls: string[] = [];
  const request: typeof fetch = async url => {
    calls.push(String(url));
    if (url === '/models') return json([first,second]);
    return complete(new Uint8Array(file.bytes));
  };
  const load = (source: string) => createModelLoader({origin:'https://library.test',source,request,offline:false,progress() {}})('tokenizer_config.json');
  await load('alternative/12');
  assert.equal(calls[1], `/models/alternative/12/${files.find(f => f.path === file.path)?.id}`);
  await assert.rejects(load('alternative/11'), /unavailable/);
  assert.equal(calls.length, 3);
});

test('chat choices resolve only supported files and fail closed when a selected generation disappears', async t => {
  const revision = '8ed288026e23958ad9dfa92d53ed773a8eee7125';
  const item = { collection:'chat', generation:4, revision, origin_uri:`https://huggingface.co/LiquidAI/LFM2.5-1.2B-Instruct-GGUF/tree/${revision}`,
    files: [{id:0,path:'README.md',bytes:20}, {id:1,path:'LFM2.5-1.2B-Instruct-Q4_K_M.gguf',bytes:730895168}, {id:3,path:'LFM2.5-1.2B-Instruct-Q5_K_M.gguf',bytes:7}] };
  assert.equal(chatChoices({...item, revision:'wrong'}).length, 0);
  assert.equal(chatChoices({...item, files:[{ ...item.files[1],bytes:7 }]}).length, 0);
  const choices = chatChoices(item);
  assert.deepEqual(choices.map(c => chatSpec(c.value).quantization), ['Q4_K_M','Q5_K_M']);
  assert.throws(() => chatSpec('chat/4/../1024'), /Invalid/);
  const requests: string[] = [];
  t.mock.method(globalThis,'fetch',async (url: string) => {
    requests.push(url);
    return url === '/models' ? json([item]) : complete(new Uint8Array(7));
  });
  const load = (key:string) => weights(key, new AbortController().signal, () => {});
  assert.equal((await load(choices[1].value)).size, 7);
  assert.deepEqual(requests, ['/models','/models/chat/4/3']);
  await assert.rejects(load(choices[1].value.replace('chat/4/', 'chat/3/')), /unavailable/);
  assert.equal(requests.length, 3);
});

test('offline absent or wrong-revision model never calls Hugging Face', async () => {
  for (const models of [[], [{ ...model([file]), revision: 'main' }], [{ ...model([file]), origin_uri: 'https://evil.test/model' }]]) {
    const calls: string[] = [];
    const asset = loader(async url => {
      calls.push(String(url));
      if (url === '/models') return json(models);
      assert.ok(String(url).endsWith('/manifest.json'));
      return json({ hosted: false });
    });
    await assert.rejects(asset('tokenizer_config.json'), /not cached/);
    assert.equal(calls.length, 2);
    assert.ok(calls.every(url => url.startsWith('/')));
  }
});

test('installed model requires matching identity, size and resource ID; never follows manifest URLs', async () => {
  for (const files of [[], [{ ...file, bytes: 1 }], [{ ...file, id: -1 }], [{ ...file, path: 'https://evil.test/tokenizer_config.json' }], [file, file]]) {
    const asset = loader(async url => {
      assert.equal(url, '/models');
      return json([model(files)]);
    });
    await assert.rejects(asset('tokenizer_config.json'), /missing a matching/);
  }
});

test('ONNX data identity requires the onnx directory and the immutable generation', async () => {
  const asset = loader(async url => {
    assert.equal(url, '/models');
    return json([model([{ id: 2, path: 'model_q4.onnx_data', bytes: modelFiles['model_q4.onnx_data'].bytes }])]);
  });
  await assert.rejects(asset('model_q4.onnx_data'), /missing a matching onnx\/model_q4.onnx_data/);
});

test('installed model trusts installation without hashing again, direct external download is checked', async () => {
  const calls: string[] = [];
  const asset = loader(async (url, init) => {
    calls.push(String(url));
    if (url === '/models') return json([model([file])]);
    assert.equal(url, '/models/embedding-model/7/0');
    assert.equal(new Headers(init?.headers).get('Range'), null);
    return complete(new Uint8Array(file.bytes));
  });
  assert.equal((await asset('tokenizer_config.json')).length, file.bytes);
  const upstream = loader(async url => url === '/models' ? json([]) : String(url).endsWith('/manifest.json') ? json({hosted:false}) : complete(new Uint8Array(file.bytes)), false);
  await assert.rejects(upstream('tokenizer_config.json'), /integrity/);
  assert.deepEqual(calls, ['/models', '/models/embedding-model/7/0']);
});

test('cache bypasses discovery and rehashing; truncated files are replaced', async () => {
  // A small deterministic fixture replaces just the pinned test asset, not verification.
  const expected = modelFiles['tokenizer_config.json'];
  const original = { ...expected };
  const fixture = new TextEncoder().encode('{"fixture":true}');
  Object.assign(expected, { bytes: fixture.length, sha256: createHash('sha256').update(fixture).digest('hex') });
  try {
    let cached: Response | undefined = new Response(fixture);
    let deleted = 0;
    let written = 0;
    const cache = {
      match: async () => cached?.clone(),
      delete: async () => { deleted++; cached = undefined; return true; },
      put: async (_url: unknown, response: Response) => { written++; cached = response; },
    };
    assert.deepEqual(await loader(async () => { throw new Error('cache must skip network'); }, true, cache)('tokenizer_config.json'), fixture);
    cached = new Response(new Uint8Array(fixture.length));
    assert.equal((await loader(async () => { throw new Error('unexpected network'); }, true, cache)('tokenizer_config.json'))[0], 0);
    for (const corrupt of [new Uint8Array(0), new Uint8Array(1)]) {
      cached = new Response(corrupt);
      const asset = loader(async url => {
        if (url === '/models') return json([model([{ ...file, bytes: fixture.length }])]);
        assert.equal(url, '/models/embedding-model/7/0');
        return complete(fixture);
      }, true, cache);
      assert.deepEqual(await asset('tokenizer_config.json'), fixture);
    }
    assert.equal(deleted, 2);
    assert.equal(written, 2);
  } finally { Object.assign(expected, original); }
});

test('embedded offline discovery never probes the web host', async () => {
  const calls: string[] = [];
  const load = createModelLoader({ origin: 'https://library.test', offline: true, embedded: true,
    request: async url => { calls.push(String(url)); return json([]); }, progress: () => {} });
  await assert.rejects(load('tokenizer_config.json'), /not cached/);
  assert.deepEqual(calls, ['/models']);
});

test('absent local model retains online pinned browser fallback', async () => {
  const calls: string[] = [];
  const asset = loader(async (url, init) => {
    calls.push(String(url));
    if (url === '/models') return json([]);
    if (String(url).endsWith('/manifest.json')) return json({ hosted: false });
    assert.equal(init?.credentials, 'omit');
    assert.notEqual(init?.redirect, 'error');
    assert.equal(String(url), `${modelOrigin.replace('/tree/', '/resolve/')}/tokenizer_config.json`);
    return new Response(null, { status: 503 });
  }, false);
  await assert.rejects(asset('tokenizer_config.json'), /not made/);
  assert.equal(calls.length, 3);
});
