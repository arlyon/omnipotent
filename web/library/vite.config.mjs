import { createHash } from 'node:crypto';
import { createReadStream, createWriteStream } from 'node:fs';
import { link, mkdir, mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { Readable, Transform } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { modelDownload, modelPath, modelFiles } from './src/model-assets.ts';

function localTarget(value) {
  const target = new URL(value);
  if (!['127.0.0.1', 'localhost', '[::1]'].includes(target.hostname) || target.username || target.password || !['http:', 'https:'].includes(target.protocol)) {
    throw new Error('The development proxy must point at a local Omnipotent host.');
  }
  return target.origin;
}
const target = localTarget(process.env.OMNIPOTENT_DEVICE ?? 'http://127.0.0.1:8787');
function deviceProxy(target) {
  return {
    target,
    configure(proxy) {
      proxy.on('proxyReq', (request) => {
        // Forward only API metadata. Nanofish has a bounded header table.
        const forwarded = new Set(['host', 'connection', 'content-type', 'content-length', 'range']);
        for (const name of request.getHeaderNames()) {
          if (!forwarded.has(name)) request.removeHeader(name);
        }
      });
    },
  };
}

async function obtainModelFile(directory, file) {
  try {
    if ((await stat(file.path)).size !== file.bytes) throw new Error(`Unexpected cached size: ${file.name}`);
    return;
  } catch (error) { if (error.code !== 'ENOENT') throw error; }
  await mkdir(directory, { recursive: true });
  const staging = await mkdtemp(join(directory, '.download-'));
  const temp = join(staging, file.name);
  try {
    const response = await fetch(modelDownload(file.name), { signal: AbortSignal.timeout(180_000) });
    if (!response.ok || !response.body) throw new Error(`Model download failed: ${response.status}`);
    let size = 0;
    const hash = createHash('sha256');
    const integrity = new Transform({ transform(chunk, _encoding, callback) {
      size += chunk.length;
      if (size > file.bytes) { callback(new Error('Model asset exceeds pinned size')); return; }
      hash.update(chunk);
      callback(null, chunk);
    }});
    await pipeline(Readable.fromWeb(response.body), integrity, createWriteStream(temp, { flags: 'wx', mode: 0o600 }));
    if (size !== file.bytes || hash.digest('hex') !== file.sha256) throw new Error('Model download failed integrity verification');
    await link(temp, file.path);
  } finally { await rm(staging, { recursive: true, force: true }); }
}

function localModel(server) {
  const directory = process.env.OMNIPOTENT_BROWSER_MODEL;
  const files = new Map(directory ? Object.entries(modelFiles).map(([name, meta]) => [
    `${modelPath}/${name}`, { name, path: join(directory, name), ...meta },
  ]) : []);
  const inFlight = new Map();
  const disabled = directory && join(directory, '.hosting-disabled');
  async function enabled() {
    if (!disabled) return false;
    try { await stat(disabled); return false; }
    catch (err) { if (err.code === 'ENOENT') return true; throw err; }
  }
  async function manifest() {
    const hosted = await enabled();
    let bytes = 0;
    for (const file of files.values()) {
      try { bytes += (await stat(file.path)).size; } catch (err) { if (err.code !== 'ENOENT') throw err; }
    }
    return { hosted, configurable: Boolean(directory), bytes };
  }
  server.middlewares.use(async (req, res, next) => {
    // Shared WASM memory requires isolation. Credentialless keeps public article
    // images usable without sending third-party cookies.
    res.setHeader('Cross-Origin-Opener-Policy', 'same-origin');
    res.setHeader('Cross-Origin-Embedder-Policy', 'credentialless');
    const path = req.url?.split('?')[0];
    if (req.method !== 'GET' || !/^\/(?:index\.html|map|settings|sources|collections(?:\/[^/]+\/\d+\/articles\/\d+)?)?$/.test(path)) return next();
    try {
      const response = await fetch(`${target}/bootstrap`, { redirect:'error', signal:AbortSignal.timeout(2000) });
      if (!response.ok) return next(); // Read-only previews have no management state.
      const seed = await response.json();
      seed.hosting = await manifest();
      const dev = 'transformIndexHtml' in server;
      const file = join(server.config.root, dev ? '' : server.config.build.outDir, 'index.html');
      const template = await readFile(file, 'utf8');
      const html = dev ? await server.transformIndexHtml(req.url, template) : template;
      const json = JSON.stringify(seed).replaceAll('<', '\\u003c');
      res.writeHead(200, { 'Content-Type':'text/html; charset=utf-8', 'Cache-Control':'private, no-store', 'X-Frame-Options':'DENY' });
      res.end(html.replace('null</script>', () => `${json}</script>`));
    } catch (error) {
      server.config.logger.warn(`Bootstrap unavailable: ${error.message}`);
      next();
    }
  });
  function obtain(file) {
    if (!inFlight.has(file.name)) {
      inFlight.set(file.name, obtainModelFile(directory, file).finally(() => inFlight.delete(file.name)));
    }
    return inFlight.get(file.name);
  }
  server.middlewares.use(async (req, res, next) => {
    if (!req.url?.startsWith(`${modelPath}/`)) return next();
    if (req.url === `${modelPath}/manifest.json`) {
      if (req.method === 'POST') {
        const mode = req.headers['x-omnipotent-hosting'];
        if (!directory) { res.writeHead(503); res.end(); return; }
        if (mode !== 'on' && mode !== 'off') { res.writeHead(400); res.end(); return; }
        try {
          await mkdir(directory, { recursive: true });
          if (mode === 'off') await writeFile(disabled, 'disabled');
          else {
            for (const file of files.values()) await obtain(file);
            await rm(disabled, { force: true });
          }
        } catch { res.writeHead(503); res.end(); return; }
      } else if (req.method !== 'GET') { res.writeHead(405); res.end(); return; }
      const state = await manifest();
      res.writeHead(200, { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' });
      res.end(JSON.stringify(state)); return;
    }
    const [path, query] = req.url.split('?');
    const file = files.get(path);
    if (!file) return next();
    if (req.method !== 'GET' && req.method !== 'HEAD') { res.writeHead(405); res.end(); return; }
    try {
      if (!await enabled()) { res.writeHead(404); res.end(); return; }
      if (query === 'cached') await stat(file.path);
      else await obtain(file);
    } catch (error) {
      server.config.logger.error(`Browser model unavailable: ${error.message}`);
      res.writeHead(503); res.end('Hosted model unavailable'); return;
    }
    res.writeHead(200, {
      'Content-Type': file.name.endsWith('.json') ? 'application/json' : 'application/octet-stream',
      'Content-Length': file.bytes, 'Cache-Control': 'private, max-age=31536000, immutable',
    });
    if (req.method === 'HEAD') { res.end(); return; }
    const stream = createReadStream(file.path);
    stream.on('error', () => res.destroy());
    res.on('close', () => stream.destroy());
    stream.pipe(res);
  });
}

export default defineConfig({
  // Expose qs as separate ESM exports so feTS doesn't pull the server parser into the client.
  resolve: { alias: [{ find: /^qs$/, replacement: join(import.meta.dirname, 'qs.mjs') }] },
  plugins: [svelte(), { name: 'omnipotent-local-model', configureServer: localModel, configurePreviewServer: localModel }],
  worker: {
    format: 'es',
    rolldownOptions: { output: { entryFileNames: 'inference/[name]-[hash].js', chunkFileNames: 'inference/[name]-[hash].js', assetFileNames: 'inference/[name]-[hash][extname]' } },
  },
  server: {
    host: '127.0.0.1',
    proxy: {
      '^/(bootstrap|library|status|preview|resources|search|mcp|models|maps|tiles|bundles|indexes|subscriptions|jobs|storage)(/|$)': deviceProxy(target),
    },
  },
  build: { target: 'es2022', sourcemap: false, modulePreload: false, manifest: true },
});
