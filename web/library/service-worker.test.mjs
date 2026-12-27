import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const script = readFileSync(new URL('./service-worker.js', import.meta.url), 'utf8');
const origin = 'https://library.test';
function worker(fetch, lazy = []) {
  const events = {};
  const stored = new Map();
  const removed = [];
  const self = {
    location: { origin }, clients: { claim() {} },
    addEventListener(name, listener) { events[name] = listener; },
  };
  const caches = {
    open: async () => ({ put: async (key, value) => { stored.set(key, value); }, match: key => stored.get(key) }),
    keys: async () => ['omnipotent-shell-old', 'omnipotent-shell-new', 'omnipotent-articles-v1', 'omnipotent-embeddinggemma2-q4'],
    delete: key => removed.push(key),
  };
  const config = { version: 'new', assets: ['/assets/start.js', ...lazy], lazy, shell: '<html data-offline>' };
  runInNewContext(script, { self, config, caches, fetch, URL, AbortSignal, Response });
  function dispatch(name, request) {
    let result;
    const capture = promise => { result = promise; };
    events[name]({ request, respondWith: capture, waitUntil: capture });
    return result;
  }
  return { dispatch, removed, get: (path, method = 'GET') => dispatch('fetch', {
    url: new URL(path, origin).href, method, mode: 'navigate',
  }) };
}

test('offline shell handles application routes, never API, model, foreign or mutation requests', async () => {
  const { get } = worker(async () => { throw new TypeError('offline'); });
  for (const path of ['/', '/settings', '/map?at=43,11', '/collections/wiki/7/articles/12']) {
    const response = await get(path);
    assert.equal(response.headers.get('Cross-Origin-Opener-Policy'), 'same-origin');
    assert.equal(response.headers.get('Cross-Origin-Embedder-Policy'), 'credentialless');
    assert.equal(await response.text(), '<html data-offline>');
  }
  for (const path of ['/bootstrap', '/status', '/library', '/maps', '/tiles/wiki/7/0/0/0', '/resources/wiki/7/12', '/model/weights', 'https://foreign.test/settings']) {
    assert.equal(get(path), undefined);
  }
  assert.equal(get('/settings', 'POST'), undefined);
  assert.equal((await worker(async () => new Response(null, { status: 403 })).get('/')).status, 403);
});

test('map renderer is cached only on demand', async () => {
  const path = '/assets/MapView-test.js';
  const requests = [];
  const app = worker(async request => {
    requests.push(typeof request === 'string' ? request : request.url);
    return new Response('module');
  }, [path]);
  await app.dispatch('install');
  assert.deepEqual(requests, ['/assets/start.js']);
  await app.get(path);
  await app.get(path);
  assert.deepEqual(requests, ['/assets/start.js', origin + path]);
});

test('installation rejects missing assets and activation only removes obsolete shells', async () => {
  const broken = worker(async () => new Response('SPA fallback', { headers: { 'Content-Type': 'text/html' } }));
  await assert.rejects(broken.dispatch('install'), /Missing shell asset/);
  assert.deepEqual(broken.removed, []);
  let loads = 0;
  const app = worker(async () => { loads++; return new Response('js'); });
  await app.dispatch('install');
  await app.dispatch('activate');
  assert.deepEqual(app.removed, ['omnipotent-shell-old']);
  assert.equal(await (await app.get('/assets/start.js')).text(), 'js');
  assert.equal(loads, 1);
});
