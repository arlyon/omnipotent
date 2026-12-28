import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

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

function bootstrap(server) {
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
}

export default defineConfig({
  // Expose qs as separate ESM exports so feTS doesn't pull the server parser into the client.
  resolve: { alias: [{ find: /^qs$/, replacement: join(import.meta.dirname, 'qs.mjs') }] },
  plugins: [svelte(), { name: 'omnipotent-bootstrap', configureServer: bootstrap, configurePreviewServer: bootstrap }],
  worker: {
    format: 'es',
    rolldownOptions: { output: { entryFileNames: 'inference/[name]-[hash].js', chunkFileNames: 'inference/[name]-[hash].js', assetFileNames: 'inference/[name]-[hash][extname]' } },
  },
  server: {
    host: '127.0.0.1',
    proxy: {
      '^/(index[.]json|pages|objects|bootstrap|library|status|preview|resources|search|mcp|models|maps|tiles|bundles|indexes|subscriptions|jobs|storage)(/|$)': deviceProxy(target),
    },
  },
  build: { target: 'es2022', sourcemap: false, modulePreload: false, manifest: true },
});
